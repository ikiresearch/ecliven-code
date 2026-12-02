//! Structured JSON trajectory and metrics export for headless / benchmark runs.

use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::ai::TokenUsage;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrajectoryUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub turns: usize,
    pub tool_calls: usize,
    pub tool_errors: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TrajectoryEvent {
    Assistant {
        elapsed_ms: u64,
        content: String,
    },
    ToolStart {
        elapsed_ms: u64,
        tool: String,
        summary: String,
    },
    ToolResult {
        elapsed_ms: u64,
        tool: String,
        is_error: bool,
        output: String,
    },
    Notice {
        elapsed_ms: u64,
        message: String,
    },
    Error {
        elapsed_ms: u64,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trajectory {
    pub version: String,
    pub started_at_unix: u64,
    pub duration_ms: u64,
    pub provider: String,
    pub model: String,
    pub workspace: String,
    pub non_interactive: bool,
    pub prompt: String,
    pub events: Vec<TrajectoryEvent>,
    pub usage: TrajectoryUsage,
    pub final_response: String,
    pub success: bool,
    pub error: Option<String>,
    #[serde(skip)]
    started: Option<Instant>,
}

impl Trajectory {
    pub fn start(
        provider: impl Into<String>,
        model: impl Into<String>,
        workspace: &Path,
        non_interactive: bool,
        prompt: impl Into<String>,
    ) -> Self {
        let started_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            started_at_unix,
            duration_ms: 0,
            provider: provider.into(),
            model: model.into(),
            workspace: workspace.display().to_string(),
            non_interactive,
            prompt: prompt.into(),
            events: Vec::new(),
            usage: TrajectoryUsage::default(),
            final_response: String::new(),
            success: true,
            error: None,
            started: Some(Instant::now()),
        }
    }

    fn elapsed_ms(&self) -> u64 {
        self.started
            .map(|s| s.elapsed().as_millis() as u64)
            .unwrap_or(0)
    }

    pub fn record_assistant(&mut self, content: &str, usage: Option<&TokenUsage>) {
        self.usage.turns += 1;
        if let Some(u) = usage {
            self.usage.input_tokens += u64::from(u.input_tokens);
            self.usage.output_tokens += u64::from(u.output_tokens);
            self.usage.cache_read_tokens += u64::from(u.cache_read_tokens);
        }
        if !content.is_empty() {
            self.final_response = content.to_string();
        }
        self.events.push(TrajectoryEvent::Assistant {
            elapsed_ms: self.elapsed_ms(),
            content: content.to_string(),
        });
    }

    pub fn record_tool_start(&mut self, tool: &str, summary: &str) {
        self.usage.tool_calls += 1;
        self.events.push(TrajectoryEvent::ToolStart {
            elapsed_ms: self.elapsed_ms(),
            tool: tool.to_string(),
            summary: summary.to_string(),
        });
    }

    pub fn record_tool_result(&mut self, tool: &str, is_error: bool, output: &str) {
        if is_error {
            self.usage.tool_errors += 1;
        }
        self.events.push(TrajectoryEvent::ToolResult {
            elapsed_ms: self.elapsed_ms(),
            tool: tool.to_string(),
            is_error,
            output: output.to_string(),
        });
    }

    pub fn record_notice(&mut self, message: &str) {
        self.events.push(TrajectoryEvent::Notice {
            elapsed_ms: self.elapsed_ms(),
            message: message.to_string(),
        });
    }

    pub fn record_error(&mut self, message: &str) {
        self.success = false;
        self.error = Some(message.to_string());
        self.events.push(TrajectoryEvent::Error {
            elapsed_ms: self.elapsed_ms(),
            message: message.to_string(),
        });
    }

    pub fn finish(&mut self) {
        self.duration_ms = self.elapsed_ms();
    }

    pub fn write_to(&mut self, path: &Path) -> std::io::Result<()> {
        self.finish();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn records_events_usage_and_writes_valid_json() {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("sub").join("traj.json");
        let mut traj = Trajectory::start("openai", "test-model", dir.path(), true, "Fix bug");
        traj.record_tool_start("read_file", "read_file src/lib.rs");
        traj.record_tool_result("read_file", false, "fn main() {}");
        traj.record_assistant(
            "Done.",
            Some(&TokenUsage {
                input_tokens: 100,
                output_tokens: 20,
                cache_read_tokens: 50,
                ..Default::default()
            }),
        );
        traj.write_to(&out).unwrap();

        let loaded: Trajectory =
            serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        assert!(loaded.success);
        assert!(loaded.non_interactive);
        assert_eq!(loaded.final_response, "Done.");
        assert_eq!(loaded.usage.input_tokens, 100);
        assert_eq!(loaded.usage.output_tokens, 20);
        assert_eq!(loaded.usage.cache_read_tokens, 50);
        assert_eq!(loaded.usage.tool_calls, 1);
        assert_eq!(loaded.usage.tool_errors, 0);
        assert_eq!(loaded.events.len(), 3);
    }

    #[test]
    fn marks_failure_on_error() {
        let dir = TempDir::new().unwrap();
        let mut traj = Trajectory::start("openai", "test-model", dir.path(), true, "Fix bug");
        traj.record_error("Reached maximum tool iterations (10)");
        traj.finish();
        assert!(!traj.success);
        assert_eq!(
            traj.error.as_deref(),
            Some("Reached maximum tool iterations (10)")
        );
    }
}
