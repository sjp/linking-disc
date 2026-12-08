//! The `verify` command on the synthetic game disc. The builds need the pinned external
//! tools and are skipped, with a message, where one is missing or where no hashes are
//! recorded for this CPU architecture.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_cache::tools::find_in_path;
use ld_testkit::game::game_iso;

fn linking_disc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

/// A fresh working directory for one test, with the synthetic disc in `source/`.
fn work_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linking-disc-verify-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("source")).unwrap();
    fs::write(dir.join("source/synthetic.iso"), game_iso()).unwrap();
    dir
}

/// Every tool the build runs, or `None` (with a message) if one is not installed.
fn installed_tools() -> Option<Vec<(&'static str, PathBuf)>> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut found = Vec::new();
    for tool in ["ffmpeg", "spumux", "dvdauthor", "genisoimage"] {
        let Some(binary) = find_in_path(tool, &path) else {
            eprintln!("skipped: {tool} is not installed");
            return None;
        };
        found.push((tool, binary));
    }
    Some(found)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A stand-in for ffmpeg that runs the real one with one more encoder option
/// (`-dc 9`, a higher DC precision) before `-q:v`, which only the still encoder passes.
/// It reports the real version, so the still stage's cache key does not change.
fn perturbed_ffmpeg(dir: &Path, ffmpeg: &Path) -> PathBuf {
    let path = dir.join("ffmpeg-perturbed");
    let script = format!(
        "#!/bin/sh\n\
         for arg; do\n  \
           shift\n  \
           if [ \"$arg\" = -q:v ]; then set -- \"$@\" -dc 9; fi\n  \
           set -- \"$@\" \"$arg\"\n\
         done\n\
         exec '{}' \"$@\"\n",
        ffmpeg.display()
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn verify_passes_and_names_a_perturbed_stage() {
    let Some(tools) = installed_tools() else {
        return;
    };
    let dir = work_dir("perturbed");
    // Written well before it runs, so that no process forked meanwhile still holds it
    // open for writing ("text file busy").
    let ffmpeg = &tools.iter().find(|(name, _)| *name == "ffmpeg").unwrap().1;
    let perturbed = perturbed_ffmpeg(&dir, ffmpeg);

    let output = linking_disc(&dir, &["verify", "--standard", "pal"]);
    let stderr = text(&output.stderr);
    if stderr.contains("no expected hashes") {
        eprintln!("skipped: no expected hashes on this architecture\n{stderr}");
        fs::remove_dir_all(&dir).unwrap();
        return;
    }
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("pal: every stage as expected"), "{stderr}");
    assert!(!dir.join("work/verify/pal").exists());

    let tool = format!("ffmpeg={}", perturbed.display());
    let output = linking_disc(&dir, &["--tool", &tool, "verify", "--standard", "pal"]);
    let stderr = text(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("stage `stills` differs: output_sha256"),
        "{stderr}"
    );
    assert_eq!(text(&output.stdout), "pal\tstills\n");
    // The differing build is kept for comparison.
    assert!(
        dir.join("work/verify/pal/out/linking-disc-myst-pal.iso")
            .is_file()
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unknown_input_cannot_be_verified() {
    let dir = work_dir("unknown");
    fs::write(dir.join("source/synthetic.iso"), b"not a known disc image").unwrap();
    let output = linking_disc(&dir, &["--allow-unknown-input", "verify"]);
    fs::remove_dir_all(&dir).unwrap();
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("cannot verify an unknown source image"),
        "{stderr}"
    );
}
