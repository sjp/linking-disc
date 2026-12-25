use std::fs;
use std::path::Path;

use ld_cache::{Cache, Digest, Error, StageRun};
use ld_testkit::ScratchDir;

/// A fresh, empty cache root for one test, removed when the test passes.
fn temp_root(name: &str) -> ScratchDir {
    ScratchDir::new(&format!("ld-cache-store-{name}"))
}

fn run() -> StageRun {
    StageRun::new("extract", 1)
        .input("source", Digest::of_bytes(b"image"))
        .setting("video_standard", "ntsc")
}

/// Writes the same output files, in the order given.
fn write_outputs(dir: &Path, order: &[&str]) {
    fs::create_dir_all(dir.join("sub")).unwrap();
    for name in order {
        let contents = format!("contents of {name}\n");
        fs::write(dir.join(name), contents).unwrap();
    }
}

#[test]
fn committed_entry_is_a_hit() {
    let root = temp_root("hit");
    let cache = Cache::new(root.path());
    assert_eq!(cache.lookup(&run()).unwrap(), None);

    let pending = cache.begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt", "sub/b.bin"]);
    let entry = pending.commit().unwrap();

    assert_eq!(
        entry.dir(),
        root.join("extract").join(run().key().to_string())
    );
    assert_eq!(cache.lookup(&run()).unwrap(), Some(entry.clone()));
    assert_eq!(
        fs::read_to_string(entry.files_dir().join("sub/b.bin")).unwrap(),
        "contents of sub/b.bin\n"
    );
    // Only the entry is left in the stage directory.
    let names: Vec<_> = ld_cache::fs::sorted_dir_entries(&root.join("extract"))
        .unwrap()
        .iter()
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, [run().key().to_string()]);

    let other = run().setting("video_standard", "pal");
    assert_eq!(cache.lookup(&other).unwrap(), None);
}

#[test]
fn interrupted_write_is_not_a_hit() {
    let root = temp_root("interrupted");
    let cache = Cache::new(root.path());

    // The process dies while the stage is writing: the temporary directory is left
    // behind, but no entry exists.
    let pending = cache.begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt"]);
    std::mem::forget(pending);
    assert_eq!(cache.lookup(&run()).unwrap(), None);

    // A stage that gives up drops its pending entry, which cleans up after itself.
    let pending = cache.begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt"]);
    drop(pending);
    assert_eq!(cache.lookup(&run()).unwrap(), None);

    // A rerun succeeds.
    let pending = cache.begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt"]);
    let entry = pending.commit().unwrap();
    assert_eq!(cache.lookup(&run()).unwrap(), Some(entry));
}

#[test]
fn entry_without_marker_is_not_a_hit_and_is_replaced() {
    let root = temp_root("no-marker");
    let cache = Cache::new(root.path());
    let dest = root.join("extract").join(run().key().to_string());

    // An entry directory that was never completed, e.g. a partial copy.
    write_outputs(&dest.join("files"), &["stale.txt"]);
    fs::write(dest.join("manifest.json"), "{}\n").unwrap();
    assert_eq!(cache.lookup(&run()).unwrap(), None);

    // A marker for another key does not count either.
    fs::write(dest.join("complete"), "0000\n").unwrap();
    assert_eq!(cache.lookup(&run()).unwrap(), None);

    let pending = cache.begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt"]);
    let entry = pending.commit().unwrap();
    assert!(!entry.files_dir().join("stale.txt").exists());
    assert_eq!(cache.lookup(&run()).unwrap(), Some(entry));
}

#[test]
fn a_file_in_an_entrys_place_is_not_a_hit() {
    let root = temp_root("file-entry");
    let cache = Cache::new(root.path());
    let dest = root.join("extract").join(run().key().to_string());
    fs::create_dir(root.join("extract")).unwrap();
    fs::write(&dest, "not a directory").unwrap();
    assert_eq!(cache.lookup(&run()).unwrap(), None);
}

