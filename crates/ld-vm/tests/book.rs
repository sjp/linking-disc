//! The combination book on a synthetic stack shaped like Myst Island's, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: the book's buttons turn back and forward by one page, by five
//! and to the first or the last, each shown only while it has somewhere to go; every
//! page is reached from the first and shows its own spread; and the book opens at the
//! first page each time it is entered.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Button, ContentHash, Effect, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Myst Island's age handlers: the book's `INIT` and `EXIT`, and the left and right
// pages' mouse-down, drag and mouse-up.
const BOOK_INIT: u16 = 200;
const BOOK_EXIT: u16 = 301;
const LEFT_HANDLERS: [u16; 3] = [191, 100, 180];
const RIGHT_HANDLERS: [u16; 3] = [190, 100, 180];

/// The book's page, a catalogue number of Myst Island.
const PAGE: u32 = 1130;
/// The spreads, and the image of the first; the others follow it.
const PAGES: u16 = 150;
const FIRST_SPREAD: u16 = 5000;
const LAST: u16 = PAGES - 1;

/// The cards: the shelf the book is on, and the book (its card on Myst Island).
const SHELF: u16 = 4058;
const BOOK: u16 = 4059;

const ENABLED: u16 = 2;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 200 * n, 20, 200 + 200 * n, 300]
}

/// A control with the handlers.
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ]
}

/// The stack, read as Myst Island:
///
/// - 4058, the shelf: goes to the book.
/// - 4059, the book: the left and right pages, controls whose handlers are the book's;
///   back to the shelf; its `INIT` opens the book with 150 spreads.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for id in FIRST_SPREAD..FIRST_SPREAD + PAGES {
        let shade = u8::try_from(id % 251).unwrap();
        let spread = direct_pict(289, 107, &[shade; 3 * 289 * 107]);
        archive = archive.resource(*b"PICT", id, None, &spread);
    }
    let shelf = CardBuilder::new()
        .image(101)
        .references(SHELF, 0, 0, 0)
        .build();
    let book = CardBuilder::new()
        .image(101)
        .references(BOOK, 0, BOOK, BOOK)
        .build();
    let init = CardScriptBuilder::new()
        .entry(0, BOOK_INIT, 0, &[PAGES, FIRST_SPREAD, 0, 0], None)
        .build();
    let exit = CardScriptBuilder::new()
        .entry(0, BOOK_EXIT, 0, &[], Some(1))
        .build();
    let pages = HotspotListBuilder::new()
        .hotspot(11, ENABLED, rect(0), 0, &control(LEFT_HANDLERS))
        .hotspot(11, ENABLED, rect(1), 0, &control(RIGHT_HANDLERS))
        .go_to(0, [0, 0, 544, 322], SHELF);
    let archive = archive
        .resource(*b"VIEW", SHELF, None, &shelf)
        .resource(
            *b"RLST",
            SHELF,
            None,
            &HotspotListBuilder::new().go_to(0, rect(0), BOOK).build(),
        )
        .resource(*b"VIEW", BOOK, None, &book)
        .resource(*b"RLST", BOOK, None, &pages.build())
        .resource(*b"INIT", BOOK, None, &init)
        .resource(*b"EXIT", BOOK, None, &exit);
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started, with how each still is made.
fn player() -> (Player, BTreeMap<ContentHash, Still>) {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, SHELF).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    (Player::new(lowering.disc, &Limits::NATIVE), lowering.stills)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// A turn of the page: by one or five pages back or forward, or to an end.
#[derive(Clone, Copy, Debug)]
enum Turn {
    Back(u16),
    Forward(u16),
    To(u16),
}

impl Turn {
    /// Whether `button` is this turn.
    fn is(self, button: &Button) -> bool {
        match (self, button.action.effects.as_slice()) {
            (Turn::Back(n), [Effect::Subtract { amount, .. }]) => *amount == n,
            (Turn::Forward(n), [Effect::Add { amount, .. }]) => *amount == n,
            (Turn::To(page), [Effect::Set { value, .. }]) => *value == page,
            _ => false,
        }
    }
}

