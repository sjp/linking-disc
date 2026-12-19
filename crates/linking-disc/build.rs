//! Captures the commit the binary is built from, for the pipeline version.
//!
//! `LD_GIT_COMMIT` is set to `g` and the first 12 hex digits of `HEAD`, or to `unknown`
//! outside a git checkout. Only committed state is looked at: uncommitted changes are
//! not marked, so the version, and the manifests it is recorded in, never depend on
//! them. The script reruns when `HEAD` or the branch it points to moves.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs git in the crate's directory and returns its trimmed standard output, or `None`
/// if it fails.
///
/// The directory is read when the script runs, not when it is compiled: Cargo can reuse
/// a compiled script for another checkout of the workspace that shares the target
/// directory, and a path fixed at compile time would then be the other checkout's.
fn git(args: &[&str]) -> Option<String> {
    #[allow(
        clippy::disallowed_methods,
        reason = "Cargo sets it for the script; it only locates the checkout"
    )]
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")?;
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_owned())
}

/// Tells Cargo to rerun the script when `path` changes, if it exists (a missing path
/// would make Cargo rerun it on every build).
fn watch(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let commit = git(&["rev-parse", "--short=12", "HEAD"]);
    if let Some(git_dir) = git(&["rev-parse", "--path-format=absolute", "--git-dir"]) {
        watch(&Path::new(&git_dir).join("HEAD"));
    }
    if let Some(common) = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]) {
        let common = PathBuf::from(common);
        watch(&common.join("packed-refs"));
        if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
            watch(&common.join(branch));
        }
    }
    let commit = commit.map_or_else(|| "unknown".to_owned(), |c| format!("g{c}"));
    println!("cargo:rustc-env=LD_GIT_COMMIT={commit}");
}
