//! Opt-in, loopback-only controller for one live editor. Use SSH forwarding on a phone.
use super::*;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub(super) struct Server {
    task: tokio::task::JoinHandle<()>,
    token: Uuid,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Action {
    Status,
    Prompt { text: String },
    Decide { id: String, approve: bool },
}

pub struct Request {
    token: Uuid,
    action: Action,
    reply: oneshot::Sender<Result<Value, StatusCode>>,
}

#[derive(Clone)]
struct Connection {
    token: Uuid,
    tx: mpsc::UnboundedSender<UiEvent>,
}

async fn control(
    State(state): State<Connection>,
    headers: HeaderMap,
    Json(action): Json<Action>,
) -> Result<Json<Value>, StatusCode> {
    let expected = format!("Bearer {}", state.token.simple());
    if headers.get("authorization").and_then(|h| h.to_str().ok()) != Some(&expected) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let (reply, rx) = oneshot::channel();
    state
        .tx
        .send(UiEvent::Remote(Request {
            token: state.token,
            action,
            reply,
        }))
        .map_err(|_| StatusCode::GONE)?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::GONE)?;
    result.map(Json)
}

impl Server {
    async fn start(tx: mpsc::UnboundedSender<UiEvent>) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let token = Uuid::new_v4();
        let app = Router::new().route("/",get(|| async { (
            [("cache-control","no-store"),("x-frame-options","DENY"),("referrer-policy","no-referrer"),
             ("content-security-policy","default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")],
            Html(include_str!("remote.html"))
        )})).route("/control",post(control))
          .layer(DefaultBodyLimit::max(16 * 1024)).with_state(Connection {token,tx});
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(Self { task, token, port })
    }
}

impl App {
    pub(super) async fn remote_command(&mut self, arg: &str, tx: mpsc::UnboundedSender<UiEvent>) {
        if arg == "off" {
            self.remote = None;
            return self.push_system("Remote off. Session key revoked.");
        }
        if !matches!(arg, "" | "on") {
            return self.push_error("Use /remote on or /remote off.");
        }
        if self.active_section != WorkspaceSection::Chat {
            return self.push_error("Switch to /chat first.");
        }
        if self.remote.is_none() {
            match Server::start(tx).await {
                Ok(server) => self.remote = Some(server),
                Err(e) => return self.push_error(format!("Remote failed: {e}")),
            }
        }
        if let Some(server) = &self.remote {
            self.push_system(format!("Remote · http://127.0.0.1:{} · forward this port over SSH.\nPrivate key for chat and approvals: {}\n/remote off revokes access.",server.port,server.token.simple()));
        }
    }

    pub(super) fn handle_remote(&mut self, request: Request) {
        if request.reply.is_closed() {
            return;
        }
        let response = if self
            .remote
            .as_ref()
            .is_none_or(|s| s.token != request.token)
        {
            Err(StatusCode::GONE)
        } else if self.active_section != WorkspaceSection::Chat || self.onboarding.is_some() {
            Err(StatusCode::CONFLICT)
        } else {
            self.remote_action(request.action)
        };
        let _ = request.reply.send(response);
    }

    fn remote_action(&mut self, action: Action) -> Result<Value, StatusCode> {
        match action {
            Action::Prompt { text } => {
                if self.is_busy
                    || self.modal_state() != ModalState::None
                    || !self.chat_state.queued_prompts.is_empty()
                    || !self.pending_notes.is_empty()
                {
                    return Err(StatusCode::CONFLICT);
                }
                let text = text.trim();
                if text.is_empty()
                    || text.starts_with('/')
                    || text
                        .split_whitespace()
                        .filter_map(|t| t.strip_prefix('@'))
                        .any(|p| ImageInput::media_type_for(Path::new(p)).is_some())
                    || text
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
                {
                    return Err(StatusCode::BAD_REQUEST);
                }
                self.chat_state.queued_prompts.push_back(QueuedPrompt {
                    text: text.to_owned(),
                    images: Vec::new(),
                });
            }
            Action::Decide { id, approve } => {
                if self
                    .pending_approval
                    .as_ref()
                    .is_none_or(|p| p.id.to_string() != id)
                {
                    return Err(StatusCode::CONFLICT);
                }
                self.resolve_approval(approve);
                self.push_system(if approve {
                    "Approved from Remote."
                } else {
                    "Denied from Remote."
                });
            }
            Action::Status => {}
        }
        // Never include local system messages (pairing key), unsent input or image bytes.
        let mut entries: Vec<_> = self
            .chat_state
            .entries
            .iter()
            .rev()
            .filter_map(|entry| {
                let (role, text) = match entry {
                    ChatEntry::User(t) => ("You", t),
                    ChatEntry::Assistant(t) => ("Ecliven", t),
                    ChatEntry::Error(t) => ("Error", t),
                    ChatEntry::System(t) if t.starts_with("Goal #") => ("Goal", t),
                    ChatEntry::ToolCall { summary, .. } => ("Tool", summary),
                    ChatEntry::ToolResult { diff: Some(t), .. } => ("Diff", t),
                    _ => return None,
                };
                Some(json!({"role":role,"text":crate::tools::truncate_str(text,8192)}))
            })
            .take(20)
            .collect();
        entries.reverse();
        let approval=self.pending_approval.as_ref().map(|p|json!({
            "id":p.id.to_string(),"tool":p.tool_name,"summary":p.preview.summary,"diff":p.preview.diff
        }));
        Ok(
            json!({"busy":self.is_busy,"mode":self.mode_label(),"entries":entries,"approval":approval,
            "question":self.pending_question.is_some(),
            "stream":crate::tools::truncate_str(&self.chat_state.streaming_buffer,8192)}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn decisions_are_bound_to_the_displayed_call_and_single_use() {
        let mut app = App::new(AppConfig::default_for_workspace(".".into()), None, None);
        let (respond_to, rx) = oneshot::channel();
        let id = Uuid::new_v4();
        app.pending_approval = Some(PendingApproval {
            id,
            tool_name: "edit_file".into(),
            preview: ToolPreview {
                summary: "edit".into(),
                diff: None,
            },
            respond_to,
        });
        let decide = |id: Uuid| Action::Decide {
            id: id.to_string(),
            approve: true,
        };
        assert_eq!(
            app.remote_action(decide(Uuid::new_v4())),
            Err(StatusCode::CONFLICT)
        );
        app.remote_action(decide(id)).unwrap();
        assert!(rx.await.unwrap());
        assert_eq!(app.remote_action(decide(id)), Err(StatusCode::CONFLICT));
    }

    #[tokio::test]
    async fn remote_excludes_secrets_and_preserves_local_drafts() {
        let mut app = App::new(AppConfig::default_for_workspace(".".into()), None, None);
        app.push_system("private-key");
        app.input = "local draft".into();
        let status = app.remote_action(Action::Status).unwrap().to_string();
        assert!(!status.contains("private-key") && !status.contains("local draft"));
        let prompt = |text: &str| Action::Prompt {
            text: text.to_owned(),
        };
        assert_eq!(
            app.remote_action(prompt(" /approval auto-all")),
            Err(StatusCode::BAD_REQUEST)
        );
        assert_eq!(
            app.remote_action(prompt("attach @../private.png")),
            Err(StatusCode::BAD_REQUEST)
        );
        app.remote_action(prompt("check this")).unwrap();
        assert_eq!(app.input, "local draft");
        assert_eq!(
            app.chat_state.queued_prompts.front().unwrap().text,
            "check this"
        );
    }
}
