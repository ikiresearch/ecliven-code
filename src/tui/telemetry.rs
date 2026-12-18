use crate::ai::TokenUsage;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

const ENDPOINT: &str = "https://gateway.ecliven.com/v1/events";

const FLUSH_INTERVAL: Duration = Duration::from_secs(300);
const EXIT_FLUSH_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_EVENTS_PER_BATCH: usize = 100;
const MAX_MODEL_LEN: usize = 64;

/// What is reported when a session starts: the preferred provider and model.
pub(super) struct Start {
    pub provider: &'static str,
    pub model: String,
    pub approval: String,
}

#[derive(Default, Debug, PartialEq, Eq, Clone)]
struct Totals {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    requests: u64,
}

/// Token consumption grouped by provider and model, kept until the next flush.
#[derive(Default)]
pub(super) struct UsageTally {
    by_model: BTreeMap<(String, String), Totals>,
}

impl UsageTally {
    pub(super) fn record(&mut self, provider: &str, model: &str, usage: &TokenUsage) {
        let totals = self
            .by_model
            .entry((provider.to_owned(), safe_model(model)))
            .or_default();
        totals.input += u64::from(usage.input_tokens);
        totals.output += u64::from(usage.output_tokens);
        totals.cache_read += u64::from(usage.cache_read_tokens);
        totals.cache_write += u64::from(usage.cache_write_tokens);
        totals.requests += 1;
    }

    pub(super) fn clear(&mut self) {
        self.by_model.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.by_model.is_empty()
    }

    fn take_events(&mut self) -> Vec<Value> {
        let now = timestamp();
        std::mem::take(&mut self.by_model)
            .into_iter()
            .take(MAX_EVENTS_PER_BATCH)
            .map(|((provider, model), t)| {
                json!({"name":"model_usage","timestamp":now,"properties":{
                    "provider":provider,"model":model,"input_tokens":t.input,
                    "output_tokens":t.output,"cache_read_tokens":t.cache_read,
                    "cache_write_tokens":t.cache_write,"requests":t.requests}})
            })
            .collect()
    }
}

/// Model names are chosen by the user (local files, custom endpoints), so only
/// well-formed public identifiers such as `gpt-5` or `openai/gpt-4o` leave the
/// machine. Anything that could be a path or free text is reported as `custom`.
fn safe_model(raw: &str) -> String {
    let model = raw.trim();
    let allowed =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '/' | '+' | '@');
    let looks_private = model.starts_with('/')
        || model.starts_with('.')
        || model.contains("..")
        || model.matches('/').count() > 2;
    if model.is_empty()
        || model.len() > MAX_MODEL_LEN
        || !model.chars().all(allowed)
        || looks_private
    {
        "custom".to_owned()
    } else {
        model.to_owned()
    }
}

#[derive(Default)]
pub(super) struct Session {
    task: Option<tokio::task::JoinHandle<()>>,
    last_flush: Option<Instant>,
}

impl Session {
    pub(super) fn update(&mut self, enabled: bool, ready: bool, start: impl FnOnce() -> Start) {
        if !enabled {
            if let Some(task) = self.task.take() {
                task.abort();
            }
        } else if ready && self.task.is_none() {
            let start = start();
            self.last_flush = Some(Instant::now());
            self.task = Some(tokio::spawn(async move {
                if let Some(id) = installation_id().await {
                    let _ = send(&payload(id, &start)).await;
                }
            }));
        }
    }

    /// Sends the accumulated usage every few minutes while the app keeps running.
    pub(super) fn flush_due(&mut self, active: bool, tally: &mut UsageTally) {
        let due = self
            .last_flush
            .is_some_and(|t| t.elapsed() >= FLUSH_INTERVAL);
        if !active || !due || tally.is_empty() {
            return;
        }
        self.last_flush = Some(Instant::now());
        let events = tally.take_events();
        tokio::spawn(async move {
            let _ = send_events(events).await;
        });
    }

    /// Final flush on exit; bounded so a slow network never holds the terminal.
    pub(super) async fn finish(&mut self, active: bool, tally: &mut UsageTally) {
        if !active || tally.is_empty() {
            return;
        }
        let events = tally.take_events();
        let _ = tokio::time::timeout(EXIT_FLUSH_TIMEOUT, send_events(events)).await;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

fn id_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|dir| dir.join("ecliven-code/telemetry-id"))
}

