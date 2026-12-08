//! End-to-end checks of the `linking-disc` binary.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_source::{InputIdentity, identify_in};

const SUBCOMMANDS: [&str; 5] = ["inventory", "extract", "build", "verify", "tools"];

/// Bytes that are not a known input.
const UNKNOWN_IMAGE: &[u8] = b"not a known disc image";

fn linking_disc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

/// A fresh, empty working directory for one test.
fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linking-disc-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

/// A working directory with the unknown image as the single `.iso` in `source/`.
fn work_dir_with_unknown_source(name: &str) -> PathBuf {
    let dir = work_dir(name);
    fs::create_dir(dir.join("source")).unwrap();
    fs::write(dir.join("source/disc.iso"), UNKNOWN_IMAGE).unwrap();
    dir
}

fn unknown_sha256() -> String {
    let size = UNKNOWN_IMAGE.len() as u64;
    match identify_in(Cursor::new(UNKNOWN_IMAGE), size, &[]).unwrap() {
        InputIdentity::Unknown { sha256, .. } => sha256.to_string(),
        known => panic!("identified as {known:?}"),
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn help_lists_all_subcommands_and_source_flags() {
    let dir = work_dir("help");
    let output = linking_disc(&dir, &["--help"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for name in SUBCOMMANDS.iter().chain(&[
        "--source",
        "--allow-unknown-input",
        "--tool",
        "--allow-tool-mismatch",
    ]) {
        assert!(
            stdout.contains(name),
            "`{name}` missing from --help:\n{stdout}"
        );
    }
}

#[test]
fn version_names_the_crate_version_and_the_commit() {
    let dir = work_dir("version");
    let output = linking_disc(&dir, &["--version"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let version = stdout.trim().strip_prefix("linking-disc ").unwrap();
    let (crate_version, commit) = version.split_once('+').unwrap();
    assert_eq!(crate_version, env!("CARGO_PKG_VERSION"));
    let is_commit = commit.len() == 13
        && commit.starts_with('g')
        && commit[1..].bytes().all(|b| b.is_ascii_hexdigit());
    assert!(is_commit || commit == "unknown", "{stdout}");
}

#[test]
fn unknown_input_is_rejected_with_its_hash() {
    let dir = work_dir_with_unknown_source("reject");
    let output = linking_disc(&dir, &["extract"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("unknown source image"), "{stderr}");
    assert!(stderr.contains(&unknown_sha256()), "{stderr}");
    assert!(stderr.contains("--allow-unknown-input"), "{stderr}");
    assert!(!stderr.contains("not implemented"), "{stderr}");
}

#[test]
fn unknown_input_is_accepted_with_a_warning_when_allowed() {
    let dir = work_dir_with_unknown_source("allow");
    let output = linking_disc(&dir, &["build", "--allow-unknown-input"]);
    fs::remove_dir_all(&dir).unwrap();
    let stderr = stderr(&output);
    assert!(stderr.contains("warning: unknown source image"), "{stderr}");
    assert!(stderr.contains(&unknown_sha256()), "{stderr}");
    assert!(stderr.contains("unverified"), "{stderr}");
    assert!(stderr.contains("not implemented"), "{stderr}");
}

#[test]
fn source_flag_overrides_the_default_directory() {
    let dir = work_dir("flag");
    fs::write(dir.join("elsewhere.img"), UNKNOWN_IMAGE).unwrap();
    let output = linking_disc(
        &dir,
        &[
            "--source",
            "elsewhere.img",
            "--allow-unknown-input",
            "build",
        ],
    );
    fs::remove_dir_all(&dir).unwrap();
    let stderr = stderr(&output);
    assert!(stderr.contains("elsewhere.img"), "{stderr}");
    assert!(stderr.contains("not implemented"), "{stderr}");
}

#[test]
fn missing_source_is_an_error() {
    let dir = work_dir("missing");
    let output = linking_disc(&dir, &["inventory"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("--source"), "{stderr}");
}

#[test]
fn unimplemented_subcommands_fail_as_such() {
    let dir = work_dir_with_unknown_source("subcommands");
    for name in ["build", "verify"] {
        let output = linking_disc(&dir, &[name, "--allow-unknown-input"]);
        assert!(!output.status.success(), "`{name}` exited successfully");
        let stderr = stderr(&output);
        assert!(
            stderr.contains("not implemented"),
            "`{name}` stderr lacks \"not implemented\":\n{stderr}"
        );
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// Writes an executable fake `genisoimage` that prints `version` when asked.
#[cfg(unix)]
fn fake_genisoimage(dir: &Path, version: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("genisoimage");
    fs::write(&path, format!("#!/bin/sh\necho '{version}'\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
/// Runs `linking-disc`, retrying while a fake tool written by this test is still held
/// open by a process forked concurrently by another test ("text file busy").
fn linking_disc_with_fake_tool(dir: &Path, args: &[&str]) -> Output {
    for _ in 0..50 {
        let output = linking_disc(dir, args);
        if !stderr(&output).contains("busy") {
            return output;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the fake tool stayed busy");
}

#[cfg(unix)]
#[test]
fn tools_checks_the_pinned_version() {
    let pinned = ld_cache::ToolPin::pinned("genisoimage").unwrap().version;
    let dir = work_dir("tools-match");
    let fake = fake_genisoimage(&dir, &pinned);
    let tool_arg = format!("genisoimage={}", fake.display());
    let output = linking_disc_with_fake_tool(&dir, &["--tool", &tool_arg, "tools", "genisoimage"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(&pinned), "{stdout}");
}

#[cfg(unix)]
#[test]
fn tool_version_mismatch_is_an_error_unless_allowed() {
    let dir = work_dir("tools-mismatch");
    let fake = fake_genisoimage(&dir, "genisoimage 0.0");
    let tool_arg = format!("genisoimage={}", fake.display());

    let rejected =
        linking_disc_with_fake_tool(&dir, &["--tool", &tool_arg, "tools", "genisoimage"]);
    let allowed = linking_disc_with_fake_tool(
        &dir,
        &[
            "--tool",
            &tool_arg,
            "--allow-tool-mismatch",
            "tools",
            "genisoimage",
        ],
    );
    fs::remove_dir_all(&dir).unwrap();

    assert!(!rejected.status.success());
    let rejected = stderr(&rejected);
    assert!(rejected.contains("not the pinned version"), "{rejected}");
    assert!(rejected.contains("genisoimage 0.0"), "{rejected}");
    assert!(rejected.contains("--allow-tool-mismatch"), "{rejected}");

    assert!(allowed.status.success(), "{}", stderr(&allowed));
    assert!(
        stderr(&allowed).contains("warning:"),
        "{}",
        stderr(&allowed)
    );
}

#[test]
fn missing_tool_is_an_error() {
    let dir = work_dir("tools-missing");
    let output = linking_disc(
        &dir,
        &[
            "--tool",
            "genisoimage=no/such/genisoimage",
            "tools",
            "genisoimage",
        ],
    );
    fs::remove_dir_all(&dir).unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("genisoimage not found"), "{stderr}");
}

#[test]
fn unpinned_tool_is_rejected() {
    let dir = work_dir("tools-unpinned");
    let output = linking_disc(&dir, &["--tool", "mkisofs=/bin/true", "tools"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("not one of the pinned tools"), "{stderr}");
}
