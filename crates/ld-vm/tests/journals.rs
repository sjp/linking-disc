//! The library journals on a synthetic stack shaped like Myst Island's, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: each journal's pages are cut into buttons that turn back
//! and forward by one page, by five (stopping at the journal's own last page) and to
//! the first or the last, each shown only while it has somewhere to go; every page of
//! every journal is reached from the first and shows its own picture; and a journal
//! opens at its first page each time it is entered.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Button, ContentHash, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state};
use ld_testkit::hotspot::script;
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Myst Island's age handlers: a book's `INIT` and `EXIT`, and a journal's left and
// right pages.
const BOOK_INIT: u16 = 200;
const BOOK_EXIT: u16 = 301;
const BACK: u16 = 101;
const FORWARD: u16 = 102;

/// The page shown, a catalogue number of Myst Island.
const PAGE: u32 = 1130;

/// The shelf, and two journals (their cards on Myst Island): the card, its pages and
/// the image of its first page, which is also the card's picture.
const SHELF: u16 = 4058;
const JOURNALS: [(u16, u16, u16); 2] = [(4047, 12, 4043), (4060, 4, 5060)];

const ENABLED: u16 = 2;
/// A journal's left and right pages, as on Myst Island.
const LEFT: [i16; 4] = [88, 11, 282, 319];
const RIGHT: [i16; 4] = [281, 11, 475, 319];

/// The stack, read as Myst Island:
///
/// - 4058, the shelf: goes to each journal.
/// - 4047 and 4060, the journals: the left and right pages, whose clicks call the
///   journal handlers; back to the shelf; their `INIT` opens the journal with 12 and
///   4 pages.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for &(_, pages, first) in &JOURNALS {
        for id in first..first + pages {
            let shade = u8::try_from(id % 251).unwrap();
            let page = direct_pict(544, 333, &[shade; 3 * 544 * 333]);
            archive = archive.resource(*b"PICT", id, None, &page);
        }
    }
    let shelf = CardBuilder::new()
        .image(101)
        .references(SHELF, 0, 0, 0)
        .build();
    let mut to_journals = HotspotListBuilder::new();
    for (n, &(card, ..)) in (0..).zip(&JOURNALS) {
        to_journals = to_journals.go_to(0, [10 + 200 * n, 20, 200 + 200 * n, 300], card);
    }
    archive = archive.resource(*b"VIEW", SHELF, None, &shelf).resource(
        *b"RLST",
        SHELF,
        None,
        &to_journals.build(),
    );
    for &(card, pages, first) in &JOURNALS {
        let view = CardBuilder::new()
            .image(first)
            .references(card, 0, card, card)
            .build();
        let init = CardScriptBuilder::new()
            .entry(0, BOOK_INIT, 0, &[pages, first, 0, 0], None)
            .build();
        let exit = CardScriptBuilder::new()
            .entry(0, BOOK_EXIT, 0, &[], Some(1))
            .build();
        let hotspots = HotspotListBuilder::new()
            .hotspot(5, ENABLED, LEFT, 0, &script(&[(BACK, 0, &[])]))
            .hotspot(5, ENABLED, RIGHT, 0, &script(&[(FORWARD, 0, &[])]))
            .go_to(0, [0, 0, 546, 332], SHELF);
        archive = archive
            .resource(*b"VIEW", card, None, &view)
            .resource(*b"RLST", card, None, &hotspots.build())
            .resource(*b"INIT", card, None, &init)
            .resource(*b"EXIT", card, None, &exit);
    }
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

/// A page's button: on the left page (back) or the right (forward), and which of its
/// three bands from the top: by one, by five, to the end.
#[derive(Clone, Copy, Debug)]
struct Turn {
    forward: bool,
    band: i32,
}

const BACK_ONE: Turn = Turn {
    forward: false,
    band: 0,
};
const BACK_FIVE: Turn = Turn {
    forward: false,
    band: 1,
};
const TO_FIRST: Turn = Turn {
    forward: false,
    band: 2,
};
const FORWARD_ONE: Turn = Turn {
    forward: true,
    band: 0,
};
const FORWARD_FIVE: Turn = Turn {
    forward: true,
    band: 1,
};
const TO_LAST: Turn = Turn {
    forward: true,
    band: 2,
};
const TURNS: [Turn; 6] = [
    BACK_ONE,
    BACK_FIVE,
    TO_FIRST,
    FORWARD_ONE,
    FORWARD_FIVE,
    TO_LAST,
];

impl Turn {
    /// Whether `button` is this turn.
    fn is(self, button: &Button) -> bool {
        let page = if self.forward { RIGHT } else { LEFT };
        let (top, height) = (i32::from(page[1]), i32::from(page[3] - page[1]));
        button.rect.left == i32::from(page[0])
            && button.rect.top == top + height * self.band / 3
            && button.rect.bottom == top + height * (self.band + 1) / 3
    }
}

impl Player {
    fn page(&self) -> u16 {
        self.value(PAGE)
    }

