//! End-to-end checks of the `linking-disc` binary.

use std::process::{Command, Output};

const SUBCOMMANDS: [&str; 4] = ["inventory", "extract", "build", "verify"];

fn linking_disc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

#[test]
fn help_lists_all_subcommands() {
    let output = linking_disc(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for name in SUBCOMMANDS {
        assert!(
            stdout.contains(name),
            "`{name}` missing from --help:\n{stdout}"
        );
    }
}

#[test]
fn every_subcommand_fails_as_not_implemented() {
    for name in SUBCOMMANDS {
        let output = linking_disc(&[name]);
        assert!(!output.status.success(), "`{name}` exited successfully");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("not implemented"),
            "`{name}` stderr lacks \"not implemented\":\n{stderr}"
        );
    }
}
