//! Per-type statistics of an archive written by `MohawkBuilder`.

use std::io::Cursor;

use ld_mohawk::{Archive, MAX_PREFIXES, PrefixCount, Tag, TypeSummary};
use ld_testkit::MohawkBuilder;

fn summarize(builder: MohawkBuilder) -> Vec<TypeSummary> {
    Archive::open(Cursor::new(builder.build()))
        .unwrap()
        .summarize()
        .unwrap()
}

fn prefix(bytes: &[u8], count: usize) -> PrefixCount {
    PrefixCount {
        bytes: bytes.to_vec(),
        count,
    }
}

#[test]
fn counts_sizes_names_and_prefixes_per_type() {
    let summaries = summarize(
        MohawkBuilder::new()
            .resource(
                *b"PICT",
                7,
                None,
                b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09",
            )
            .resource(*b"PICT", 3, None, b"BMPdata!!")
            .resource(*b"PICT", 5, None, b"BMPxyz")
            .resource(*b"MSND", 1, Some("door"), b"ab")
            .resource(*b"MSND", 2, None, b""),
    );
    assert_eq!(
        summaries,
        [
            TypeSummary {
                tag: Tag(*b"MSND"),
                count: 2,
                named: 1,
                total_size: 2,
                min_size: Some(0),
                max_size: Some(2),
                sample: b"ab".to_vec(),
                prefixes: vec![prefix(b"", 1), prefix(b"ab", 1)],
                distinct_prefixes: 2,
            },
            TypeSummary {
                tag: Tag(*b"PICT"),
                count: 3,
                named: 0,
                total_size: 25,
                min_size: Some(6),
                max_size: Some(10),
                sample: b"BMPdata!".to_vec(),
                prefixes: vec![
                    prefix(&[0, 1, 2, 3], 1),
                    prefix(b"BMPd", 1),
                    prefix(b"BMPx", 1)
                ],
                distinct_prefixes: 3,
            },
        ]
    );
}

#[test]
fn lists_the_most_common_prefixes_first_and_caps_them() {
    let mut builder = MohawkBuilder::new();
    for id in 0..20u16 {
        let data = if id < 5 {
            b"same".to_vec()
        } else {
            id.to_be_bytes().repeat(2)
        };
        builder = builder.resource(*b"tBMP", id, None, &data);
    }
    let summary = &summarize(builder)[0];
    assert_eq!(summary.distinct_prefixes, 16);
    assert_eq!(summary.prefixes.len(), MAX_PREFIXES);
    assert_eq!(summary.prefixes[0], prefix(b"same", 5));
    assert_eq!(summary.prefixes[1], prefix(&[0, 5, 0, 5], 1));
    assert_eq!(summary.sample, b"same");
}