#[test]
fn concurrent_commits_of_one_key_all_succeed() {
    let root = temp_root("concurrent");
    let cache = Cache::new(root.path());
    let threads = 8;
    let barrier = std::sync::Barrier::new(threads);
    let entries: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let pending = cache.begin(&run()).unwrap();
                    write_outputs(&pending.files_dir(), &["a.txt", "sub/b.bin"]);
                    // Every thread commits at the same moment.
                    barrier.wait();
                    pending.commit().unwrap()
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });

    let entry = cache.lookup(&run()).unwrap().expect("a complete entry");
    assert!(entries.iter().all(|e| *e == entry));
    for name in ["a.txt", "sub/b.bin"] {
        assert_eq!(
            fs::read_to_string(entry.files_dir().join(name)).unwrap(),
            format!("contents of {name}\n")
        );
    }
    // Only the entry is left: every other thread's temporary directory is gone.
    let names: Vec<_> = ld_cache::fs::sorted_dir_entries(&root.join("extract"))
        .unwrap()
        .iter()
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, [run().key().to_string()]);
}

#[test]
fn manifest_is_byte_identical_across_runs() {
    let manifests: Vec<_> = [["a.txt", "sub/b.bin"], ["sub/b.bin", "a.txt"]]
        .iter()
        .enumerate()
        .map(|(i, order)| {
            let root = temp_root(&format!("manifest-{i}"));
            let pending = Cache::new(root.path()).begin(&run()).unwrap();
            write_outputs(&pending.files_dir(), order);
            let entry = pending.commit().unwrap();
            fs::read(entry.manifest_path()).unwrap()
        })
        .collect();
    assert_eq!(manifests[0], manifests[1]);

    let expected = format!(
        r#"{{
  "files": {{
    "a.txt": {{
      "sha256": "{a}",
      "size": 18
    }},
    "sub/b.bin": {{
      "sha256": "{b}",
      "size": 22
    }}
  }},
  "inputs": {{
    "source": "{source}"
  }},
  "key": "{key}",
  "settings": {{
    "video_standard": "ntsc"
  }},
  "stage": "extract",
  "stage_version": 1,
  "tool_mismatches": {{}},
  "tools": {{}}
}}
"#,
        a = Digest::of_bytes(b"contents of a.txt\n"),
        b = Digest::of_bytes(b"contents of sub/b.bin\n"),
        source = Digest::of_bytes(b"image"),
        key = run().key(),
    );
    assert_eq!(String::from_utf8(manifests[0].clone()).unwrap(), expected);
}

#[test]
fn stage_name_must_be_a_plain_directory_name() {
    let root = temp_root("stage-name");
    let cache = Cache::new(root.path());
    for stage in ["", "..", "a/b", "Extract", "x y"] {
        let run = StageRun::new(stage, 1);
        assert!(matches!(cache.lookup(&run), Err(Error::InvalidStage(_))));
        assert!(matches!(cache.begin(&run), Err(Error::InvalidStage(_))));
    }
}

#[cfg(unix)]
#[test]
fn symlinks_are_rejected() {
    let root = temp_root("symlink");
    let pending = Cache::new(root.path()).begin(&run()).unwrap();
    std::os::unix::fs::symlink("elsewhere", pending.files_dir().join("link")).unwrap();
    let err = pending.commit().unwrap_err();
    assert!(matches!(err, Error::UnsupportedOutput { .. }), "{err}");
    assert!(Cache::new(root.path()).lookup(&run()).unwrap().is_none());
}

#[test]
fn file_details_are_written_to_the_manifest() {
    let root = temp_root("details");
    let mut pending = Cache::new(root.path()).begin(&run()).unwrap();
    write_outputs(&pending.files_dir(), &["a.txt", "sub/b.bin"]);
    pending.describe_file("sub/b.bin", "original_path", "SUB/B.BIN");
    let entry = pending.commit().unwrap();
    let manifest = fs::read_to_string(entry.manifest_path()).unwrap();
    let expected = format!(
        r#"    "sub/b.bin": {{
      "original_path": "SUB/B.BIN",
      "sha256": "{b}",
      "size": 22
    }}"#,
        b = Digest::of_bytes(b"contents of sub/b.bin\n"),
    );
    assert!(manifest.contains(&expected), "{manifest}");
}

#[test]
fn details_of_missing_files_or_reserved_names_are_rejected() {
    for (path, name) in [
        ("missing.txt", "original_path"),
        ("a.txt", "sha256"),
        ("a.txt", "size"),
    ] {
        let root = temp_root("bad-details");
        let mut pending = Cache::new(root.path()).begin(&run()).unwrap();
        write_outputs(&pending.files_dir(), &["a.txt"]);
        pending.describe_file(path, name, "x");
        let err = pending.commit().unwrap_err();
        assert!(matches!(err, Error::InvalidFileDetail { .. }), "{err}");
        assert!(Cache::new(root.path()).lookup(&run()).unwrap().is_none());
    }
}
