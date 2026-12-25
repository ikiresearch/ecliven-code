//! Central security policy applied to every tool call, independent of how each
//! tool is implemented: sandbox mode, platform support and approval mode.

use crate::config::ApprovalMode;
use crate::tools::sandbox::SandboxMode;
use crate::tools::{ToolContext, ToolError, ToolRisk};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Ask the user; `note` explains a forced prompt.
    Ask { note: Option<String> },
    Deny(String),
}

/// Whether `run_command` can be isolated by the OS on this platform.
pub fn os_sandbox_available() -> bool {
    cfg!(any(target_os = "linux", target_os = "macos"))
}

fn is_mcp(tool_name: &str) -> bool {
    tool_name.starts_with("mcp__")
}

pub fn evaluate(tool_name: &str, risk: ToolRisk, ctx: &ToolContext, approval: ApprovalMode) -> Decision {
    let mode = ctx.sandbox.mode;
    match risk {
        ToolRisk::FileWrite if mode == SandboxMode::ReadOnly => Decision::Deny(
            "read-only sandbox: file changes are disabled (switch with /sandbox workspace-write)".into(),
        ),
        ToolRisk::ShellExec if is_mcp(tool_name) && mode == SandboxMode::ReadOnly => Decision::Deny(
            "read-only sandbox: untrusted MCP tools are disabled because they run outside the sandbox".into(),
        ),
        ToolRisk::ShellExec
            if !is_mcp(tool_name) && ctx.sandbox.is_restricted() && !os_sandbox_available() =>
        {
            if mode == SandboxMode::ReadOnly {
                Decision::Deny("read-only sandbox is not available on this OS: commands are blocked".into())
            } else {
                Decision::Ask {
                    note: Some(format!(
                        "no OS sandbox on this platform: the command would run unsandboxed ({} requested)",
                        mode.as_str()
                    )),
                }
            }
        }
        _ if risk.requires_approval(approval) => Decision::Ask { note: None },
        _ => Decision::Allow,
    }
}

/// Auto allows small exact replacements in ordinary source files. New files,
/// bulk replacements, config, shell and external tools keep the normal prompt.
pub fn auto_approval(call: &crate::ai::ToolCall, ctx: &ToolContext) -> ApprovalMode {
    let args = &call.arguments;
    if call.name != "edit_file" || args["replace_all"].as_bool() == Some(true) {
        return ApprovalMode::Ask;
    }
    let Some(path) = args["path"].as_str().and_then(|p| ctx.resolve_write_path(p).ok()) else {
        return ApprovalMode::Ask;
    };
    let Ok(rel) = path.strip_prefix(&ctx.workspace_root) else {
        return ApprovalMode::Ask;
    };
    let ordinary = matches!(rel.extension().and_then(|ext| ext.to_str()),
        Some("rs" | "js" | "jsx" | "ts" | "tsx" | "py" | "go" | "css" | "html" | "md" | "java"));
    let sensitive = rel.iter().any(|part| {
        let name = part.to_string_lossy().to_lowercase();
        name.starts_with('.') || matches!(name.as_str(), "build.rs" | "setup.py" | "scripts" | "hooks")
            || name.contains("config.") || name.contains("secret") || name.contains("credential")
    });
    let small = ["old_string", "new_string"].iter().all(|key| {
        args[*key].as_str().is_some_and(|s| !s.trim().is_empty() && s.len() <= 4096 && s.lines().count() <= 60)
    });
    if ordinary && !sensitive && small {
        ApprovalMode::AutoEdit
    } else {
        ApprovalMode::Ask
    }
}

/// Defense in depth for write tools that may be called outside the agent loop.
pub fn check_file_write(ctx: &ToolContext) -> Result<(), ToolError> {
    match evaluate("file_write", ToolRisk::FileWrite, ctx, ApprovalMode::AutoAll) {
        Decision::Deny(reason) => Err(ToolError::PolicyDenied(reason)),
        _ => Ok(()),
    }
}

/// Blocks shell commands that would silently run without the requested isolation.
pub fn check_shell(ctx: &ToolContext) -> Result<(), ToolError> {
    match evaluate("run_command", ToolRisk::ShellExec, ctx, ApprovalMode::AutoAll) {
        Decision::Deny(reason) => Err(ToolError::PolicyDenied(reason)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::sandbox::SandboxPolicy;

    fn ctx(mode: SandboxMode) -> ToolContext {
        ToolContext::new(std::env::temp_dir(), 5).with_sandbox(SandboxPolicy::new(mode, true, Vec::new()))
    }

    #[test]
    fn auto_only_grants_limited_source_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let mut ctx = ToolContext::new(tmp.path().into(), 5);
        let mut call = crate::ai::ToolCall {
            id: "edit".into(),
            name: "edit_file".into(),
            arguments: serde_json::json!({"path":"lib.rs","old_string":"old","new_string":"new"}),
        };
        assert_eq!(auto_approval(&call, &ctx), ApprovalMode::AutoEdit);
        for path in ["build.rs", ".github/task.js", "credentials.py", "../escape.rs", ".env"] {
            call.arguments["path"] = path.into();
            assert_eq!(auto_approval(&call, &ctx), ApprovalMode::Ask);
        }
        call.arguments["path"] = "lib.rs".into();
        ctx.sandbox.mode = SandboxMode::ReadOnly;
        assert_eq!(auto_approval(&call, &ctx), ApprovalMode::Ask);
    }

    #[test]
    fn read_only_blocks_every_writer() {
        let ro = ctx(SandboxMode::ReadOnly);
        for (name, risk) in [("write_file", ToolRisk::FileWrite), ("apply_patch", ToolRisk::FileWrite), ("mcp__x__y", ToolRisk::ShellExec)] {
            assert!(matches!(evaluate(name, risk, &ro, ApprovalMode::AutoAll), Decision::Deny(_)), "{name}");
        }
        assert_eq!(evaluate("read_file", ToolRisk::ReadOnly, &ro, ApprovalMode::Ask), Decision::Allow);
        assert!(check_file_write(&ro).is_err());
        assert!(check_file_write(&ctx(SandboxMode::WorkspaceWrite)).is_ok());
    }

    #[test]
    fn approval_mode_still_applies() {
        let ww = ctx(SandboxMode::WorkspaceWrite);
        assert_eq!(
            evaluate("write_file", ToolRisk::FileWrite, &ww, ApprovalMode::Ask),
            Decision::Ask { note: None }
        );
        assert_eq!(evaluate("write_file", ToolRisk::FileWrite, &ww, ApprovalMode::AutoAll), Decision::Allow);
        let shell = evaluate("run_command", ToolRisk::ShellExec, &ww, ApprovalMode::AutoAll);
        if os_sandbox_available() {
            assert_eq!(shell, Decision::Allow);
        } else {
            assert!(matches!(shell, Decision::Ask { note: Some(_) }));
        }
        let full = ctx(SandboxMode::DangerFullAccess);
        assert_eq!(evaluate("run_command", ToolRisk::ShellExec, &full, ApprovalMode::AutoAll), Decision::Allow);
    }
}
