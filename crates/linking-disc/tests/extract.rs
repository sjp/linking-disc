//! End-to-end checks of `linking-disc extract`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_cache::Digest;
use ld_source::ARCHIVES;
use ld_testkit::IsoBuilder;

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
        "linking-disc-extract-{name}-{}",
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

/// Every path under `dir`, `/`-separated and relative to it, sorted; directories end
/// with `/`.
fn tree(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        for entry in ld_cache::fs::sorted_dir_entries(dir).unwrap() {
            let name = format!("{prefix}{}", entry.file_name().to_str().unwrap());
            if entry.file_type().unwrap().is_dir() {
                out.push(format!("{name}/"));
                walk(&entry.path(), &format!("{name}/"), out);
            } else {
                out.push(name);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out
}

/// The single entry directory of the extract stage under `dir/work`.
fn entry_dir(dir: &Path) -> PathBuf {
    let stage = dir.join("work/extract");
    let entries = ld_cache::fs::sorted_dir_entries(&stage).unwrap();
    assert_eq!(entries.len(), 1, "{:?}", tree(&stage));
    entries[0].path()
}

#[test]
fn extracts_archives_and_movies_into_the_work_cache() {
    let dir = work_dir("synthetic");
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", b"fake mohawk".to_vec())
        .add_file("QTW/X/Y.MOV", b"fake movie".to_vec())
        .add_file("Setup.exe", b"installer".to_vec());
    fs::write(dir.join("disc.iso"), iso.build()).unwrap();
    let args = ["--source", "disc.iso", "--allow-unknown-input", "extract"];

    let output = linking_disc(&dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("CHANNEL.DAT"),
        "{}",
        stderr(&output)
    );

    let entry = entry_dir(&dir);
    let key = entry.file_name().unwrap().to_str().unwrap().to_owned();
    // Nothing is written outside work/, and the entry holds only the selected files.
    assert_eq!(
        tree(&dir),
        [
            "disc.iso".to_owned(),
            "work/".to_owned(),
            "work/extract/".to_owned(),
            format!("work/extract/{key}/"),
            format!("work/extract/{key}/complete"),
            format!("work/extract/{key}/files/"),
            format!("work/extract/{key}/files/myst.dat"),
            format!("work/extract/{key}/files/qtw/"),
            format!("work/extract/{key}/files/qtw/x/"),
            format!("work/extract/{key}/files/qtw/x/y.mov"),
            format!("work/extract/{key}/manifest.json"),
        ]
    );
    assert_eq!(
        fs::read(entry.join("files/qtw/x/y.mov")).unwrap(),
        b"fake movie"
    );

    let manifest = fs::read_to_string(entry.join("manifest.json")).unwrap();
    let files = format!(
        r#"  "files": {{
    "myst.dat": {{
      "original_path": "MYST.DAT",
      "sha256": "{myst}",
      "size": 11
    }},
    "qtw/x/y.mov": {{
      "original_path": "QTW/X/Y.MOV",
      "sha256": "{movie}",
      "size": 10
    }}
  }},
"#,
        myst = Digest::of_bytes(b"fake mohawk"),
        movie = Digest::of_bytes(b"fake movie"),
    );
    assert!(manifest.contains(&files), "{manifest}");
    let source = Digest::of_bytes(&fs::read(dir.join("disc.iso")).unwrap());
    assert!(
        manifest.contains(&format!("\"source\": \"{source}\"")),
        "{manifest}"
    );
    assert!(manifest.contains("\"stage\": \"extract\""), "{manifest}");

    // A second run is a cache hit and leaves the entry alone.
    let modified = fs::metadata(entry.join("files/myst.dat"))
        .unwrap()
        .modified()
        .unwrap();
    let before = tree(&dir);
    let output = linking_disc(&dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("up to date"),
        "{}",
        stdout(&output)
    );
    assert_eq!(tree(&dir), before);
    let modified_again = fs::metadata(entry.join("files/myst.dat"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, modified_again);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn extracts_the_real_disc() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../source/Myst Masterpiece Edition.iso");
    if !source.is_file() {
        eprintln!("skipped: {} not found", source.display());
        return;
    }
    let source = source.canonicalize().unwrap();
    let dir = work_dir("real");
    let args = ["--source", source.to_str().unwrap(), "extract"];

    let output = linking_disc(&dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(tree(&dir)[0], "work/");
    let entry = entry_dir(&dir);
    let files = entry.join("files");
    for archive in ARCHIVES {
        let path = files.join(archive.to_lowercase());
        assert!(path.is_file(), "{} missing", path.display());
    }
    let movies = tree(&files.join("qtw"))
        .iter()
        .filter(|p| p.ends_with(".mov"))
        .count();
    assert!((190..=220).contains(&movies), "{movies} movies");
    assert!(files.join("qtw/myst flyby.mov").is_file());
    let manifest = fs::read_to_string(entry.join("manifest.json")).unwrap();
    assert!(
        manifest.contains("\"original_path\": \"QTW/Myst FlyBy.mov\""),
        "{manifest}"
    );

    let output = linking_disc(&dir, &args);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("up to date"),
        "{}",
        stdout(&output)
    );
    fs::remove_dir_all(&dir).unwrap();
}
