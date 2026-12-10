//! The courtyard boxes and the sunken ship on a synthetic stack shaped like Myst
//! Island's, lowered with state, compiled and played by `ld-vm` key by key, each
//! sequence then replayed as a script from first play: each box is shown on its card,
//! and a button opens or shuts it; the ship rises once the boxes open are the engine's
//! answer and sinks again as soon as they are not, and only afloat does the dock lead
//! onto it; and in every state play reaches, the ship is afloat exactly at the answer,
//! and every set of boxes open can be reached.

mod common;

use std::collections::BTreeSet;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::Key;

// Opcodes.
const TOGGLE: u16 = 0;
const SET_VARIABLE: u16 = 1;

// Myst Island's age handlers: the check after a box is opened or shut; the hover over
// a box, entering and leaving; the box card's entry; and the dock's entry, which
// enables the way onto the ship while it is afloat.
const CHECK: u16 = 105;
const HOVER: [u16; 2] = [183, 184];
const BOX_INIT: u16 = 201;
const SHIP_INIT: u16 = 204;

// Catalogue numbers of Myst Island: the ship afloat, the card's scratch value, and the
// boxes open, one bit each of the boxes 26 to 33.
const SHIP_AFLOAT: u32 = 10;
const SCRATCH: u16 = 105;
const BOXES_OPEN: u32 = 1107;

/// The boxes open that raise the ship: the leaf (27), the snake (30) and the beetle (31).
const ANSWER: u16 = 1 << 1 | 1 << 4 | 1 << 5;

/// The cards, numbered as on Myst Island: the courtyard, the dock and the ship's deck;
/// and the box cards, by the box's catalogue number from 26.
const COURTYARD: u16 = 4209;
const DOCK: u16 = 4149;
const DECK: u16 = 4024;
const BOX_CARDS: [u16; 8] = [4275, 4272, 4269, 4266, 4263, 4260, 4257, 4278];

/// The hotspots of a box card: the hover area, the box and the way back. And the dock's
/// way onto the ship, which its entry names.
const BOX: u32 = 1;
const ONTO_SHIP: u32 = 2;

/// The images: the cards, the dock with the ship sunk and afloat, and a box shut and
/// open.
const CARD_IMAGE: u16 = 101;
const DOCK_SUNK: u16 = 102;
const DOCK_AFLOAT: u16 = 103;
const BOX_SHUT: u16 = 104;
const BOX_OPEN: u16 = 105;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// The stack, read as Myst Island:
///
/// - 4209, the courtyard: to each box card and to the dock.
/// - each box card: the hover area that shows the box; the box, a script that plays
///   nothing, toggles the box's number and calls handler 105 with the card, drawn shut
///   or open by an image list on the box's number; and the way back. Its entry sets the
///   scratch value to 0 and calls handler 201.
/// - 4149, the dock, drawn with the ship sunk or afloat (var 10): back to the
///   courtyard twice, and onto the ship (hotspot 2), disabled in the data and enabled by
///   handler 204 in its entry.
/// - 4024, the ship's deck: back to the dock.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let mut archive = MohawkBuilder::new();
    for id in [CARD_IMAGE, DOCK_SUNK, DOCK_AFLOAT] {
        let shade = u8::try_from(id % 251).unwrap();
        let pict = direct_pict(544, 333, &[shade; 3 * 544 * 333]);
        archive = archive.resource(*b"PICT", id, None, &pict);
    }
    for id in [BOX_SHUT, BOX_OPEN] {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card =
        |id: u16, view: CardBuilder, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
            let view = view
                .references(id, 0, if init.is_some() { id } else { 0 }, 0)
                .build();
            archive = std::mem::take(&mut archive)
                .resource(*b"VIEW", id, None, &view)
                .resource(*b"RLST", id, None, &hotspots.build());
            if let Some(init) = init {
                archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
            }
        };
    let mut courtyard = HotspotListBuilder::new();
    for (n, &box_card) in BOX_CARDS.iter().enumerate() {
        courtyard = courtyard.go_to(0, rect(i16::try_from(n).unwrap()), box_card);
    }
    card(
        COURTYARD,
        CardBuilder::new().image(CARD_IMAGE),
        courtyard.go_to(0, rect(8), DOCK),
        None,
    );
    for (n, &box_card) in BOX_CARDS.iter().enumerate() {
        let number = 26 + u16::try_from(n).unwrap();
        let toggle = SwitchPayload::new(0xFFFF)
            .sub(
                5,
                &script(&[(TOGGLE, number, &[]), (CHECK, 0, &[box_card])]),
            )
            .images(number)
            .image(CARD_IMAGE, None)
            .image(BOX_SHUT, Some(PART))
            .image(BOX_OPEN, Some(PART))
            .words();
        card(
            box_card,
            CardBuilder::new().image(CARD_IMAGE),
            HotspotListBuilder::new()
                .hotspot(13, 0, rect(1), 0, &HOVER)
                .hotspot(8, ENABLED | DRAWS_IMAGES, rect(1), 0, &toggle)
                .go_to(0, rect(3), COURTYARD),
            Some(
                CardScriptBuilder::new()
                    .entry(0, SET_VARIABLE, SCRATCH, &[0], None)
                    .entry(0, BOX_INIT, 0, &[box_card + 2000], None)
                    .build(),
            ),
        );
    }
    card(
        DOCK,
        CardBuilder::new().conditional_image(SHIP_AFLOAT as u16, &[DOCK_SUNK, DOCK_AFLOAT]),
        HotspotListBuilder::new()
            .go_to(0, rect(0), COURTYARD)
            .go_to(0, rect(1), COURTYARD)
            .hotspot(0, 0, rect(2), DECK, &[]),
        Some(
            CardScriptBuilder::new()
                .entry(2, SHIP_INIT, 0, &[], None)
                .build(),
        ),
    );
    card(
        DECK,
        CardBuilder::new().image(CARD_IMAGE),
        HotspotListBuilder::new().go_to(0, rect(0), DOCK),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, COURTYARD).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The box card of catalogue number `number`.
