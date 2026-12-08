//! Reading a synthetic archive into a stack.

use std::io::Cursor as Bytes;

use ld_mohawk::{Action, Archive, Cursor, CursorChoice, Opcode};
use ld_myst::{Error, Stack};
use ld_testkit::hotspot::script;
use ld_testkit::{
    CardBuilder, CardScriptBuilder, CursorListBuilder, HotspotListBuilder, MohawkBuilder,
};

const RECT: [i16; 4] = [0, 0, 100, 100];

fn read(archive: Vec<u8>) -> Result<Stack, Error> {
    let mut archive = Archive::open(Bytes::new(archive)).unwrap();
    Stack::read("MYST", &mut archive)
}

#[test]
fn reads_cards_with_their_hotspots_cursors_and_scripts() {
    let archive = MohawkBuilder::new()
        .resource(
            *b"VIEW",
            10,
            None,
            &CardBuilder::new()
                .conditional_image(3, &[110, 111])
                .resource(1, 112)
                .conditional_resource(4, 1, &[113, 0xFFFF])
                .resource(2, 5)
                .references(10, 10, 10, 0)
                .build(),
        )
        .resource(*b"VIEW", 20, None, &CardBuilder::new().image(120).build())
        .resource(
            *b"RLST",
            10,
            None,
            &HotspotListBuilder::new()
                .go_to(1, RECT, 20)
                .hotspot(5, 2, RECT, 0, &script(&[(34, 0, &[20, 4])]))
                .hotspot(6, 2, RECT, 0, &[0, 0x00FF, 0, 0, 0, 0, 0, 0, 0])
                .build(),
        )
        .resource(
            *b"HINT",
            10,
            None,
            &CursorListBuilder::new()
                .cursor(0, 400)
                .conditional(1, 7, &[0, 999])
                .build(),
        )
        .resource(
            *b"INIT",
            10,
            None,
            &CardScriptBuilder::new().entry(0, 24, 0, &[9], None).build(),
        )
        .build();
    let stack = read(archive).unwrap();

    assert_eq!(stack.name, "myst");
    assert_eq!(stack.cards.keys().copied().collect::<Vec<_>>(), [10, 20]);
    let card = &stack.cards[&10];
    assert_eq!(card.default_image(), Some(110));
    assert_eq!(
        card.images().into_iter().collect::<Vec<_>>(),
        [110, 111, 112, 113]
    );
    assert_eq!(card.hotspots.len(), 3);
    assert_eq!(
        card.hotspots[0].cursor,
        Some(CursorChoice::Fixed(Cursor::TurnLeft))
    );
    assert_eq!(card.hotspots[0].action, Ok(Action::None));
    assert!(matches!(
        card.hotspots[1].cursor,
        Some(CursorChoice::Conditional { variable: 7, .. })
    ));
    assert!(
        matches!(&card.hotspots[1].action, Ok(Action::Script(s)) if s.entries[0].opcode == Opcode::ChangeCard)
    );
    assert_eq!(card.hotspots[2].cursor, None);
    assert!(
        card.hotspots[2].action.is_err(),
        "a payload that does not decode is kept as an error"
    );
    assert_eq!(
        card.init.as_ref().unwrap().entries[0].opcode,
        Opcode::PlaySound
    );
    assert!(card.exit.is_none());

    let empty = &stack.cards[&20];
    assert_eq!(empty.default_image(), Some(120));
    assert!(empty.hotspots.is_empty());
}

#[test]
fn a_missing_hotspot_list_is_an_error() {
    let archive = MohawkBuilder::new()
        .resource(
            *b"VIEW",
            10,
            None,
            &CardBuilder::new().references(11, 0, 0, 0).build(),
        )
        .build();
    let err = read(archive).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Missing {
                card: 10,
                id: 11,
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn a_card_that_does_not_parse_is_an_error() {
    let archive = MohawkBuilder::new()
        .resource(*b"VIEW", 10, None, &[0, 0, 0])
        .build();
    assert!(matches!(
        read(archive).unwrap_err(),
        Error::Card { id: 10, .. }
    ));
}
