//! D'ni's ending with Atrus on a synthetic stack shaped like the age, lowered with
//! state together with a small Myst Island to link home to, compiled and played by
//! `ld-vm` key by key, each sequence then replayed as a script from first play: entering
//! Atrus's room with the white page, he asks for it, takes it from the hand's button,
//! is away, and the same button stands for the wait until he is back, the good ending,
//! every page in both books; only then does the Myst book on his desk link home.
//! Entering without the white page is the bad ending: the book can be looked at but
//! links nowhere, and nothing changes the ending again.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Disc, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, CardScriptBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::{Key, State};

// Opcodes: go to a card, zoom in and out, link to an age.
const CHANGE_CARD: u16 = 34;
const ZOOM_IN: u16 = 17;
const ZOOM_OUT: u16 = 18;
const CHANGE_STACK: u16 = 40;
/// The age a link names for Myst Island's library.
const TO_LIBRARY: u16 = 2;

// D'ni's handlers: the hand, Atrus's scene (the room's `INIT`) and the room's exits.
const HAND: u16 = 101;
const SCENE: u16 = 200;
const EXITS: [u16; 2] = [300, 100];

// D'ni's numbers: Atrus gone from his desk, and the Myst book on it.
const ATRUS_GONE: u16 = 0;
const MYST_BOOK: u16 = 1;

/// State shared by every age: the ending, the page held and the brothers' books.
const ENDING: u32 = 106;
const HELD: u32 = 1000;
const RED_BOOK: u32 = 1001;
const BLUE_BOOK: u32 = 1002;
/// The endings: not decided, Atrus asks, he is away, without the page, the good one.
const NOT_DECIDED: u16 = 0;
const ASKING: u16 = 1;
const AWAY: u16 = 2;
const WITHOUT_PAGE: u16 = 3;
const GOOD: u16 = 4;
/// Pages held: a red page, and the white page.
const RED_PAGE: u16 = 7;
const WHITE_PAGE: u16 = 13;

/// D'ni's cards, numbered as in the age: the arrival, the way to Atrus's room, a view
/// across the room to his desk, his room, the book on his desk and its close-up.
const ARRIVAL: u16 = 5038;
const WAY: u16 = 5009;
const ACROSS: u16 = 5024;
const ROOM: u16 = 5014;
const BOOK: u16 = 5013;
const OPEN_BOOK: u16 = 5017;
/// Myst Island's cards: two that zoom into the library's close view, and that view.
const LIBRARY_DOOR: u16 = 4329;
const LIBRARY_SIDE: u16 = 4330;
const LIBRARY: u16 = 4396;

/// The room's hotspots: the book on the desk and Atrus's hand. The open book's link.
const DESK_BOOK: u32 = 0;
const HAND_HOTSPOT: u32 = 1;
const LINK: u32 = 0;

/// The images: the cards', and the room's five and the view's two looks.
const CARD_IMAGE: u16 = 101;
const ROOM_IMAGES: [u16; 5] = [5011, 5018, 5014, 5019, 5019];
const ACROSS_IMAGES: [u16; 2] = [5024, 5025];

const ENABLED: u16 = 2;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// A card: its ID, its image or image switch, its hotspots and its `INIT` and `EXIT`
/// handlers.
type CardOf = (
    u16,
    CardBuilder,
    HotspotListBuilder,
    &'static [u16],
    &'static [u16],
);

