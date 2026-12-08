//! Listing the tree of synthetic images.

use std::io::Cursor;

use ld_source::{BLOCK_SIZE, Entry, EntryKind, Error, NameSource, SourceIso};
use ld_testkit::{IsoBuilder, JolietLevel};

const LONG_NAME: &str = "A rather long file name, with spaces & Mixed Case (well past 8.3).mov";

fn sample() -> IsoBuilder {
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", b"mohawk".to_vec())
        .add_file("QTW/Myst FlyBy.mov", b"movie".to_vec())
        .add_file("QTW/Icon", Vec::new())
        .add_file("QTW/empty.txt", Vec::new())
        .add_file(&format!("QTW/{LONG_NAME}"), vec![7; 5000])
        .add_file("Data/Stacks/Deep/Deeper/file.bin", vec![1; BLOCK_SIZE + 1])
        .add_dir("Empty Folder")
        .add_file("Data-1/x", b"x".to_vec())
        .add_file("Data/z", b"z".to_vec());
    iso
}

fn open(iso: &IsoBuilder) -> SourceIso<Cursor<Vec<u8>>> {
    SourceIso::new(Cursor::new(iso.build())).expect("image opens")
}

fn paths(source: &SourceIso<Cursor<Vec<u8>>>) -> Vec<&str> {
    source.entries().iter().map(|e| e.path.as_str()).collect()
}

fn entry<'a>(source: &'a SourceIso<Cursor<Vec<u8>>>, path: &str) -> &'a Entry {
    source
        .entries()
        .iter()
        .find(|e| e.path == path)
        .unwrap_or_else(|| panic!("{path:?} not listed"))
}

/// The bytes of an entry's extent, read straight from the image.
fn extent_bytes<'a>(image: &'a [u8], entry: &Entry) -> &'a [u8] {
    let start = entry.extent.offset() as usize;
    &image[start..start + entry.size() as usize]
}

#[test]
fn lists_nested_tree_sorted_with_directories_before_contents() {
    let source = open(&sample());
    assert_eq!(source.name_source(), NameSource::Joliet);
    let long = format!("QTW/{LONG_NAME}");
    assert_eq!(
        paths(&source),
        [
            "Data",
            "Data/Stacks",
            "Data/Stacks/Deep",
            "Data/Stacks/Deep/Deeper",
            "Data/Stacks/Deep/Deeper/file.bin",
            "Data/z",
            "Data-1",
            "Data-1/x",
            "Empty Folder",
            "MYST.DAT",
            "QTW",
            &long,
            "QTW/Icon",
            "QTW/Myst FlyBy.mov",
            "QTW/empty.txt",
        ]
    );
    let dirs: Vec<_> = source
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::Dir)
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(
        dirs,
        [
            "Data",
            "Data/Stacks",
            "Data/Stacks/Deep",
            "Data/Stacks/Deep/Deeper",
            "Data-1",
            "Empty Folder",
            "QTW"
        ]
    );
    assert_eq!(source.files().count(), 8);
}

#[test]
fn file_extents_point_at_the_data() {
    let iso = sample();
    let image = iso.build();
    let source = SourceIso::new(Cursor::new(image.clone())).unwrap();
    let deep = entry(&source, "Data/Stacks/Deep/Deeper/file.bin");
    assert_eq!(deep.size(), BLOCK_SIZE as u64 + 1);
    assert_eq!(extent_bytes(&image, deep), vec![1; BLOCK_SIZE + 1]);
    let long = entry(&source, &format!("QTW/{LONG_NAME}"));
    assert_eq!(extent_bytes(&image, long), vec![7; 5000]);
    let movie = entry(&source, "QTW/Myst FlyBy.mov");
    assert_eq!(extent_bytes(&image, movie), b"movie");
}

#[test]
fn zero_length_files_are_listed_with_size_zero() {
    let source = open(&sample());
    for path in ["QTW/Icon", "QTW/empty.txt"] {
        let e = entry(&source, path);
        assert_eq!(e.kind, EntryKind::File);
        assert_eq!(e.size(), 0);
    }
}

