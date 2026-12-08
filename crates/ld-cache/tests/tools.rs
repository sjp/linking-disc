//! External tools, checked with fake tool scripts.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use ld_cache::tools::{PINNED_TOOLS, Stream};
use ld_cache::{Cache, Error, ExternalTool, StageRun, ToolPin};

/// Held by every test that writes or runs a script. Writing an executable while another
/// thread forks can leave the file open in the child, and running it then fails with
/// "text file busy".
static SCRIPTS: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    SCRIPTS.lock().unwrap_or_else(|e| e.into_inner())
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ld-cache-tools-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes an executable shell script `dir/name` with the given body.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn pin(version: &str) -> ToolPin {
    ToolPin {
        name: "faketool".into(),
        package: "faketool".into(),
        package_version: "1.0-1".into(),
        version_stream: Stream::Stdout,
        version_args: vec!["-version".into()],
        version: version.into(),
    }
}

/// A fake tool that prints its version on stdout only when asked with `-version`.
const FAKE_TOOL: &str =
    r#"[ "$1" = -version ] && echo "faketool version 1.0" && echo "second line""#;

#[test]
fn matching_version_is_accepted() {
    let _lock = lock();
    let dir = temp_dir("match");
    let path = script(&dir, "faketool", FAKE_TOOL);
    let tool = ExternalTool::open(pin("faketool version 1.0"), &path)
        .unwrap()
        .check(false)
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(tool.matches());
    assert_eq!(tool.name(), "faketool");
    assert_eq!(tool.path(), path);
    assert_eq!(tool.version(), "faketool version 1.0");
}

#[test]
fn mismatched_version_is_an_error_unless_allowed() {
    let _lock = lock();
    let dir = temp_dir("mismatch");
    let path = script(&dir, "faketool", FAKE_TOOL);
    let tool = ExternalTool::open(pin("faketool version 2.0"), &path).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(!tool.matches());

    let allowed = tool.clone().check(true).unwrap();
    assert_eq!(allowed.version(), "faketool version 1.0");

    match tool.check(false) {
        Err(Error::ToolVersionMismatch {
            tool,
            expected,
            found,
            ..
        }) => {
            assert_eq!(tool, "faketool");
            assert_eq!(expected, "faketool version 2.0");
            assert_eq!(found, "faketool version 1.0");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn version_is_read_from_the_pinned_stream() {
    let _lock = lock();
    let dir = temp_dir("stream");
    let path = script(
        &dir,
        "faketool",
        "echo usage\necho 'faketool 3' >&2\nexit 1",
    );
    let mut stderr_pin = pin("faketool 3");
    stderr_pin.version_stream = Stream::Stderr;
    let on_stderr = ExternalTool::open(stderr_pin, &path).unwrap();
    let on_stdout = ExternalTool::open(pin("faketool 3"), &path).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(on_stderr.matches());
    assert_eq!(on_stdout.version(), "usage");
}

#[test]
fn missing_binary_is_an_error() {
    let _lock = lock();
    let dir = temp_dir("missing");
    let explicit = ExternalTool::open(pin("v"), dir.join("faketool"));
    let on_path = ExternalTool::find(pin("v"), dir.as_os_str());
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        matches!(explicit, Err(Error::ToolNotFound { ref tool, .. }) if tool == "faketool"),
        "{explicit:?}"
    );
    assert!(
        matches!(on_path, Err(Error::ToolNotFound { ref location, .. }) if location == "PATH"),
        "{on_path:?}"
    );
}

#[test]
fn silent_binary_is_an_error() {
    let _lock = lock();
    let dir = temp_dir("silent");
    let path = script(&dir, "faketool", "exit 0");
    let result = ExternalTool::open(pin("v"), &path);
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        matches!(result, Err(Error::ToolVersionQuery { .. })),
        "{result:?}"
    );
}

#[test]
fn path_lookup_takes_the_first_executable() {
    let _lock = lock();
    let dir = temp_dir("lookup");
    let (first, second, third) = (dir.join("a"), dir.join("b"), dir.join("c"));
    for d in [&first, &second, &third] {
        fs::create_dir(d).unwrap();
    }
    // Not executable, so skipped.
    fs::write(first.join("faketool"), "echo wrong").unwrap();
    script(&second, "faketool", FAKE_TOOL);
    script(&third, "faketool", "echo 'faketool version 9'");
    let search_path = std::env::join_paths([&first, &second, &third]).unwrap();
    let tool = ExternalTool::find(pin("faketool version 1.0"), &search_path).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(tool.path(), second.join("faketool"));
    assert!(tool.matches());
}

#[test]
fn tools_run_with_a_cleared_environment() {
    let _lock = lock();
    let dir = temp_dir("env");
    let path = script(
        &dir,
        "faketool",
        "[ \"$1\" = -version ] && echo v || env | sort",
    );
    let tool = ExternalTool::open(pin("v"), &path).unwrap();
    let plain = tool.command().output().unwrap();
    let with_epoch = tool
        .clone()
        .with_source_date_epoch(1_000_000_000)
        .command()
        .output()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    // The shell adds PWD (and may add SHLVL or `_`); nothing else may come through.
    let vars = |out: &[u8]| -> Vec<String> {
        String::from_utf8(out.to_vec())
            .unwrap()
            .lines()
            .filter(|line| !["PWD=", "SHLVL=", "_="].iter().any(|p| line.starts_with(p)))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(vars(&plain.stdout), ["LC_ALL=C.UTF-8", "TZ=UTC"]);
    assert_eq!(
        vars(&with_epoch.stdout),
        ["LC_ALL=C.UTF-8", "SOURCE_DATE_EPOCH=1000000000", "TZ=UTC"]
    );
}

#[test]
fn stage_runs_record_the_actual_version_and_any_mismatch() {
    let _lock = lock();
    let dir = temp_dir("stage-run");
    let path = script(&dir, "faketool", FAKE_TOOL);
    let matching = ExternalTool::open(pin("faketool version 1.0"), &path).unwrap();
    let mismatched = ExternalTool::open(pin("faketool version 2.0"), &path).unwrap();

    let good = StageRun::new("stage", 1).external_tool(&matching);
    let bad = StageRun::new("stage", 1).external_tool(&mismatched);
    assert_eq!(good.tools["faketool"], "faketool version 1.0");
    assert!(good.tool_mismatches.is_empty());
    assert_eq!(bad.tools, good.tools);
    assert_eq!(bad.tool_mismatches["faketool"], "faketool version 2.0");
    assert_ne!(bad.key(), good.key());

    let cache = Cache::new(dir.join("work"));
    let manifest =
        fs::read_to_string(cache.begin(&bad).unwrap().commit().unwrap().manifest_path()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        manifest.contains(
            "\"tool_mismatches\": {\n    \"faketool\": \"faketool version 2.0\"\n  },\n  \
             \"tools\": {\n    \"faketool\": \"faketool version 1.0\"\n  }"
        ),
        "{manifest}"
    );
}

/// Run inside the devcontainer, where the pinned tools are installed.
#[test]
#[ignore = "needs the pinned tools installed by the devcontainer"]
fn pinned_tools_validate() {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    for pin in ToolPin::parse_list(PINNED_TOOLS).unwrap() {
        let name = pin.name.clone();
        let tool = ExternalTool::find(pin, &search_path).unwrap_or_else(|e| panic!("{e}"));
        tool.check(false).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
