//! Looking up entries by path in synthetic images.

use std::io::Cursor;

use ld_source::{EntryKind, Error, SourceIso};
use ld_testkit::IsoBuilder;

fn open(iso: &IsoBuilder) -> SourceIso<Cursor<Vec<u8>>> {
    SourceIso::new(Cursor::new(iso.build())).expect("image opens")
}

fn sample() -> SourceIso<Cursor<Vec<u8>>> {
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", b"mohawk".to_vec())
        .add_file("QTW/Myst FlyBy.mov", b"movie".to_vec())
        .add_file("QTW/Icon", Vec::new())
        .add_dir("Empty Folder");
    open(&iso)
}

#[test]
fn lookup_ignores_case() {
    let source = sample();
    for path in [
        "QTW/Myst FlyBy.mov",
        "qtw/myst flyby.mov",
        "QTW/MYST FLYBY.MOV",
        "/Qtw/mYST fLYbY.MoV",
    ] {
        let entry = source.find(path).unwrap();
        assert_eq!(entry.path, "QTW/Myst FlyBy.mov", "{path}");
    }
    assert_eq!(source.find("myst.dat").unwrap().path, "MYST.DAT");
    assert_eq!(source.find_file("qtw/icon").unwrap().size(), 0);
}

#[test]
fn lookup_finds_directories() {
    let source = sample();
    let dir = source.find("empty folder/").unwrap();
    assert_eq!(
        (dir.path.as_str(), dir.kind),
        ("Empty Folder", EntryKind::Dir)
    );
    let err = source.find_file("qtw").unwrap_err();
    assert!(matches!(&err, Error::NotAFile(p) if p == "QTW"), "{err}");
}

#[test]
fn missing_entries_are_not_found() {
    let source = sample();
    for path in ["QTW/Missing.mov", "MYST.DAT/x", "", "QTW/Myst FlyBy.mov;1"] {
        let err = source.find(path).unwrap_err();
        assert!(matches!(err, Error::NotFound(_)), "{path}: {err}");
    }
}

#[test]
fn names_differing_only_in_case_are_ambiguous() {
    let mut iso = IsoBuilder::new();
    iso.add_file("Data/readme.txt", b"lower".to_vec())
        .add_file("Data/README.TXT", b"upper".to_vec())
        .add_file("data/other", b"other".to_vec());
    let source = open(&iso);

    for path in ["data/readme.txt", "Data/readme.txt", "DATA/README.TXT"] {
        let err = source.find(path).unwrap_err();
        let Error::Ambiguous { matches, .. } = &err else {
            panic!("{path}: expected an ambiguity error, got {err}");
        };
        assert_eq!(matches, &["Data/README.TXT", "Data/readme.txt"]);
    }
    // The directories themselves clash too, but their contents do not.
    assert!(matches!(source.find("DATA"), Err(Error::Ambiguous { .. })));
    assert_eq!(source.find("DATA/OTHER").unwrap().path, "data/other");
}