/// An archive of `cards`.
fn archive(cards: Vec<CardOf>) -> Archive<Bytes<Vec<u8>>> {
    let mut archive = MohawkBuilder::new();
    let images: BTreeSet<u16> = [CARD_IMAGE]
        .into_iter()
        .chain(ROOM_IMAGES)
        .chain(ACROSS_IMAGES)
        .collect();
    for id in images {
        let shade = u8::try_from(id % 251).unwrap();
        archive = archive.resource(
            *b"PICT",
            id,
            None,
            &direct_pict(544, 333, &[shade; 3 * 544 * 333]),
        );
    }
    // `EXIT` entries end in a tail word, `INIT` entries not.
    let handlers = |list: &[u16], tail: Option<u16>| {
        list.iter()
            .fold(CardScriptBuilder::new(), |b, &h| {
                b.entry(0, h, 0, &[], tail)
            })
            .build()
    };
    for (id, view, hotspots, init, exit) in cards {
        let script = |list: &[u16]| if list.is_empty() { 0 } else { id };
        let view = view.references(id, 0, script(init), script(exit)).build();
        archive = archive.resource(*b"VIEW", id, None, &view).resource(
            *b"RLST",
            id,
            None,
            &hotspots.build(),
        );
        if !init.is_empty() {
            archive = archive.resource(*b"INIT", id, None, &handlers(init, None));
        }
        if !exit.is_empty() {
            archive = archive.resource(*b"EXIT", id, None, &handlers(exit, Some(1)));
        }
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

fn plain() -> CardBuilder {
    CardBuilder::new().image(CARD_IMAGE)
}

/// D'ni, read as the age:
///
/// - 5038, the arrival: on to the way to the room and to the view across it.
/// - 5009, the way: into the room, and back.
/// - 5024, across the room: Atrus at his desk or gone (an image switch on var 0); into
///   the room, and back.
/// - 5014, the room: its picture by the ending; `INIT` 200, `EXIT` 300 and 100; the
///   book on the desk, a switch on var 1 that goes to 5013 for 1 and 2; the hand
///   (handler 101); back to the way.
/// - 5013, the book: open it (5017), and back to the room.
/// - 5017, the open book: its link, a switch on var 1 that links to Myst Island's
///   library for 2; back to the room.
fn dni() -> Archive<Bytes<Vec<u8>>> {
    let back = [0, 0, 60, 332];
    let to_book = SwitchPayload::new(MYST_BOOK)
        .sub(5, &script(&[]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[BOOK, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[BOOK, 0])]))
        .words();
    let link = SwitchPayload::new(MYST_BOOK)
        .sub(5, &script(&[]))
        .sub(5, &script(&[]))
        .sub(5, &script(&[(CHANGE_STACK, 0, &[TO_LIBRARY, 0, 0])]))
        .words();
    archive(vec![
        (
            ARRIVAL,
            plain(),
            HotspotListBuilder::new()
                .go_to(0, rect(1), WAY)
                .go_to(0, rect(2), ACROSS),
            &[],
            &[],
        ),
        (
            WAY,
            plain(),
            HotspotListBuilder::new()
                .go_to(0, rect(1), ROOM)
                .go_to(1, back, ARRIVAL),
            &[],
            &[],
        ),
        (
            ACROSS,
            CardBuilder::new().conditional_image(ATRUS_GONE, &ACROSS_IMAGES),
            HotspotListBuilder::new()
                .go_to(0, rect(1), ROOM)
                .go_to(1, back, ARRIVAL),
            &[],
            &[],
        ),
        (
            ROOM,
            CardBuilder::new().conditional_image(ENDING as u16, &ROOM_IMAGES),
            HotspotListBuilder::new()
                .hotspot(7, ENABLED, rect(1), 0, &to_book)
                .hotspot(5, ENABLED, rect(2), 0, &script(&[(HAND, 0, &[])]))
                .go_to(1, back, WAY),
            &[SCENE],
            &EXITS,
        ),
        (
            BOOK,
            plain(),
            HotspotListBuilder::new()
                .go_to(0, rect(1), OPEN_BOOK)
                .go_to(1, back, ROOM),
            &[],
            &[],
        ),
        (
            OPEN_BOOK,
            plain(),
            HotspotListBuilder::new()
                .hotspot(7, ENABLED, rect(1), 0, &link)
                .go_to(1, back, ROOM),
            &[],
            &[],
        ),
    ])
}

/// Myst Island's library: two cards that zoom into its close view, which zooms out.
fn myst() -> Archive<Bytes<Vec<u8>>> {
    let zoom_in = script(&[(ZOOM_IN, 0, &[LIBRARY, 0])]);
    archive(vec![
        (
            LIBRARY_DOOR,
            plain(),
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(1), LIBRARY, &zoom_in)
                .go_to(0, rect(2), LIBRARY_SIDE),
            &[],
            &[],
        ),
        (
            LIBRARY_SIDE,
            plain(),
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(1), LIBRARY, &zoom_in)
                .go_to(0, rect(2), LIBRARY_DOOR),
            &[],
            &[],
        ),
        (
            LIBRARY,
            plain(),
            HotspotListBuilder::new().hotspot(
                5,
                ENABLED,
                rect(1),
                0,
                &script(&[(ZOOM_OUT, 0, &[0])]),
            ),
            &[],
            &[],
        ),
    ])
}

/// D'ni and Myst Island lowered into one disc that starts at D'ni's arrival, the page
/// held at the start set to `held`, as if brought from Myst Island.
fn disc(held: u16) -> Disc {
    let (mut a, mut b) = (dni(), myst());
    let dni = Stack::read("dunny", &mut a).unwrap();
    let myst = Stack::read("myst", &mut b).unwrap();
    let (dni_graph, myst_graph) = (
        NavGraph::build(&dni, ARRIVAL).unwrap(),
        NavGraph::build(&myst, LIBRARY_DOOR).unwrap(),
    );
    let mut ages = [
        Age {
            stack: &dni,
            graph: &dni_graph,
            archive: &mut a,
        },
        Age {
            stack: &myst,
            graph: &myst_graph,
            archive: &mut b,
        },
    ];
    let mut disc = lower_game(&mut ages).unwrap().disc;
    assert_eq!(disc.validate(), Ok(()));
    let page = disc
        .variables
        .iter_mut()
        .find(|v| v.id == VariableId(HELD))
        .unwrap();
    page.initial = held;
    disc
}

