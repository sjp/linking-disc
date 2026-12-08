//! Indexing the variables of synthetic stacks.

use std::io::Cursor as Bytes;

use ld_mohawk::{Archive, Opcode};
use ld_myst::{Access, Place, ScriptPlace, Stack, Use, VariableIndex};
use ld_testkit::hotspot::script;
use ld_testkit::variables::{CARD, OTHER_CARD, variables_archive};
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

fn index(archive: Vec<u8>) -> VariableIndex {
    let mut archive = Archive::open(Bytes::new(archive)).unwrap();
    VariableIndex::build(&Stack::read("TEST", &mut archive).unwrap())
}

fn read(card: u16, place: Place, branches: usize) -> Use {
    Use {
        card,
        place,
        access: Access::Read { branches },
    }
}

fn entry(card: u16, script: ScriptPlace, entry: usize, code: u16, access: Access) -> Use {
    Use {
        card,
        place: Place::Script {
            script,
            entry,
            opcode: Opcode::from_code(code),
        },
        access,
    }
}

fn hotspot(hotspot: u16, branch: Option<usize>) -> ScriptPlace {
    ScriptPlace::Hotspot { hotspot, branch }
}

fn set(value: u16) -> Access {
    Access::Set { value: Some(value) }
}

#[test]
fn every_place_a_variable_appears_is_indexed() {
    let index = index(variables_archive());
    let uses = |v: u16| index.uses.get(&v).cloned().unwrap_or_default();
    let h0 = hotspot(0, None);

    assert_eq!(index.stack, "test");
    assert_eq!(
        uses(1),
        [
            read(CARD, Place::Image, 2),
            entry(OTHER_CARD, ScriptPlace::Init, 0, 1, set(1)),
        ]
    );
    assert_eq!(uses(2), [read(CARD, Place::Sound, 3)]);
    assert_eq!(uses(3), [read(CARD, Place::Resource { entry: 1 }, 2)]);
    assert_eq!(uses(4), [entry(CARD, h0, 0, 0, Access::Toggle)]);
    assert_eq!(uses(5), [entry(CARD, h0, 1, 1, set(7))]);
    let choose = Access::Read { branches: 2 };
    assert_eq!(
        uses(6),
        [
            entry(CARD, h0, 2, 2, choose),
            entry(CARD, h0, 3, 12, choose),
            entry(CARD, h0, 4, 13, choose),
        ]
    );
    assert_eq!(uses(7), [entry(CARD, h0, 5, 14, Access::Other)]);
    assert_eq!(uses(8), [entry(CARD, h0, 6, 15, Access::Other)]);
    assert_eq!(
        uses(9),
        [entry(CARD, h0, 7, 31, Access::Read { branches: 3 })]
    );
    assert_eq!(uses(10), [entry(CARD, h0, 8, 3, Access::Other)]);
    assert_eq!(uses(0), [entry(CARD, h0, 9, 1, set(3))]);
    assert_eq!(uses(11), [read(CARD, Place::Switch { hotspot: 1 }, 2)]);
    assert_eq!(
        uses(12),
        [
            entry(CARD, hotspot(1, Some(0)), 0, 1, set(1)),
            entry(CARD, hotspot(1, Some(1)), 0, 1, set(2)),
        ]
    );
    assert_eq!(
        uses(13),
        [read(CARD, Place::SwitchImages { hotspot: 2 }, 3)]
    );
    assert_eq!(
        uses(14),
        [entry(CARD, hotspot(3, Some(0)), 0, 0, Access::Toggle)]
    );
    assert_eq!(
        uses(15),
        [read(CARD, Place::SwitchImages { hotspot: 4 }, 2)]
    );
    assert_eq!(
        uses(16),
        [entry(CARD, hotspot(5, None), 0, 150, Access::Other)]
    );
    assert_eq!(uses(17), [read(CARD, Place::Cursor { hotspot: 1 }, 2)]);
    assert_eq!(uses(18), [entry(CARD, ScriptPlace::Init, 0, 1, set(1))]);
    assert_eq!(
        uses(19),
        [entry(CARD, ScriptPlace::Exit, 0, 0, Access::Toggle)]
    );
    assert_eq!(
        index.uses.len(),
        20,
        "no use of variable 0xFFFF or of word 0"
    );
}

#[test]
fn counts_and_lists_follow_the_accesses() {
    let index = index(variables_archive());
    assert_eq!(index.reads(), 11);
    assert_eq!(index.writes(), 9);
    assert_eq!(index.others(), 4);
    assert_eq!(index.read_only(), [2, 3, 6, 9, 11, 13, 15, 17]);
    assert_eq!(index.write_only(), [0, 4, 5, 12, 14, 18, 19]);
    assert_eq!(index.other_only(), [7, 8, 10, 16]);

    let one = index.summary(1);
    assert_eq!(
        (one.reads, one.writes, one.other, one.branches),
        (1, 1, 0, 2)
    );
    assert_eq!(one.values.into_iter().collect::<Vec<_>>(), [1]);
    assert_eq!(
        index.summary(12).values.into_iter().collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(
        index.summary(4).values.into_iter().collect::<Vec<_>>(),
        [0, 1]
    );
    assert_eq!(index.summary(999), Default::default());
}

#[test]
fn a_set_without_an_argument_has_no_value() {
    let archive = MohawkBuilder::new()
        .resource(
            *b"VIEW",
            1,
            None,
            &CardBuilder::new().references(1, 0, 0, 0).build(),
        )
        .resource(
            *b"RLST",
            1,
            None,
            &HotspotListBuilder::new()
                .hotspot(5, 2, [0, 0, 1, 1], 0, &script(&[(1, 4, &[])]))
                .build(),
        )
        .build();
    let index = index(archive);
    assert_eq!(index.uses[&4][0].access, Access::Set { value: None });
    assert!(index.summary(4).values.is_empty());
    assert_eq!(index.write_only(), [4]);
}

#[test]
fn a_stack_without_variables_has_an_empty_index() {
    let archive = MohawkBuilder::new()
        .resource(*b"VIEW", 1, None, &CardBuilder::new().image(5).build())
        .build();
    let index = index(archive);
    assert!(index.uses.is_empty());
    assert_eq!((index.reads(), index.writes(), index.others()), (0, 0, 0));
}

#[test]
fn json_has_counts_lists_and_uses() {
    let json = index(variables_archive()).to_json().to_pretty_string();
    assert!(json.ends_with("}\n"));
    for needle in [
        "\"stack\": \"test\"",
        "\"variables\": 20",
        "\"read_only\": 8",
        "\"place\": \"switch-images\"",
        "\"place\": \"hotspot-script\"",
        "\"place\": \"exit\"",
        "\"access\": \"toggle\"",
    ] {
        assert!(json.contains(needle), "{needle} missing from {json}");
    }
}
