//! Counting the stills and menus of synthetic cards, read as Myst Island so that the
//! catalogue gives their variables' ranges.

use std::io::Cursor as Bytes;

use ld_mohawk::Archive;
use ld_myst::{CardVariants, Checkpoints, Stack, Variants};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::{CardBuilder, CardScriptBuilder, HotspotListBuilder, MohawkBuilder};

const RECT: [i16; 4] = [0, 0, 100, 100];

/// Clock tower time (computed from the hour and minute, 144 values).
const CLOCK_TIME: u16 = 43;
/// Clock wheels picture (computed from the same hour and minute, 9 values).
const CLOCK_WHEELS: u16 = 37;
/// Clock tower bridge raised (stored, 2 values).
const BRIDGE: u16 = 12;
/// Ship afloat (stored, 2 values).
const SHIP: u16 = 10;
/// The observatory's date and time digits, all computed from one setting that the
/// redesign gives 16 values.
const OBSERVATORY_DIGITS: [u16; 11] = [73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83];

/// An image switch (kind 8) with no branch and an image list on the variable, whose
/// entries draw `parts` different parts of image 500.
fn image_switch(variable: u16, parts: i16) -> Vec<u16> {
    (0..parts)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, i| {
            p.image(500, Some([i, 0, i + 1, 1]))
        })
        .words()
}

/// A card: its ID, `VIEW`, `RLST` and, if it has one, `INIT`.
type TestCard = (u16, Vec<u8>, Vec<u8>, Option<Vec<u8>>);

fn count(cards: &[TestCard]) -> Vec<CardVariants> {
    let mut builder = MohawkBuilder::new();
    for (id, view, hotspots, init) in cards {
        builder = builder
            .resource(*b"VIEW", *id, None, view)
            .resource(*b"RLST", *id, None, hotspots);
        if let Some(init) = init {
            builder = builder.resource(*b"INIT", *id, None, init);
        }
    }
    let mut archive = Archive::open(Bytes::new(builder.build())).unwrap();
    Variants::count(&Stack::read("myst", &mut archive).unwrap()).cards
}

fn view(id: u16, init: bool) -> Vec<u8> {
    CardBuilder::new()
        .image(id)
        .references(id, 0, if init { id } else { 0 }, 0)
        .build()
}

#[test]
fn variables_computed_from_the_same_state_are_counted_together() {
    // Time: 3 parts and "none"; wheels: 2 parts and "none". Together 12 looks, within
    // the 144 values of the hour and minute; the bridge doubles them.
    let hotspots = HotspotListBuilder::new()
        .hotspot(8, 1, RECT, 0, &image_switch(CLOCK_TIME, 3))
        .hotspot(8, 1, RECT, 0, &image_switch(CLOCK_WHEELS, 2))
        .hotspot(8, 1, RECT, 0, &image_switch(BRIDGE, 2))
        .build();
    let cards = count(&[(1, view(1, false), hotspots, None)]);
    assert_eq!(cards[0].stills, 24);
    assert_eq!(cards[0].menus, 24);
    assert_eq!(
        cards[0].depends_on.iter().copied().collect::<Vec<_>>(),
        [BRIDGE, CLOCK_WHEELS, CLOCK_TIME]
    );
}

#[test]
fn looks_are_never_more_than_the_state_behind_them() {
    // Eleven digits of ten parts each, but one setting of 16 values behind them all.
    let hotspots = OBSERVATORY_DIGITS
        .iter()
        .fold(HotspotListBuilder::new(), |h, &v| {
            h.hotspot(8, 1, RECT, 0, &image_switch(v, 10))
        })
        .build();
    let cards = count(&[(1, view(1, false), hotspots, None)]);
    assert_eq!(cards[0].stills, 16);
}

#[test]
fn entries_that_draw_the_same_make_one_look() {
    let same = CardBuilder::new()
        .conditional_image(SHIP, &[7, 7])
        .references(1, 0, 0, 0)
        .build();
    let different = CardBuilder::new()
        .conditional_image(SHIP, &[7, 8])
        .references(2, 0, 0, 0)
        .build();
    let none = HotspotListBuilder::new().build();
    let cards = count(&[(1, same, none.clone(), None), (2, different, none, None)]);
    assert_eq!((cards[0].stills, cards[1].stills), (1, 2));
}

#[test]
fn an_empty_branch_leaves_no_button() {
    let switch = SwitchPayload::new(BRIDGE)
        .sub(5, &script(&[]))
        .sub(5, &script(&[(6, 0, &[])]))
        .words();
    let hotspots = HotspotListBuilder::new()
        .hotspot(7, 2, RECT, 2, &switch)
        .build();
    let cards = count(&[(1, view(1, false), hotspots, None)]);
    assert_eq!((cards[0].stills, cards[0].menus), (1, 2));
}

#[test]
fn hotspots_turned_on_and_off_on_the_card_give_button_sets() {
    // Hotspot 0 swaps itself for hotspot 1 and back; hotspot 2 turns hotspot 3 on but
    // leaves the card, so its effect is never seen.
    let hotspots = HotspotListBuilder::new()
        .hotspot(
            5,
            2,
            RECT,
            0,
            &script(&[(20, 0, &[1, 0xFFFF]), (19, 0, &[1, 1])]),
        )
        .hotspot(
            5,
            0,
            RECT,
            0,
            &script(&[(19, 0, &[1, 0]), (20, 0, &[1, 1])]),
        )
        .hotspot(
            5,
            2,
            RECT,
            0,
            &script(&[(19, 0, &[1, 3]), (34, 0, &[2, 0])]),
        )
        .hotspot(5, 0, RECT, 0, &script(&[(24, 0, &[9])]))
        .build();
    let cards = count(&[
        (1, view(1, false), hotspots, None),
        (2, view(2, false), HotspotListBuilder::new().build(), None),
    ]);
    assert_eq!(cards[0].enable_sets, 2);
    assert_eq!((cards[0].stills, cards[0].menus), (1, 2));
}

#[test]
fn each_page_of_a_book_is_a_still() {
    let init = CardScriptBuilder::new()
        .entry(0, 200, 0, &[12, 600, 601, 602], None)
        .build();
    let cards = count(&[(
        1,
        view(1, true),
        HotspotListBuilder::new().build(),
        Some(init),
    )]);
    assert_eq!(cards[0].stills, 12);
}

#[test]
fn checkpoint_states() {
    let checkpoints = Checkpoints::count();
    // Pages and hand: the sum over the 2^10 sets of pages in the books of the four
    // other things to hold and the pages not in a book, 14 × 1,024 − 10 × 512, and
    // the good ending: 9,217. Ways: 16. Arrival points: 16 + 4 × 8 + 16 = 64.
    assert_eq!(checkpoints.progress, 9_217 * 16);
    assert_eq!(checkpoints.with_arrival, 9_217 * 64);
    assert_eq!(checkpoints.bits(), 20);
}
