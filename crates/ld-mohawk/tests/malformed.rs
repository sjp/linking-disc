//! Each kind of malformed archive is rejected with its own error.

use std::io::Cursor;

use ld_mohawk::{Archive, Error, Tag};
use ld_testkit::MohawkBuilder;

/// Two types: `AAAA` 1 named "x" (4 bytes) and `BBBB` 2 (3 bytes).
fn valid() -> Vec<u8> {
    MohawkBuilder::new()
        .resource(*b"AAAA", 1, Some("x"), b"abcd")
        .resource(*b"BBBB", 2, None, b"efg")
        .build()
}

fn open(bytes: Vec<u8>) -> Result<Archive<Cursor<Vec<u8>>>, Error> {
    Archive::open(Cursor::new(bytes))
}

fn be16(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn dir(bytes: &[u8]) -> usize {
    u32::from_be_bytes(bytes[20..24].try_into().unwrap()) as usize
}

/// Absolute offset of file table entry `index` (1-based).
fn file_entry(bytes: &[u8], index: usize) -> usize {
    dir(bytes) + be16(bytes, 24) + 4 + 10 * (index - 1)
}

/// Absolute offset of the type table entry for type `n` (0-based, tag order).
fn type_entry(bytes: &[u8], n: usize) -> usize {
    dir(bytes) + 4 + 8 * n
}

/// Absolute offset of the resource table of type `n`.
fn resource_table(bytes: &[u8], n: usize) -> usize {
    dir(bytes) + be16(bytes, type_entry(bytes, n) + 4)
}

/// Absolute offset of the name table of type `n`.
fn name_table(bytes: &[u8], n: usize) -> usize {
    dir(bytes) + be16(bytes, type_entry(bytes, n) + 6)
}

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn the_unmodified_fixture_opens() {
    open(valid()).unwrap();
}

#[test]
fn bad_mhwk_magic() {
    let mut bytes = valid();
    bytes[0..4].copy_from_slice(b"MHWX");
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::BadMagic { offset: 0, found, .. } if found == Tag(*b"MHWX")),
        "{err}"
    );
}

#[test]
fn bad_rsrc_magic() {
    let mut bytes = valid();
    bytes[8..12].copy_from_slice(b"RIFF");
    let err = open(bytes).unwrap_err();
    assert!(matches!(err, Error::BadMagic { offset: 8, .. }), "{err}");
}

#[test]
fn unsupported_version() {
    let mut bytes = valid();
    put16(&mut bytes, 12, 0x0200);
    let err = open(bytes).unwrap_err();
    assert!(matches!(err, Error::UnsupportedVersion(0x0200)), "{err}");
}

#[test]
fn truncated_header() {
    let err = open(b"MHWK\0\0\0\x10RSRC".to_vec()).unwrap_err();
    assert!(
        matches!(err, Error::Truncated { what: "header", .. }),
        "{err}"
    );
}

#[test]
fn truncated_archive() {
    let mut bytes = valid();
    bytes.pop();
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "archive",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn mhwk_length_disagrees_with_total_size() {
    let mut bytes = valid();
    let len = bytes.len() as u32;
    put32(&mut bytes, 4, len - 9);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "MHWK length"),
        "{err}"
    );
}

#[test]
fn directory_offset_inside_the_header() {
    let mut bytes = valid();
    put32(&mut bytes, 20, 10);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "resource directory offset"),
        "{err}"
    );
}

#[test]
fn directory_offset_past_the_end() {
    let mut bytes = valid();
    let len = bytes.len() as u32;
    put32(&mut bytes, 20, len + 1);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "resource directory offset"),
        "{err}"
    );
}

#[test]
fn file_table_size_disagrees_with_its_count() {
    let mut bytes = valid();
    let size = be16(&bytes, 26) as u16;
    put16(&mut bytes, 26, size + 10);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "file table size"),
        "{err}"
    );
}

#[test]
fn file_table_runs_past_the_end() {
    let mut bytes = valid();
    let at = dir(&bytes) + be16(&bytes, 24);
    put32(&mut bytes, at, 3);
    put16(&mut bytes, 26, 4 + 30);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "file table",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn resource_data_runs_into_the_directory() {
    let mut bytes = valid();
    let at = file_entry(&bytes, 2);
    put16(&mut bytes, at + 4, 4);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "file table entry 2"),
        "{err}"
    );
}

#[test]
fn resource_data_starts_inside_the_header() {
    let mut bytes = valid();
    let at = file_entry(&bytes, 1);
    put32(&mut bytes, at, 20);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "file table entry 1"),
        "{err}"
    );
}

#[test]
fn overlapping_entries() {
    let mut bytes = valid();
    let first = u32::from_be_bytes(bytes[file_entry(&bytes, 1)..][..4].try_into().unwrap());
    let at = file_entry(&bytes, 2);
    put32(&mut bytes, at, first + 2);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Overlap {
                first: 1,
                second: 2
            }
        ),
        "{err}"
    );
}

#[test]
fn resource_points_at_file_index_zero() {
    let mut bytes = valid();
    let at = resource_table(&bytes, 1);
    put16(&mut bytes, at + 4, 0);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "resource BBBB 2"),
        "{err}"
    );
}

#[test]
fn resource_points_past_the_file_table() {
    let mut bytes = valid();
    let at = resource_table(&bytes, 0);
    put16(&mut bytes, at + 4, 3);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "resource AAAA 1"),
        "{err}"
    );
}

#[test]
fn type_table_runs_past_the_end() {
    let mut bytes = valid();
    let at = dir(&bytes) + 2;
    put16(&mut bytes, at, 5000);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "type table",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn resource_table_runs_past_the_end() {
    let mut bytes = valid();
    let at = resource_table(&bytes, 1);
    put16(&mut bytes, at, 5000);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "resource table",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn name_table_runs_past_the_end() {
    let mut bytes = valid();
    let at = name_table(&bytes, 0);
    put16(&mut bytes, at, 5000);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "name table",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn name_without_terminator() {
    let mut bytes = valid();
    let at = name_table(&bytes, 0);
    put16(&mut bytes, at + 2, 0xF000);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Truncated {
                what: "resource name",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn name_for_a_resource_of_another_type() {
    let mut bytes = valid();
    let at = name_table(&bytes, 0);
    put16(&mut bytes, at + 4, 2);
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::OutOfRange { ref what, .. } if what == "name \"x\" of type AAAA"),
        "{err}"
    );
}

#[test]
fn name_that_is_not_ascii() {
    let mut bytes = valid();
    let list = dir(&bytes) + be16(&bytes, dir(&bytes));
    bytes[list] = 0xE9;
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::BadName { tag, offset: 0 } if tag == Tag(*b"AAAA")),
        "{err}"
    );
}

#[test]
fn duplicate_type() {
    let mut bytes = valid();
    let at = type_entry(&bytes, 1);
    bytes[at..at + 4].copy_from_slice(b"AAAA");
    let err = open(bytes).unwrap_err();
    assert!(
        matches!(err, Error::DuplicateType(tag) if tag == Tag(*b"AAAA")),
        "{err}"
    );
}

#[test]
fn duplicate_id() {
    let mut bytes = MohawkBuilder::new()
        .resource(*b"AAAA", 1, None, b"a")
        .resource(*b"AAAA", 2, None, b"b")
        .build();
    let at = resource_table(&bytes, 0);
    put16(&mut bytes, at + 6, 1);
    let err = open(bytes).unwrap_err();
    assert!(matches!(err, Error::DuplicateId { id: 1, .. }), "{err}");
}