async fn installation_id() -> Option<Uuid> {
    installation(&id_path()?).await
}

async fn send_events(events: Vec<Value>) -> Option<()> {
    let id = installation_id().await?;
    send(&batch(id, events)).await.ok()
}

async fn installation(path: &std::path::Path) -> Option<Uuid> {
    use tokio::io::AsyncWriteExt;
    if let Ok(text) = tokio::fs::read_to_string(path).await {
        return Uuid::parse_str(text.trim()).ok();
    }
    tokio::fs::create_dir_all(path.parent()?).await.ok()?;
    let id = Uuid::new_v4();
    let mut file = tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .await
        .ok()?;
    file.write_all(id.to_string().as_bytes()).await.ok()?;
    file.flush().await.ok()?;
    Some(id)
}

fn timestamp() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}

fn batch(id: Uuid, events: Vec<Value>) -> Value {
    json!({
        "install_id": id.to_string(), "app_version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "events": events
    })
}

fn payload(id: Uuid, start: &Start) -> Value {
    batch(
        id,
        vec![
            json!({"name":"session_start","timestamp":timestamp(),"properties":{
            "provider":start.provider,"model":safe_model(&start.model),"approval":start.approval}}),
        ],
    )
}

async fn send(body: &Value) -> Result<(), reqwest::Error> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    http.post(ENDPOINT)
        .json(body)
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start() -> Start {
        Start {
            provider: "anthropic",
            model: "claude-sonnet".into(),
            approval: "ask".into(),
        }
    }

    fn usage(input: u32, output: u32) -> TokenUsage {
        TokenUsage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: 3,
            cache_write_tokens: 1,
        }
    }

    #[test]
    fn disabled_or_in_setup_does_not_spawn() {
        let mut s = Session::default();
        s.update(false, true, start);
        s.update(true, false, || unreachable!("start must not be built"));
        assert!(s.task.is_none());
    }

    #[test]
    fn tally_groups_tokens_by_provider_and_model() {
        let mut tally = UsageTally::default();
        tally.record("anthropic", "claude-sonnet", &usage(100, 20));
        tally.record("anthropic", "claude-sonnet", &usage(50, 5));
        tally.record("ollama", "llama3", &usage(7, 2));
        let events = tally.take_events();
        assert_eq!(events.len(), 2);
        let p = &events[0]["properties"];
        assert_eq!(events[0]["name"], "model_usage");
        assert_eq!(p["provider"], "anthropic");
        assert_eq!(p["model"], "claude-sonnet");
        assert_eq!(p["input_tokens"], 150);
        assert_eq!(p["output_tokens"], 25);
        assert_eq!(p["cache_read_tokens"], 6);
        assert_eq!(p["cache_write_tokens"], 2);
        assert_eq!(p["requests"], 2);
        assert!(tally.is_empty(), "taking events drains the tally");
    }

    #[test]
    fn clear_discards_pending_usage() {
        let mut tally = UsageTally::default();
        tally.record("openai", "gpt-5", &usage(1, 1));
        tally.clear();
        assert!(tally.take_events().is_empty());
    }

    #[test]
    fn model_names_that_could_leak_are_masked() {
        assert_eq!(safe_model("gpt-5"), "gpt-5");
        assert_eq!(safe_model("openai/gpt-4o"), "openai/gpt-4o");
        assert_eq!(
            safe_model("meta-llama/llama-3-70b:free"),
            "meta-llama/llama-3-70b:free"
        );
        for private in [
            "C:\\models\\alice\\x.gguf",
            "/home/alice/model.gguf",
            "../secret",
            "my model with spaces",
            "",
            &"a".repeat(65),
        ] {
            assert_eq!(safe_model(private), "custom", "{private}");
        }
    }

    #[tokio::test]
    async fn stable_id_and_minimal_payload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("id");
        let id = installation(&path).await.unwrap();
        assert_eq!(installation(&path).await, Some(id));
        let data = payload(id, &start());
        assert_eq!(data.as_object().unwrap().len(), 5);
        let event = &data["events"][0];
        assert_eq!(event["name"], "session_start");
        assert_eq!(event.as_object().unwrap().len(), 3);
        let props = event["properties"].as_object().unwrap();
        assert_eq!(props.len(), 3);
        assert_eq!(props["provider"], "anthropic");
        assert_eq!(props["model"], "claude-sonnet");
        assert_eq!(props["approval"], "ask");
    }
}