fn player(held: u16) -> Player {
    Player::new(disc(held), &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The scene a link to Myst Island's library arrives in.
const HOME: SceneId = SceneId((LIBRARY_DOOR as u32) << 16 | LIBRARY as u32);

impl Player {
    fn ending(&self) -> u16 {
        self.value(ENDING)
    }

    /// Goes to `card`, pressing nothing that changes the page or the books (entering
    /// the room may decide the ending).
    fn go(&mut self, card: u16) {
        assert!(
            self.try_ride_keeping(scene(card), &[HELD, RED_BOOK, BLUE_BOOK]),
            "{} cannot walk to {card}",
            self.scene()
        );
    }
}

impl Player {
    /// Every state that the arrows and Enter reach from first play, without the pause
    /// menu.
    fn played_states(&self) -> BTreeSet<State> {
        let vm = self.vm();
        let start = vm.start().unwrap();
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(state) = queue.pop_front() {
            for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
                let next = vm.press(state, key).unwrap();
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }
}

#[test]
fn atrus_takes_the_white_page_and_comes_back_for_the_good_ending() {
    let mut p = player(WHITE_PAGE);
    assert_eq!((p.ending(), p.value(HELD)), (NOT_DECIDED, WHITE_PAGE));
    p.go(ACROSS);
    let at_desk = p.state.menu;
    // Entering the room, Atrus asks for the page: the hand takes it, and the book on
    // the desk is not to be used yet.
    p.go(ROOM);
    assert_eq!(p.ending(), ASKING);
    let asking = p.state.menu;
    assert!(!p.shows(DESK_BOOK));
    // Leaving and coming back, he still asks.
    p.go(WAY);
    p.go(ROOM);
    assert_eq!((p.ending(), p.state.menu), (ASKING, asking));
    p.use_hotspot(HAND_HOTSPOT);
    assert_eq!(p.scene(), scene(ROOM));
    assert_eq!((p.ending(), p.value(HELD)), (AWAY, 0));
    assert_ne!(p.state.menu, asking);
    assert!(!p.shows(DESK_BOOK));
    // Away, he is gone from his desk seen across the room too.
    p.go(ACROSS);
    assert_ne!(p.state.menu, at_desk);
    // The hand's button is the wait: Atrus is back, the books are gone and both are
    // full.
    p.go(ROOM);
    assert_eq!(p.ending(), AWAY);
    p.use_hotspot(HAND_HOTSPOT);
    assert_eq!(p.ending(), GOOD);
    assert_eq!((p.value(RED_BOOK), p.value(BLUE_BOOK)), (127, 127));
    assert!(!p.shows(HAND_HOTSPOT));
    // Now the Myst book on the desk links home.
    p.use_hotspot(DESK_BOOK);
    assert_eq!(p.scene(), scene(BOOK));
    p.go(OPEN_BOOK);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), HOME);
    assert_eq!(p.ending(), GOOD);
    p.replays();
}

#[test]
fn without_the_white_page_atrus_gives_the_bad_ending() {
    for held in [0, RED_PAGE] {
        let mut p = player(held);
        p.go(ROOM);
        assert_eq!((p.ending(), p.value(HELD)), (WITHOUT_PAGE, held));
        assert!(!p.shows(HAND_HOTSPOT));
        // The book on the desk can be looked at, but links nowhere.
        p.use_hotspot(DESK_BOOK);
        p.go(OPEN_BOOK);
        assert!(!p.shows(LINK));
        // Nothing changes the ending again.
        p.go(ROOM);
        p.go(ARRIVAL);
        p.go(ROOM);
        assert_eq!(p.ending(), WITHOUT_PAGE);
        p.replays();
    }
}

#[test]
fn the_link_home_is_only_after_the_good_ending() {
    for held in [0, RED_PAGE, WHITE_PAGE] {
        let p = player(held);
        let mut endings = BTreeSet::new();
        let mut home = false;
        for state in p.played_states() {
            let ending = p.value_in(&state, ENDING);
            endings.insert(ending);
            if p.scene_in(&state) == HOME {
                home = true;
                assert_eq!(ending, GOOD);
            }
        }
        let expected: BTreeSet<u16> = if held == WHITE_PAGE {
            [NOT_DECIDED, ASKING, AWAY, GOOD].into()
        } else {
            [NOT_DECIDED, WITHOUT_PAGE].into()
        };
        assert_eq!(endings, expected, "holding {held}");
        assert_eq!(home, held == WHITE_PAGE);
    }
}
