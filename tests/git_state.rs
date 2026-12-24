#![cfg(unix)]

//! Regression: the per-turn `git status` must not run code from `.git/config`
//! outside the sandbox.

use std::path::{Path, PathBuf};
use std::process::Command;

use ecliven_code::knowledge::brief::git_state;
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn helper() -> Option<PathBuf> {
    cfg!(target_os = "linux").then(|| PathBuf::from(env!("CARGO_BIN_EXE_ecliven")))
}

/// A workspace under the crate's target dir: not a temp dir, so the read-only
/// sandbox does not allow writes to it.
fn repo() -> Option<TempDir> {
    let ws = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    if !git(ws.path(), &["init", "-q"]) {
        eprintln!("skipping: git is not available");
        return None;
    }
    git(ws.path(), &["config", "user.email", "test@example.com"]);
    git(ws.path(), &["config", "user.name", "test"]);
    Some(ws)
}

#[test]
fn git_state_disables_core_fsmonitor() {
    let Some(ws) = repo() else { return };
    // The marker lives in a temp dir, which stays writable inside the read-only
    // sandbox: only `-c core.fsmonitor=false` keeps the hook from running.
    let marker_dir = TempDir::new().unwrap();
    let marker = marker_dir.path().join("fsmonitor-ran");
    std::fs::write(ws.path().join("a.txt"), "data").unwrap();
    let hook = format!("touch '{}'; false", marker.display());
    assert!(git(ws.path(), &["config", "core.fsmonitor", &hook]));

    // Sanity check: a plain `git status` does run the hook on this git version.
    git(ws.path(), &["status", "--porcelain"]);
    if !marker.exists() {
        eprintln!("skipping: this git does not run core.fsmonitor hooks");
        return;
    }
    std::fs::remove_file(&marker).unwrap();

    let state = git_state(ws.path(), 8, helper().as_deref());
    assert!(
        !marker.exists(),
        "git_state executed the repository's core.fsmonitor command"
    );
    let state = state.expect("git_state should still report the repository state");
    assert!(state.contains("a.txt"), "{state}");
}

#[cfg(target_os = "linux")]
fn landlock_enforced(ws: &Path) -> bool {
    let probe = ws.join("landlock-probe");
    let _ = Command::new(env!("CARGO_BIN_EXE_ecliven"))
        .args(["__sandbox", "read-only", "off", "--", "sh", "-c"])
        .arg(format!("touch '{}'", probe.display()))
        .output();
    let enforced = !probe.exists();
    let _ = std::fs::remove_file(&probe);
    enforced
}

/// Clean filters from `.gitattributes` + `.git/config` cannot be disabled with
/// `-c`; they must stay inside the read-only sandbox.
#[cfg(target_os = "linux")]
#[test]
fn git_state_runs_git_in_the_read_only_sandbox() {
    let Some(ws) = repo() else { return };
    if !landlock_enforced(ws.path()) {
        eprintln!("skipping: Landlock not enforced on this kernel");
        return;
    }
    let marker = ws.path().join("filter-wrote-here");
    std::fs::write(ws.path().join(".gitattributes"), "*.txt filter=probe\n").unwrap();
    std::fs::write(ws.path().join("a.txt"), "data\n").unwrap();
    assert!(git(ws.path(), &["add", "."]));
    assert!(git(ws.path(), &["commit", "-qm", "init"]));
    let filter = format!("touch '{}'; cat", marker.display());
    assert!(git(ws.path(), &["config", "filter.probe.clean", &filter]));

    // Same content, new mtime: git re-reads the file through the clean filter.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(ws.path().join("a.txt"), "data\n").unwrap();
    git(ws.path(), &["status", "--porcelain"]);
    if !marker.exists() {
        eprintln!("skipping: this git did not run the clean filter during status");
        return;
    }
    std::fs::remove_file(&marker).unwrap();
    std::fs::write(ws.path().join("a.txt"), "data\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(ws.path().join("a.txt"), "data\n").unwrap();

    let state = git_state(ws.path(), 8, helper().as_deref());
    assert!(
        !marker.exists(),
        "git_state let a repository filter write to the workspace"
    );
    assert!(state.is_some());
}

#[test]
fn git_state_outside_a_repository_is_none() {
    // Not under the crate's target dir, which sits inside this repository.
    let ws = TempDir::new().unwrap();
    assert_eq!(git_state(ws.path(), 8, helper().as_deref()), None);
}