    /// Turns the page, if the journal shows that button, and returns the page shown.
    fn try_turn(&mut self, turn: Turn) -> Option<u16> {
        let journal = self.scene();
        self.try_use_where(|b| turn.is(b)).then(|| {
            assert_eq!(self.scene(), journal);
            self.page()
        })
    }

    fn turn(&mut self, turn: Turn) -> u16 {
        self.try_turn(turn)
            .unwrap_or_else(|| panic!("no {turn:?} at page {}", self.page()))
    }

    /// The image drawn as the still shown.
    fn picture(&self, stills: &BTreeMap<ContentHash, Still>) -> u16 {
        let menu = self.program.menu(self.state.menu).unwrap();
        picture_of(&stills[&menu.still.unwrap().hash])
    }
}

/// The page image a still of a journal shows: the page drawn over the card's picture,
/// or the picture itself, which is the first page.
fn picture_of(still: &Still) -> u16 {
    match still.layers.as_slice() {
        [] => still.base.id,
        [layer] => layer.image.id,
        _ => panic!("{still:?}"),
    }
}

#[test]
fn the_buttons_turn_by_one_by_five_and_to_the_ends() {
    let (mut p, stills) = player();
    let (card, pages, first) = JOURNALS[0];
    let last = pages - 1;
    p.walk_to(scene(card));
    assert_eq!((p.page(), p.picture(&stills)), (0, first));

    // At the first page there is no way back.
    for turn in [BACK_ONE, BACK_FIVE, TO_FIRST] {
        assert_eq!(p.try_turn(turn), None, "{turn:?}");
    }
    assert_eq!(p.turn(FORWARD_ONE), 1);
    assert_eq!(p.turn(FORWARD_FIVE), 6);
    assert_eq!(p.picture(&stills), first + 6);
    assert_eq!(p.turn(BACK_ONE), 5);
    assert_eq!(p.turn(BACK_FIVE), 0);
    assert_eq!(p.turn(TO_LAST), last);
    assert_eq!(p.picture(&stills), first + last);

    // At the last page there is no way forward.
    for turn in [FORWARD_ONE, FORWARD_FIVE, TO_LAST] {
        assert_eq!(p.try_turn(turn), None, "{turn:?}");
    }
    assert_eq!(p.turn(BACK_FIVE), last - 5);
    // Five pages stop at the journal's own last page, and at the first.
    assert_eq!(p.turn(BACK_ONE), last - 6);
    assert_eq!(p.turn(FORWARD_FIVE), last - 1);
    assert_eq!(p.turn(BACK_ONE), last - 2);
    assert_eq!(p.turn(FORWARD_FIVE), last);
    assert_eq!(p.turn(TO_FIRST), 0);
    p.turn(FORWARD_ONE);
    p.turn(FORWARD_ONE);
    assert_eq!(p.turn(BACK_FIVE), 0);

    // A journal of four pages: five pages go to its last at once.
    let (card, pages, first) = JOURNALS[1];
    p.walk_to(scene(card));
    assert_eq!(p.turn(FORWARD_FIVE), pages - 1);
    assert_eq!(p.picture(&stills), first + pages - 1);
    assert_eq!(p.turn(BACK_FIVE), 0);
    p.replays();
}

#[test]
fn every_page_is_reached_from_the_first_and_shows_its_picture() {
    let (p, stills) = player();
    let mut reached: BTreeMap<SceneId, BTreeSet<u16>> = BTreeMap::new();
    for state in p.every_state() {
        let at = p.scene_in(&state);
        let Some(&(_, _, first)) = JOURNALS.iter().find(|j| scene(j.0) == at) else {
            continue;
        };
        let page = p.value_in(&state, PAGE);
        let menu = p.program.menu(state.menu).unwrap();
        assert_eq!(picture_of(&stills[&menu.still.unwrap().hash]), first + page);
        reached.entry(at).or_default().insert(page);
    }
    for (card, pages, _) in JOURNALS {
        assert_eq!(reached[&scene(card)], (0..pages).collect(), "{card}");
    }

    // Forward one page at a time, from the first to the last of each journal.
    let (mut p, stills) = player();
    for (card, pages, first) in JOURNALS {
        p.walk_to(scene(card));
        for page in 1..pages {
            assert_eq!(p.turn(FORWARD_ONE), page);
            assert_eq!(p.picture(&stills), first + page);
        }
        for turn in TURNS.into_iter().filter(|t| t.forward) {
            assert_eq!(p.try_turn(turn), None, "{turn:?}");
        }
    }
    p.replays();
}

#[test]
fn a_journal_opens_at_its_first_page_each_time() {
    let (mut p, stills) = player();
    let (card, _, first) = JOURNALS[0];
    p.walk_to(scene(card));
    p.turn(FORWARD_FIVE);
    p.turn(FORWARD_ONE);
    assert_eq!(p.page(), 6);
    p.walk_to(scene(SHELF));
    p.walk_to(scene(JOURNALS[1].0));
    assert_eq!((p.page(), p.picture(&stills)), (0, JOURNALS[1].2));
    p.walk_to(scene(SHELF));
    p.walk_to(scene(card));
    assert_eq!((p.page(), p.picture(&stills)), (0, first));
    p.replays();
}
