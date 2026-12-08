//! Selecting and copying out the files later stages need, from synthetic images.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use ld_source::{ARCHIVES, Error, SourceIso};
use ld_testkit::IsoBuilder;

fn open(iso: &IsoBuilder) -> SourceIso<Cursor<Vec<u8>>> {
    SourceIso::new(Cursor::new(iso.build())).expect("image opens")
}

fn sample() -> IsoBuilder {
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", b"mohawk myst".to_vec())
        .add_file("Help.dat", b"mohawk help".to_vec())
        .add_file("lang.dat", b"[Info]".to_vec())
        .add_file("Setup.exe", b"installer".to_vec())
        .add_file("msreg/MSREG32.DLL", b"dll".to_vec())
        .add_file("DIRECTX/movie.mov", b"not under QTW".to_vec())
        .add_file("QTW/Myst FlyBy.mov", b"flyby".to_vec())
        .add_file("QTW/MYST/LIBUP.MOV", b"libup".to_vec())
        .add_file("QTW/MYST/Icon", Vec::new())
        .add_file("QTW/MYST/notes.txt", b"text".to_vec());
    iso
}

#[test]
fn selection_is_the_archives_and_movies_in_lower_case() {
    let selection = open(&sample()).extraction().unwrap();
    let paths: Vec<_> = selection
        .files
        .iter()
        .map(|f| (f.source_path.as_str(), f.output_path.as_str(), f.size()))
        .collect();
    assert_eq!(
        paths,
        [
            ("Help.dat", "help.dat", 11),
            ("MYST.DAT", "myst.dat", 11),
            ("QTW/Myst FlyBy.mov", "qtw/myst flyby.mov", 5),
            ("QTW/MYST/LIBUP.MOV", "qtw/myst/libup.mov", 5),
        ]
    );
    let missing: Vec<_> = ARCHIVES
        .into_iter()
        .filter(|a| !["MYST.DAT", "Help.dat"].contains(a))
        .collect();
    assert_eq!(selection.missing_archives, missing);
}

#[test]
fn outputs_that_collide_in_lower_case_are_an_error() {
    let mut iso = IsoBuilder::new();
    iso.add_file("QTW/a.mov", b"1".to_vec())
        .add_file("QTW/A.MOV", b"2".to_vec());
    let err = open(&iso).extraction().unwrap_err();
    assert!(matches!(err, Error::Ambiguous { .. }), "{err}");
}

#[test]
fn extracted_files_have_their_contents() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("extract-contents");
    let _ = fs::remove_dir_all(&dir);
    let mut source = open(&sample());
    let selection = source.extraction().unwrap();
    source.extract_to(&selection.files, &dir).unwrap();
    assert_eq!(fs::read(dir.join("myst.dat")).unwrap(), b"mohawk myst");
    assert_eq!(fs::read(dir.join("help.dat")).unwrap(), b"mohawk help");
    assert_eq!(fs::read(dir.join("qtw/myst flyby.mov")).unwrap(), b"flyby");
    assert_eq!(fs::read(dir.join("qtw/myst/libup.mov")).unwrap(), b"libup");
    let top = sorted_names(&dir);
    assert_eq!(top, ["help.dat", "myst.dat", "qtw"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// Sorted names directly in `dir`.
fn sorted_names(dir: &std::path::Path) -> Vec<String> {
    #[allow(clippy::disallowed_methods, reason = "sorted straight away")]
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