#[test]
fn primary_names_are_kept_for_reference() {
    let iso = sample();
    let source = open(&iso);
    let expected = iso.primary_paths();
    assert_eq!(expected.len(), source.entries().len());
    for e in source.entries() {
        assert_eq!(
            e.primary_path.as_deref(),
            Some(expected[&e.path].as_str()),
            "{}",
            e.path
        );
    }
    assert_eq!(
        entry(&source, "QTW/Icon").primary_path.as_deref(),
        Some("QTW/ICON")
    );
}

#[test]
fn every_joliet_level_is_recognised() {
    for level in [
        JolietLevel::Level1,
        JolietLevel::Level2,
        JolietLevel::Level3,
    ] {
        let mut iso = sample();
        iso.joliet(Some(level));
        let source = open(&iso);
        assert_eq!(source.name_source(), NameSource::Joliet);
        assert_eq!(paths(&source), paths(&open(&sample())));
    }
}

#[test]
fn xa_fields_and_space_padded_escape_are_handled() {
    let mut iso = sample();
    iso.xa_system_use(true).pad_joliet_escape_with_spaces(true);
    let quirky = open(&iso);
    let plain = open(&sample());
    assert_eq!(quirky.name_source(), NameSource::Joliet);
    assert_eq!(paths(&quirky), paths(&plain));
    for (a, b) in quirky.entries().iter().zip(plain.entries()) {
        assert_eq!((a.kind, a.size()), (b.kind, b.size()), "{}", a.path);
        assert_eq!(a.primary_path, b.primary_path, "{}", a.path);
    }
}

#[test]
fn primary_tree_is_used_without_joliet() {
    let mut iso = sample();
    iso.joliet(None);
    let expected = iso.primary_paths();
    let source = open(&iso);
    assert_eq!(source.name_source(), NameSource::Primary);
    let mut listed: Vec<_> = paths(&source).into_iter().map(str::to_owned).collect();
    let mut want: Vec<_> = expected.into_values().collect();
    listed.sort();
    want.sort();
    assert_eq!(listed, want);
    for e in source.entries() {
        assert_eq!(e.primary_path.as_deref(), Some(e.path.as_str()));
    }
}

#[test]
fn empty_volume_lists_nothing() {
    let source = open(&IsoBuilder::new());
    assert!(source.entries().is_empty());
}

#[test]
fn not_an_iso_is_malformed() {
    let image = vec![0u8; 40 * BLOCK_SIZE];
    let err = SourceIso::new(Cursor::new(image)).err().unwrap();
    assert!(matches!(err, Error::Malformed { lba: 16, .. }), "{err}");
}

#[test]
fn truncated_image_is_an_error() {
    let image = sample().build();
    let source = SourceIso::new(Cursor::new(image.clone())).unwrap();
    let data_end = source
        .files()
        .map(|e| e.extent.offset() + e.size())
        .max()
        .unwrap() as usize;
    for len in [0, 17 * BLOCK_SIZE, 18 * BLOCK_SIZE, data_end - 1] {
        let err = SourceIso::new(Cursor::new(image[..len].to_vec())).err();
        assert!(
            matches!(err, Some(Error::Malformed { .. })),
            "length {len}: {err:?}"
        );
    }
}

#[test]
fn corrupted_metadata_never_panics() {
    let mut iso = sample();
    iso.xa_system_use(true);
    let mut image = iso.build();
    // Everything up to the first file's data: descriptors, path tables, directories.
    let source = SourceIso::new(Cursor::new(image.clone())).unwrap();
    let metadata_end = source
        .files()
        .map(|e| e.extent.offset() as usize)
        .min()
        .unwrap();
    for offset in 16 * BLOCK_SIZE..metadata_end {
        for value in [0x00, 0xff] {
            if image[offset] == value {
                continue;
            }
            let original = std::mem::replace(&mut image[offset], value);
            // Either outcome is fine; only a panic would fail the test.
            let _ = SourceIso::new(Cursor::new(image.as_slice()));
            image[offset] = original;
        }
    }
}