fn box_card(number: u16) -> SceneId {
    scene(BOX_CARDS[usize::from(number - 26)])
}

impl Player {
    /// Whether the box of catalogue number `number` is open.
    fn open(&self, number: u16) -> bool {
        self.value(BOXES_OPEN) & 1 << (number - 26) != 0
    }

    /// Opens or shuts the box of catalogue number `number` on its card.
    fn flip(&mut self, number: u16) {
        self.walk_to(box_card(number));
        let was = self.open(number);
        self.use_hotspot(BOX);
        assert_eq!(self.scene(), box_card(number));
        assert_eq!(self.open(number), !was, "box {number}");
    }

    fn afloat(&self) -> bool {
        self.value(SHIP_AFLOAT) == 1
    }

    /// Whether the dock leads onto the ship.
    fn boards(&mut self) -> bool {
        self.walk_to(scene(DOCK));
        if !self.try_use(ONTO_SHIP) {
            return false;
        }
        assert_eq!(self.scene(), scene(DECK));
        true
    }
}

#[test]
fn each_box_is_shown_and_opens_and_shuts() {
    let mut p = player();
    // Each box card has a look for the box shut and one for it open, and nothing
    // tells whether it is shown: the disc always shows it.
    for &card in &BOX_CARDS {
        let s = p.disc.scene(scene(card)).unwrap();
        assert_eq!(s.variants.len(), 1, "card {card}");
        assert!(
            p.disc
                .variable(ld_ir::VariableId(u32::from(card) << 16 | 105))
                .is_none()
        );
    }
    for number in 26..=33 {
        p.flip(number);
        assert!(p.open(number));
        let s = p.disc.scene(p.scene()).unwrap();
        let value = |v: ld_ir::VariableId| p.value(v.0);
        assert_eq!(s.still_in(&value), s.variants[0].still, "box {number} open");
        p.flip(number);
        assert!(!p.open(number));
        assert!(!p.afloat());
    }
    assert_eq!(p.value(BOXES_OPEN), 0);
    p.replays();
}

#[test]
fn the_ship_rises_only_at_the_answer() {
    let mut p = player();
    assert!(!p.boards(), "the ship is sunk at the start");
    // Two of the answer's boxes: still sunk.
    p.flip(27);
    p.flip(30);
    assert!(!p.afloat());
    // The third: it rises, and the dock leads onto it.
    p.flip(31);
    assert!(p.afloat());
    assert_eq!(p.value(BOXES_OPEN), ANSWER);
    assert!(p.boards());
    // Another box open as well: it sinks; shut again, it rises.
    p.flip(33);
    assert!(!p.afloat());
    assert!(!p.boards());
    p.flip(33);
    assert!(p.afloat());
    // One of the answer's shut: it sinks.
    p.flip(30);
    assert!(!p.afloat());
    assert!(!p.boards());
    p.replays();
}

#[test]
fn the_ship_is_afloat_exactly_at_the_answer_in_every_state() {
    let p = player();
    let vm = p.vm();
    let mut sets = BTreeSet::new();
    let mut boarded = 0;
    for state in p.every_state() {
        let open = p.value_in(&state, BOXES_OPEN);
        sets.insert(open);
        assert_eq!(
            p.value_in(&state, SHIP_AFLOAT) == 1,
            open == ANSWER,
            "boxes {open:08b} in {}",
            p.scene_in(&state)
        );
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) == scene(DECK) && p.scene_in(&state) == scene(DOCK) {
                assert_eq!(open, ANSWER);
                boarded += 1;
            }
        }
    }
    assert_eq!(sets.len(), 256);
    assert!(boarded > 0);
}
