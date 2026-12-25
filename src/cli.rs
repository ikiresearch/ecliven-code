use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::config::{ApprovalMode, CliOverrides, ProviderKind};
use crate::swarm::domain::SwarmDomain;
use crate::tools::sandbox::SandboxMode;

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Check for a new release on GitHub and update the Ecliven CLI binary
    Update {
        /// Only check if a newer version is available without installing
        #[arg(long = "check")]
        check_only: bool,

        /// Install a specific release tag (e.g. v0.2.0)
        #[arg(long = "version")]
        version: Option<String>,
    },
    /// List available models automatically discovered for the active provider or CLI
    Models,
    /// List saved chat sessions for this workspace (use --all for every workspace)
    Sessions {
        #[arg(long = "all")]
        all: bool,
    },
    /// Resume a saved chat session (latest one for this workspace if no ID is given)
    Resume {
        /// Session ID or unique prefix
        id: Option<String>,
    },
    /// List configured MCP servers and the tools they expose
    Mcp,
    /// Trust this workspace so its .ecliven.toml may enable MCP servers, custom provider commands/URLs, auto-approval and unsandboxed commands
    Trust {
        /// Forget the saved decision for this workspace
        #[arg(long)]
        revoke: bool,
        /// Keep the executable project settings disabled without asking again
        #[arg(long, conflicts_with = "revoke")]
        deny: bool,
    },
    /// Refresh the project code index (only changed files are re-parsed)
    Index {
        /// Drop the index and re-parse every file
        #[arg(long)]
        rebuild: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSandboxMode {
    ReadOnly,
    WorkspaceWrite,
    DangerFullAccess,
}

impl From<CliSandboxMode> for SandboxMode {
    fn from(value: CliSandboxMode) -> Self {
        match value {
            CliSandboxMode::ReadOnly => SandboxMode::ReadOnly,
            CliSandboxMode::WorkspaceWrite => SandboxMode::WorkspaceWrite,
            CliSandboxMode::DangerFullAccess => SandboxMode::DangerFullAccess,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSwarmDomain {
    /// Multi-agent Code Swarm (3 parallel coders -> Master CHIEF combines best code)
    Code,
    /// Defensive Security Swarm — Defense mode (alias for security-defense)
    Security,
    /// Defensive Security Swarm — Code & folder vulnerability audit
    SecurityDefense,
    /// Defensive Security Swarm — STRIDE threat model, config/deps & hardening
    SecurityThreat,
    /// Independent candidates in isolated copies; the winner is chosen by tests
    Competitive,
    /// One agent per area (database, backend, frontend, security, testing)
    Collaborative,
    /// Red Eclipse: red team attack paths, blue team fixes, verified rounds
    RedEclipse,
}

impl From<CliSwarmDomain> for SwarmDomain {
    fn from(value: CliSwarmDomain) -> Self {
        match value {
            CliSwarmDomain::Code => SwarmDomain::Code,
            CliSwarmDomain::Security | CliSwarmDomain::SecurityDefense => {
                SwarmDomain::security_defense()
            }
            CliSwarmDomain::SecurityThreat => SwarmDomain::security_threat(),
            CliSwarmDomain::Competitive => SwarmDomain::Competitive,
            CliSwarmDomain::Collaborative => SwarmDomain::Collaborative,
            CliSwarmDomain::RedEclipse => SwarmDomain::RedEclipse,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliProvider {
    Anthropic,
    Openai,
    Openrouter,
    Gateway,
    Ollama,
    Codex,
    Agy,
    Claude,
    Opencode,
    Gemini,
    Cli,
}

impl From<CliProvider> for ProviderKind {
    fn from(value: CliProvider) -> Self {
        match value {
            CliProvider::Anthropic => ProviderKind::Anthropic,
            CliProvider::Openai => ProviderKind::OpenAi,
            CliProvider::Openrouter => ProviderKind::OpenRouter,
            CliProvider::Gateway => ProviderKind::Gateway,
            CliProvider::Ollama => ProviderKind::Ollama,
            CliProvider::Codex => ProviderKind::CodexCli,
            CliProvider::Agy => ProviderKind::AgyCli,
            CliProvider::Claude => ProviderKind::ClaudeCli,
            CliProvider::Opencode => ProviderKind::OpenCodeCli,
            CliProvider::Gemini => ProviderKind::GeminiCli,
            CliProvider::Cli => ProviderKind::CustomCli,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliApprovalMode {
    Ask,
    AutoEdit,
    AutoAll,
}

impl From<CliApprovalMode> for ApprovalMode {
    fn from(value: CliApprovalMode) -> Self {
        match value {
            CliApprovalMode::Ask => ApprovalMode::Ask,
            CliApprovalMode::AutoEdit => ApprovalMode::AutoEdit,
            CliApprovalMode::AutoAll => ApprovalMode::AutoAll,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ecliven",
    version,
    about = "Ecliven Code - Terminal-first AI coding agent in Rust"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Enable the project's executable settings for this run without saving a trust decision
    #[arg(long = "trust-workspace", global = true)]
    pub trust_workspace: bool,

    /// Working directory for the coding session (defaults to current directory)
    #[arg(short = 'd', long = "dir")]
    pub dir: Option<PathBuf>,

    /// AI provider or connected CLI (anthropic, openai, openrouter, gateway, ollama, codex, agy, claude, opencode, gemini, cli)
    #[arg(short = 'p', long = "provider", value_enum)]
    pub provider: Option<CliProvider>,

    /// Model name override
    #[arg(short = 'm', long = "model")]
    pub model: Option<String>,

    /// Approval policy for mutating tools (ask, auto-edit, auto-all)
    #[arg(long = "approval", value_enum)]
    pub approval: Option<CliApprovalMode>,

    /// OS sandbox for run_command (read-only, workspace-write, danger-full-access)
    #[arg(long = "sandbox", value_enum)]
    pub sandbox: Option<CliSandboxMode>,

    /// Saver mode: cheapest models, shorter outputs and earlier compaction
    #[arg(long = "saver")]
    pub saver: bool,

    /// Continue a saved session (ID, unique prefix, or "last") in the TUI or with --prompt
    #[arg(long = "resume")]
    pub resume: Option<String>,

    /// Start directly in Swarm mode (code, security, security-defense, security-threat, competitive, collaborative, red-eclipse)
    #[arg(short = 's', long = "swarm", value_enum)]
    pub swarm: Option<CliSwarmDomain>,

    /// Optional relative folder or file path inside the workspace to focus Swarm analysis on
    #[arg(long = "scope")]
    pub scope: Option<String>,

    /// Open the interactive setup wizard (Terms, Telemetry, Folder picker)
    #[arg(long = "setup")]
    pub setup: bool,

    /// Run a single non-interactive prompt and print the response to stdout
    #[arg(short = 'r', long = "prompt")]
    pub prompt: Option<String>,

    /// Unattended benchmark/CI mode: disables ask_user, auto-approves tools (unless --approval is set), skips update checks, and exits non-zero on error
    #[arg(long = "non-interactive")]
    pub non_interactive: bool,

    /// Write a structured JSON trajectory (events, token usage, duration, status) to this file
    #[arg(long = "trajectory")]
    pub trajectory: Option<PathBuf>,

    /// Override maximum agent tool iterations for this run
    #[arg(long = "max-iterations")]
    pub max_iterations: Option<usize>,
}

impl Cli {
    pub fn to_overrides(&self) -> CliOverrides {
        let approval_mode = self.approval.map(Into::into).or_else(|| {
            self.non_interactive.then_some(ApprovalMode::AutoAll)
        });
        CliOverrides {
            provider: self.provider.map(Into::into),
            model: self.model.clone(),
            approval_mode,
            sandbox_mode: self.sandbox.map(Into::into),
            saver_mode: self.saver,
            trust_workspace: self.trust_workspace,
        }
    }
}
