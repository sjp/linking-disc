//! End-to-end checks of the `linking-disc` binary.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_source::{InputIdentity, identify_in};

const SUBCOMMANDS: [&str; 4] = ["inventory", "extract", "build", "verify"];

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
    for name in SUBCOMMANDS
        .iter()
        .chain(&["--source", "--allow-unknown-input"])
    {
        assert!(
            stdout.contains(name),
            "`{name}` missing from --help:\n{stdout}"
        );
    }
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
    for name in ["inventory", "build", "verify"] {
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
