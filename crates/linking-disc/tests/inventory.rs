//! End-to-end checks of `linking-disc inventory` on synthetic disc images, against
//! snapshots in `tests/snapshots/`. Values that depend on the image bytes (its SHA-256
//! and size, and the size of a movie made with ffmpeg) are written there as
//! `@NAME@` placeholders.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use ld_cache::{Digest, Error as CacheError, ExternalTool, ToolPin};
use ld_testkit::{IsoBuilder, MohawkBuilder};

fn linking_disc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

/// A fresh, empty working directory for one test.
fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "linking-disc-inventory-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// The single inventory file under `dir/work`.
fn inventory_file(dir: &Path) -> PathBuf {
    let stage = dir.join("work/inventory");
    let entries = ld_cache::fs::sorted_dir_entries(&stage).unwrap();
    assert_eq!(entries.len(), 1);
    entries[0].path().join("files/inventory.json")
}

/// The snapshot `name` with its placeholders filled in.
fn snapshot(name: &str, values: &[(&str, String)]) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    let mut text = fs::read_to_string(&path).unwrap();
    for (placeholder, value) in values {
        text = text.replace(&format!("@{placeholder}@"), value);
    }
    text
}

fn archive() -> Vec<u8> {
    MohawkBuilder::new()
        .resource(*b"VIEW", 4001, None, b"\x00\x00\x01\x00card one")
        .resource(*b"VIEW", 4002, None, b"\x00\x00\x02\x00card two")
        .resource(*b"PICT", 4001, None, &[0xAA; 1000])
        .resource(*b"MSND", 2, Some("wind"), b"RIFFwhoosh")
        .resource(*b"MSND", 1, Some("door"), b"RIFFcreak")
        .resource(*b"MSND", 3, None, b"")
        .build()
}

/// Writes `iso` to `dir/disc.iso` and returns the placeholder values of the image.
fn write_image(dir: &Path, iso: &IsoBuilder) -> Vec<(&'static str, String)> {
    let bytes = iso.build();
    fs::write(dir.join("disc.iso"), &bytes).unwrap();
    vec![
        ("SOURCE_SHA256", Digest::of_bytes(&bytes).to_string()),
        ("SOURCE_SIZE", bytes.len().to_string()),
    ]
}

/// Runs the inventory in `dir` with `extra` arguments, checks that it succeeded and
/// returns the JSON printed with `--json`.
fn inventory_json(dir: &Path, extra: &[&str]) -> String {
    let mut args = vec!["--source", "disc.iso", "--allow-unknown-input"];
    args.extend(extra);
    args.extend(["inventory", "--json"]);
    let output = linking_disc(dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output)
}

#[test]
fn inventories_files_and_archives() {
    let dir = work_dir("archives");
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", archive())
        .add_file("Setup.exe", b"installer".to_vec())
        .add_file("DATA/README.TXT", b"read me".to_vec());
    let values = write_image(&dir, &iso);

    let json = inventory_json(&dir, &[]);
    assert_eq!(json, snapshot("inventory-archives.json", &values));
    assert_eq!(fs::read_to_string(inventory_file(&dir)).unwrap(), json);

    // A second run is a cache hit with the same output.
    let output = linking_disc(
        &dir,
        &["--source", "disc.iso", "--allow-unknown-input", "inventory"],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("inventory: up to date"));
    let summary = stdout(&output);
    for expected in [
        "Input: unknown image",
        "Disc: 3 files",
        "myst.dat (myst, ",
        "Missing archives: CHANNEL.DAT,",
    ] {
        assert!(summary.contains(expected), "{expected:?} in\n{summary}");
    }
    let msnd = "MSND 3 2 19 0 10 5249464663726561 2";
    assert!(
        summary
            .lines()
            .any(|line| line.split_whitespace().collect::<Vec<_>>().join(" ") == msnd),
        "{msnd:?} in\n{summary}"
    );
    assert_eq!(inventory_json(&dir, &[]), json);

    // So does a run from scratch in another directory.
    let other = work_dir("archives-again");
    fs::copy(dir.join("disc.iso"), other.join("disc.iso")).unwrap();
    assert_eq!(inventory_json(&other, &[]), json);
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

/// The pinned tool `name`, or `None` (with a message) if it is not installed.
fn tool(name: &str) -> Option<ExternalTool> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    match ExternalTool::find(ToolPin::pinned(name).unwrap(), &search_path) {
        Ok(tool) => Some(tool),
        Err(CacheError::ToolNotFound { .. }) => {
            eprintln!("skipped: {name} is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

/// A QuickTime movie of five 64×48 `qtrle` frames at 10 fps with half a second of
/// mono 22.05 kHz PCM.
fn synthetic_movie(ffmpeg: &ExternalTool, dir: &Path) -> Vec<u8> {
    let path = dir.join("movie.mov");
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i", "testsrc=size=64x48:rate=10"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=22050"])
        .args(["-frames:v", "5", "-t", "0.5"])
        .args(["-c:v", "qtrle", "-c:a", "pcm_s16be"])
        .args([
            "-threads",
            "1",
            "-flags",
            "+bitexact",
            "-fflags",
            "+bitexact",
        ])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffmpeg: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    bytes
}

#[test]
fn inventories_movies_with_ffprobe() {
    let (Some(ffmpeg), Some(_)) = (tool("ffmpeg"), tool("ffprobe")) else {
        return;
    };
    let dir = work_dir("movies");
    let movie = synthetic_movie(&ffmpeg, &dir);
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", archive())
        .add_file("QTW/MYST/Gear.mov", movie.clone())
        .add_file("QTW/Myst FlyBy.mov", movie.clone());
    let mut values = write_image(&dir, &iso);
    let archive_size = archive().len();
    values.push(("MOVIE_SIZE", movie.len().to_string()));
    values.push(("MYST_BYTES", (archive_size + movie.len()).to_string()));
    values.push(("USED_BYTES", (archive_size + 2 * movie.len()).to_string()));

    // The movie does not depend on the exact tool versions.
    let json = inventory_json(&dir, &["--allow-tool-mismatch"]);
    assert_eq!(json, snapshot("inventory-movies.json", &values));
    assert_eq!(inventory_json(&dir, &["--allow-tool-mismatch"]), json);
    fs::remove_dir_all(&dir).unwrap();
}
