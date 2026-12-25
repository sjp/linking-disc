//! External tools, checked with fake tool scripts: shell scripts, or batch files on
//! Windows.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use ld_cache::tools::{PINNED_TOOLS, Stream, find_in_path};
use ld_cache::{Cache, Error, ExternalTool, StageRun, ToolPin};
use ld_testkit::ScratchDir;

/// Held by every test that writes or runs a script. Writing an executable while another
/// thread forks can leave the file open in the child, and running it then fails with
/// "text file busy".
static SCRIPTS: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    SCRIPTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A fresh, empty directory for one test, removed when the test passes.
fn temp_dir(name: &str) -> ScratchDir {
    ScratchDir::new(&format!("ld-cache-tools-{name}"))
}

/// Writes a fake tool `dir/name` that runs the shell commands `sh`, or on Windows the
/// batch commands `batch`, and returns its path (on Windows, `dir/name.bat`).
fn fake_tool(dir: &Path, name: &str, sh: &str, batch: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let _ = sh;
        let path = dir.join(format!("{name}.bat"));
        let lines = batch.replace('\n', "\r\n");
        fs::write(&path, format!("@echo off\r\n{lines}\r\n")).unwrap();
        path
    }
    #[cfg(not(windows))]
    {
        let _ = batch;
        script(dir, name, sh)
    }
}

/// Writes an executable shell script `dir/name` with the given body.
#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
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
/// The same as a batch file.
const FAKE_TOOL_BATCH: &str = r#"if not "%~1"=="-version" exit /b 1
echo faketool version 1.0
echo second line"#;

#[test]
fn matching_version_is_accepted() {
    let _lock = lock();
    let dir = temp_dir("match");
    let path = fake_tool(&dir, "faketool", FAKE_TOOL, FAKE_TOOL_BATCH);
    let tool = ExternalTool::open(pin("faketool version 1.0"), &path)
        .unwrap()
        .check(false)
        .unwrap();
    assert!(tool.matches());
    assert_eq!(tool.name(), "faketool");
    assert_eq!(tool.path(), path);
    assert_eq!(tool.version(), "faketool version 1.0");
}

#[test]
fn mismatched_version_is_an_error_unless_allowed() {
    let _lock = lock();
    let dir = temp_dir("mismatch");
    let path = fake_tool(&dir, "faketool", FAKE_TOOL, FAKE_TOOL_BATCH);
    let tool = ExternalTool::open(pin("faketool version 2.0"), &path).unwrap();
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
    let path = fake_tool(
        &dir,
        "faketool",
        "echo usage\necho 'faketool 3' >&2\nexit 1",
        "echo usage\n>&2 echo faketool 3\nexit /b 1",
    );
    let mut stderr_pin = pin("faketool 3");
    stderr_pin.version_stream = Stream::Stderr;
    let on_stderr = ExternalTool::open(stderr_pin, &path).unwrap();
    let on_stdout = ExternalTool::open(pin("faketool 3"), &path).unwrap();
    assert!(on_stderr.matches());
    assert_eq!(on_stdout.version(), "usage");
}

#[test]
fn missing_binary_is_an_error() {
    let _lock = lock();
    let dir = temp_dir("missing");
    let explicit = ExternalTool::open(pin("v"), dir.join("faketool"));
    let on_path = ExternalTool::find(pin("v"), dir.as_os_str());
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
    let path = fake_tool(&dir, "faketool", "exit 0", "exit /b 0");
    let result = ExternalTool::open(pin("v"), &path);
    assert!(
        matches!(result, Err(Error::ToolVersionQuery { .. })),
        "{result:?}"
    );
}

#[test]
fn path_lookup_takes_the_first_file_with_the_platforms_name() {
    let dir = temp_dir("lookup-file");
    let (first, second, third) = (dir.join("a"), dir.join("b c"), dir.join("d"));
    let file_name = format!("faketool{}", std::env::consts::EXE_SUFFIX);
    // A directory of that name is not the tool.
    fs::create_dir_all(first.join(&file_name)).unwrap();
    for d in [&second, &third] {
        fs::create_dir(d).unwrap();
        fs::write(d.join(&file_name), "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(d.join(&file_name), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let search_path = std::env::join_paths([&first, &second, &third]).unwrap();
    assert_eq!(
        find_in_path("faketool", &search_path),
        Some(second.join(&file_name))
    );
    assert_eq!(find_in_path("othertool", &search_path), None);
}

#[cfg(unix)]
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
    assert_eq!(tool.path(), second.join("faketool"));
    assert!(tool.matches());
}

/// The command interpreter that runs the batch file sets a few variables of its own, so
/// this looks for the ones that must be there, and for some of the caller's that must not.
#[cfg(windows)]
#[test]
fn tools_run_with_a_cleared_environment_but_for_system_root() {
    let _lock = lock();
    let dir = temp_dir("env");
    let path = fake_tool(
        &dir,
        "faketool",
        "",
        "if \"%~1\"==\"-version\" (echo v) else (set)",
    );
    let tool = ExternalTool::open(pin("v"), &path)
        .unwrap()
        .with_source_date_epoch(1_000_000_000);
    let output = tool.command().output().unwrap();
    let vars = String::from_utf8_lossy(&output.stdout).to_ascii_uppercase();
    for var in [
        "LC_ALL=C.UTF-8",
        "TZ=UTC",
        "SOURCE_DATE_EPOCH=1000000000",
        "SYSTEMROOT=",
    ] {
        assert!(vars.lines().any(|line| line.starts_with(var)), "{vars}");
    }
    for var in ["USERPROFILE=", "TEMP=", "CARGO_MANIFEST_DIR="] {
        assert!(!vars.lines().any(|line| line.starts_with(var)), "{vars}");
    }
}

#[cfg(unix)]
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
    let path = fake_tool(&dir, "faketool", FAKE_TOOL, FAKE_TOOL_BATCH);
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