impl Player {
    fn page(&self) -> u16 {
        self.value(PAGE)
    }

    /// Turns the page, if the book shows that button, and returns the page shown.
    fn try_turn(&mut self, turn: Turn) -> Option<u16> {
        assert_eq!(self.scene(), scene(BOOK));
        self.try_use_where(|b| turn.is(b)).then(|| {
            assert_eq!(self.scene(), scene(BOOK));
            self.page()
        })
    }

    fn turn(&mut self, turn: Turn) -> u16 {
        self.try_turn(turn)
            .unwrap_or_else(|| panic!("no {turn:?} at page {}", self.page()))
    }

    /// The spread drawn over the still shown.
    fn spread(&self, stills: &BTreeMap<ContentHash, Still>) -> u16 {
        let menu = self.program.menu(self.state.menu).unwrap();
        spread_of(&stills[&menu.still.unwrap().hash])
    }
}

/// The spread a still of the book shows.
fn spread_of(still: &Still) -> u16 {
    let [layer] = still.layers.as_slice() else {
        panic!("{still:?}");
    };
    layer.image.id - FIRST_SPREAD
}

#[test]
fn the_buttons_turn_by_one_by_five_and_to_the_ends() {
    let (mut p, stills) = player();
    p.walk_to(scene(BOOK));
    assert_eq!((p.page(), p.spread(&stills)), (0, 0));

    // At the first page there is no way back.
    for turn in [Turn::Back(1), Turn::Back(5), Turn::To(0)] {
        assert_eq!(p.try_turn(turn), None, "{turn:?}");
    }
    assert_eq!(p.turn(Turn::Forward(1)), 1);
    assert_eq!(p.turn(Turn::Forward(5)), 6);
    assert_eq!(p.spread(&stills), 6);
    assert_eq!(p.turn(Turn::Back(1)), 5);
    assert_eq!(p.turn(Turn::Back(5)), 0);
    assert_eq!(p.turn(Turn::To(LAST)), LAST);
    assert_eq!(p.spread(&stills), LAST);

    // At the last page there is no way forward.
    for turn in [Turn::Forward(1), Turn::Forward(5), Turn::To(LAST)] {
        assert_eq!(p.try_turn(turn), None, "{turn:?}");
    }
    assert_eq!(p.turn(Turn::Back(5)), LAST - 5);
    // Five pages stop at the ends.
    assert_eq!(p.turn(Turn::Forward(5)), LAST);
    assert_eq!(p.turn(Turn::To(0)), 0);
    p.turn(Turn::Forward(1));
    p.turn(Turn::Forward(1));
    assert_eq!(p.turn(Turn::Back(5)), 0);
    p.replays();
}

#[test]
fn every_page_is_reached_from_the_first_and_shows_its_spread() {
    let (p, stills) = player();
    let mut reached = BTreeSet::new();
    for state in p.every_state() {
        if p.scene_in(&state) != scene(BOOK) {
            continue;
        }
        let page = p.value_in(&state, PAGE);
        let menu = p.program.menu(state.menu).unwrap();
        assert_eq!(spread_of(&stills[&menu.still.unwrap().hash]), page);
        reached.insert(page);
    }
    assert_eq!(reached, (0..PAGES).collect());

    // Forward one page at a time, from the first to the last.
    let (mut p, stills) = player();
    p.walk_to(scene(BOOK));
    for page in 1..PAGES {
        assert_eq!(p.turn(Turn::Forward(1)), page);
        assert_eq!(p.spread(&stills), page);
    }
    p.replays();
}

#[test]
fn the_book_opens_at_the_first_page_each_time() {
    let (mut p, stills) = player();
    p.walk_to(scene(BOOK));
    p.turn(Turn::Forward(5));
    p.turn(Turn::Forward(1));
    assert_eq!(p.page(), 6);
    p.walk_to(scene(SHELF));
    p.walk_to(scene(BOOK));
    assert_eq!((p.page(), p.spread(&stills)), (0, 0));
    p.replays();
}
