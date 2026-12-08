//! Archives written by `MohawkBuilder` read back with the same entries and bytes.

use std::io::{Cursor, Read};

use ld_mohawk::{Archive, Error, Tag};
use ld_testkit::MohawkBuilder;

const PICT: Tag = Tag(*b"PICT");
const MSND: Tag = Tag(*b"MSND");
const VIEW: Tag = Tag(*b"VIEW");

fn sample() -> MohawkBuilder {
    MohawkBuilder::new()
        .resource(*b"VIEW", 4001, None, b"card one")
        .resource(*b"VIEW", 4002, None, b"card two")
        .resource(*b"PICT", 4001, None, &[0xAA; 1000])
        .resource(*b"MSND", 2, Some("wind"), b"whoosh")
        .resource(*b"MSND", 1, Some("door"), b"creak")
        .resource(*b"MSND", 3, None, b"")
        .resource_with_flags(*b"PICT", 9000, None, &[1, 2, 3], 0x80)
}

fn open(bytes: Vec<u8>) -> Archive<Cursor<Vec<u8>>> {
    Archive::open(Cursor::new(bytes)).unwrap()
}

#[test]
fn lists_types_in_tag_order() {
    let archive = open(sample().build());
    assert_eq!(archive.types().collect::<Vec<_>>(), [MSND, PICT, VIEW]);
}

#[test]
fn lists_resources_with_ids_names_and_sizes() {
    let archive = open(sample().build());
    let listed: Vec<_> = archive
        .resources(MSND)
        .iter()
        .map(|r| (r.id(), r.name(), r.size()))
        .collect();
    assert_eq!(
        listed,
        [(1, Some("door"), 5), (2, Some("wind"), 6), (3, None, 0)]
    );
    let pict: Vec<_> = archive
        .resources(PICT)
        .iter()
        .map(|r| (r.id(), r.size(), r.flags()))
        .collect();
    assert_eq!(pict, [(4001, 1000, 0), (9000, 3, 0x80)]);
    assert!(archive.resources(Tag(*b"NONE")).is_empty());
}

#[test]
fn reads_bytes_by_id_and_by_name() {
    let mut archive = open(sample().build());
    assert_eq!(archive.read(VIEW, 4002).unwrap(), b"card two");
    assert_eq!(archive.read(PICT, 4001).unwrap(), vec![0xAA; 1000]);
    assert_eq!(archive.read(MSND, 3).unwrap(), b"");
    assert_eq!(archive.read_by_name(MSND, "wind").unwrap(), b"whoosh");

    let mut streamed = Vec::new();
    archive
        .open_resource_by_name(MSND, "door")
        .unwrap()
        .read_to_end(&mut streamed)
        .unwrap();
    assert_eq!(streamed, b"creak");
}

#[test]
fn every_entry_round_trips() {
    let mut entries = Vec::new();
    let mut builder = MohawkBuilder::new();
    for t in 0..5u8 {
        let tag = [b'T', b'Y', b'P', b'A' + t];
        for id in 0..40u16 {
            let data: Vec<u8> = (0..(id * 7 + u16::from(t))).map(|i| i as u8 ^ t).collect();
            let name = (id % 3 == 0).then(|| format!("n{t}_{id}"));
            builder = builder.resource(tag, id * 10 + 1, name.as_deref(), &data);
            entries.push((Tag(tag), id * 10 + 1, name, data));
        }
    }
    let mut archive = open(builder.build());
    for (tag, id, name, data) in entries {
        let resource = archive.resource(tag, id).unwrap();
        assert_eq!(resource.name(), name.as_deref());
        assert_eq!(resource.size() as usize, data.len());
        assert_eq!(archive.read(tag, id).unwrap(), data);
        if let Some(name) = name {
            assert_eq!(archive.resource_by_name(tag, &name).unwrap().id(), id);
            assert_eq!(archive.read_by_name(tag, &name).unwrap(), data);
        }
    }
}

#[test]
fn empty_archive_has_no_types() {
    let archive = open(MohawkBuilder::new().build());
    assert_eq!(archive.types().count(), 0);
}

#[test]
fn missing_resources_are_errors() {
    let mut archive = open(sample().build());
    assert!(matches!(
        archive.read(VIEW, 1),
        Err(Error::NoSuchId { tag: VIEW, id: 1 })
    ));
    assert!(matches!(
        archive.read_by_name(MSND, "Door"),
        Err(Error::NoSuchName { tag: MSND, .. })
    ));
    assert!(matches!(
        archive.read(Tag(*b"NONE"), 1),
        Err(Error::NoSuchId { .. })
    ));
}
