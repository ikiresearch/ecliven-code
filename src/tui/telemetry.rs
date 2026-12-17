use serde_json::{json, Value};
use std::time::Duration;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

const ENDPOINT: &str = "https://gateway.ecliven.com/v1/events";

#[derive(Default)]
pub(super) struct Session {
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Session {
    pub(super) fn update(&mut self, enabled: bool, ready: bool) {
        if !enabled {
            if let Some(task) = self.task.take() {
                task.abort();
            }
        } else if ready && self.task.is_none() {
            self.task = Some(tokio::spawn(async {
                if let Some(dir) = dirs::config_dir() {
                    let path = dir.join("ecliven-code/telemetry-id");
                    if let Some(id) = installation(&path).await {
                        let _ = send(id).await;
                    }
                }
            }));
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.update(false, false);
    }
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

fn payload(id: Uuid) -> Value {
    json!({
        "install_id": id.to_string(), "app_version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "events": [{"name":"session_start","timestamp":OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_default()}]
    })
}

async fn send(id: Uuid) -> Result<(), reqwest::Error> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    http.post(ENDPOINT)
        .json(&payload(id))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_or_in_setup_does_not_spawn() {
        let mut s = Session::default();
        s.update(false, true);
        s.update(true, false);
        assert!(s.task.is_none());
    }

    #[tokio::test]
    async fn stable_id_and_minimal_payload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("id");
        let id = installation(&path).await.unwrap();
        assert_eq!(installation(&path).await, Some(id));
        let data = payload(id);
        assert_eq!(data.as_object().unwrap().len(), 5);
        assert_eq!(data["events"][0]["name"], "session_start");
        assert_eq!(data["events"][0].as_object().unwrap().len(), 2);
    }
}
