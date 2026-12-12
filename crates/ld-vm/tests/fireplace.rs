//! Myst Island's fireplace on a synthetic stack shaped like the island's, lowered with
//! state together with a small D'ni, compiled and played by `ld-vm` key by key, each
//! sequence then replayed as a script from first play: the grid's card shows its two
//! halves, each half its 24 buttons, each button shows its close-up, which draws only
//! that button, and on the close-ups of its row it presses in or lets out; the fireplace's button turns the
//! fireplace round into the hidden room only at the engine's pattern, and with any
//! button off it turns back out into the library; the buttons start again let out each
//! time the grid is entered from elsewhere; in the hidden room either of the fireplace's
//! pages can be taken, and the green book beyond links to D'ni.

mod common;

use std::collections::BTreeSet;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, CardScriptBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes: take a page, go to a card, link to an age.
const TAKE_PAGE: u16 = 3;
const CHANGE_CARD: u16 = 34;
const CHANGE_STACK: u16 = 40;
/// The age a link names for D'ni.
const TO_DNI: u16 = 6;

// Myst Island's handlers: a button of the grid, the fireplace turning round, and the
// grid's card's entry.
const TOGGLE: u16 = 103;
const TURN: u16 = 104;
const GRID_INIT: u16 = 211;

/// Myst Island's numbers: the grid's rows, top to bottom; the pattern right; the
/// fireplace's blue and red pages present.
const ROWS: [u32; 6] = [1101, 1102, 1103, 1104, 1105, 1106];
const PATTERN_RIGHT: u16 = 23;
const BLUE_PAGE_PRESENT: u16 = 24;
const RED_PAGE_PRESENT: u16 = 25;
/// The page held, and the fireplace's blue and red pages as held.
const HELD: u32 = 1000;
const BLUE_FIREPLACE_PAGE: u16 = 6;
const RED_FIREPLACE_PAGE: u16 = 12;

/// The pattern the engine turns the fireplace round at, by row, the leftmost button
/// the highest bit.
const PATTERN: [u16; 6] = [195, 107, 163, 147, 204, 250];

/// Myst Island's cards: the library, the fireplace facing it, the grid, the hidden room,
/// the way to the green book and the book.
const LIBRARY: u16 = 4334;
const FIREPLACE: u16 = 4159;
const GRID: u16 = 4162;
const HIDDEN_ROOM: u16 = 4166;
const BEFORE_BOOK: u16 = 4167;
const GREEN_BOOK: u16 = 4168;
/// The halves of the grid and the close-ups of its buttons, which the lowering adds.
const HALVES: [u32; 2] = [41680, 41681];
const FIRST_CLOSE_UP: u32 = 41620;
/// D'ni's arrival, and a card beyond it.
const ARRIVAL: u16 = 5038;
const WAY: u16 = 5009;

/// The grid's hotspots: the buttons, row by row from the top left, then the fireplace's
/// button, and the halves' hotspots that the lowering adds. The hidden room's: on to the book, the blue and the red page, and the
/// fireplace's button. The book's link.
const BUTTONS: u32 = 48;
const TURN_ROUND: u32 = 48;
const HALF_HOTSPOTS: [u32; 2] = [49, 50];
const ON_TO_BOOK: u32 = 0;
const BLUE_PAGE: u32 = 1;
const RED_PAGE: u32 = 2;
const TURN_BACK: u32 = 3;
const LINK: u32 = 0;

/// The images: the cards', a button pressed and the two pages.
const CARD_IMAGE: u16 = 101;
const PRESSED: u16 = 4795;
const PAGE_IMAGES: [u16; 2] = [4163, 4164];

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// The rectangle of the grid's button at `place`, in rows of eight.
fn button_rect(place: u16) -> [i16; 4] {
    let (row, column) = (place / 8, place % 8);
    let (left, top) = (173 + 26 * column as i16, 168 + 25 * row as i16);
    [left, top, left + 26, top + 27]
}

/// A card: its ID, its hotspots and its `INIT` handlers.
type CardOf = (u16, HotspotListBuilder, &'static [u16]);

/// An archive of `cards`, each showing the card image.
fn archive(cards: Vec<CardOf>) -> Archive<Bytes<Vec<u8>>> {
    let mut archive = MohawkBuilder::new().resource(
        *b"PICT",
        CARD_IMAGE,
        None,
        &direct_pict(544, 333, &[7; 3 * 544 * 333]),
    );
    for (id, (width, height)) in [(PRESSED, (26, 27))]
        .into_iter()
        .chain(PAGE_IMAGES.map(|i| (i, (86, 106))))
    {
        let shade = u8::try_from(id % 251).unwrap();
        let size = (width * height) as usize;
        archive = archive.resource(
            *b"PICT",
            id,
            None,
            &direct_pict(width, height, &vec![shade; 3 * size]),
        );
    }
    for (id, hotspots, init) in cards {
        let script = if init.is_empty() { 0 } else { id };
        let view = CardBuilder::new()
            .image(CARD_IMAGE)
            .references(id, 0, script, 0)
            .build();
        archive = archive.resource(*b"VIEW", id, None, &view).resource(
            *b"RLST",
            id,
            None,
            &hotspots.build(),
        );
        if !init.is_empty() {
            let entries = init.iter().fold(CardScriptBuilder::new(), |b, &h| {
                b.entry(0, h, 0, &[], None)
            });
            archive = archive.resource(*b"INIT", id, None, &entries.build());
        }
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// A page in the hidden room: taken or put back on the page's variable, drawn while it
/// is there.
fn page(variable: u16, cursor: u16, image: u16) -> Vec<u16> {
    SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(TAKE_PAGE, variable, &[cursor])]))
        .images(variable)
        .image(image, Some([0, 0, 86, 106]))
        .words()
}

/// Myst Island, read as the island:
///
/// - 4334, the library: into the fireplace.
/// - 4159, the fireplace facing the library: its button turns it to the grid; back out.
/// - 4162, the grid: 48 buttons, each a script calling handler 103 with its row's word
///   (17 to 22) and its column's bit; the fireplace's button, a switch on var 23 that
///   turns back out to the library at 0 and into the hidden room at 1; `INIT` 211.
/// - 4166, the hidden room: on to the green book; the blue and the red fireplace page;
///   the fireplace's button, back to the grid.
/// - 4167, before the book: on to it, and back.
/// - 4168, the green book: its link to D'ni, and back.
fn myst() -> Archive<Bytes<Vec<u8>>> {
    let back = [0, 0, 60, 332];
    let mut grid = HotspotListBuilder::new();
    for place in 0..BUTTONS as u16 {
        let toggle = script(&[(TOGGLE, 17 + place / 8, &[128 >> (place % 8)])]);
        grid = grid.hotspot(5, ENABLED, button_rect(place), 0, &toggle);
    }
    let turn_round = SwitchPayload::new(PATTERN_RIGHT)
        .sub(5, &script(&[(CHANGE_CARD, 0, &[FIREPLACE, 0])]))
        .sub(
            5,
            &script(&[(TURN, 0, &[0]), (CHANGE_CARD, 0, &[HIDDEN_ROOM, 0])]),
        )
        .words();
    grid = grid.hotspot(7, ENABLED, [38, 162, 70, 219], 0, &turn_round);
    archive(vec![
        (
            LIBRARY,
            HotspotListBuilder::new().go_to(0, rect(1), FIREPLACE),
            &[],
        ),
        (
            FIREPLACE,
            HotspotListBuilder::new()
                .hotspot(
                    5,
                    ENABLED,
                    rect(0),
                    0,
                    &script(&[(CHANGE_CARD, 0, &[GRID, 0])]),
                )
                .go_to(0, rect(2), LIBRARY),
            &[],
        ),
        (GRID, grid, &[GRID_INIT]),
        (
            HIDDEN_ROOM,
            HotspotListBuilder::new()
                .go_to(0, rect(4), BEFORE_BOOK)
                .hotspot(
                    8,
                    ENABLED | DRAWS_IMAGES,
                    [190, 183, 276, 289],
                    0,
                    &page(BLUE_PAGE_PRESENT, 802, PAGE_IMAGES[0]),
                )
                .hotspot(
                    8,
                    ENABLED | DRAWS_IMAGES,
                    [276, 183, 362, 289],
                    0,
                    &page(RED_PAGE_PRESENT, 801, PAGE_IMAGES[1]),
                )
                .hotspot(
                    5,
                    ENABLED,
                    [38, 161, 70, 218],
                    0,
                    &script(&[(TURN, 0, &[1]), (CHANGE_CARD, 0, &[GRID, 0])]),
                ),
            &[],
        ),
        (
            BEFORE_BOOK,
            HotspotListBuilder::new()
                .go_to(0, rect(1), GREEN_BOOK)
                .go_to(0, back, HIDDEN_ROOM),
            &[],
        ),
        (
            GREEN_BOOK,
            HotspotListBuilder::new()
                .hotspot(
                    5,
                    ENABLED,
                    rect(5),
                    0,
                    &script(&[(CHANGE_STACK, 0, &[TO_DNI, GREEN_BOOK, 0])]),
                )
                .go_to(0, back, HIDDEN_ROOM),
            &[],
        ),
    ])
}

/// D'ni's arrival and a card beyond it.
fn dni() -> Archive<Bytes<Vec<u8>>> {
    archive(vec![
        (
            ARRIVAL,
            HotspotListBuilder::new().go_to(0, rect(1), WAY),
            &[],
        ),
        (
            WAY,
            HotspotListBuilder::new().go_to(0, rect(1), ARRIVAL),
            &[],
        ),
    ])
}

/// Myst Island and D'ni lowered into one disc that starts in the library, compiled and
/// started.
fn player() -> Player {
    let (mut a, mut b) = (myst(), dni());
    let myst = Stack::read("myst", &mut a).unwrap();
    let dni = Stack::read("dunny", &mut b).unwrap();
    let (myst_graph, dni_graph) = (
        NavGraph::build(&myst, LIBRARY).unwrap(),
        NavGraph::build(&dni, ARRIVAL).unwrap(),
    );
    let mut ages = [
        Age {
            stack: &myst,
            graph: &myst_graph,
            archive: &mut a,
        },
        Age {
            stack: &dni,
            graph: &dni_graph,
            archive: &mut b,
        },
    ];
    let disc = lower_game(&mut ages).unwrap().disc;
    assert_eq!(disc.validate(), Ok(()));
    Player::new(disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The close-up of the button at `place`.
fn close_up(place: u32) -> SceneId {
    SceneId(FIRST_CLOSE_UP + place)
}

/// The grid's card, its halves and the close-ups of its buttons.
fn grid_scenes() -> BTreeSet<SceneId> {
    [scene(GRID)]
        .into_iter()
        .chain(HALVES.map(SceneId))
        .chain((0..BUTTONS).map(close_up))
        .collect()
}

impl Player {
    fn rows(&self) -> [u16; 6] {
        ROWS.map(|r| self.value(r))
    }

    /// Walks to `card`, pressing no button of the grid.
    fn go(&mut self, card: u16) {
        assert!(
            self.try_walk_keeping(scene(card), &ROWS),
            "{} cannot walk to {card}",
            self.scene()
        );
    }

    /// Presses the button at `place`, showing first its half, if it is not shown, and
    /// its close-up, unless a close-up of its row is shown.
    fn press_button(&mut self, place: u32) {
        let row = place / 8 * 8;
        if !(row..row + 8).any(|p| self.scene() == close_up(p)) {
            let half = usize::from(place >= BUTTONS / 2);
            if !self.shows(place) {
                self.use_hotspot(HALF_HOTSPOTS[half]);
                assert_eq!(self.scene(), SceneId(HALVES[half]));
            }
            self.use_hotspot(place);
            assert_eq!(self.scene(), close_up(place));
        }
        self.use_hotspot(place);
        assert_eq!(self.scene(), close_up(place));
    }

    /// Presses the buttons whose bits differ between the rows and `rows`.
    fn set_rows(&mut self, rows: [u16; 6]) {
        for place in 0..BUTTONS {
            let (row, bit) = ((place / 8) as usize, 128 >> (place % 8));
            if (self.rows()[row] ^ rows[row]) & bit != 0 {
                self.press_button(place);
            }
        }
        assert_eq!(self.rows(), rows);
    }
}

#[test]
fn the_grid_shows_its_halves_and_a_close_up_per_button() {
    let mut p = player();
    p.go(GRID);
    // The grid's card shows only its halves and the fireplace's button.
    let shown: Vec<u32> = (0..=50).filter(|&i| p.shows(i)).collect();
    assert_eq!(shown, [TURN_ROUND, 49, 50]);
    let at_rest = p.state.menu;
    // A half shows its own buttons, the other half and the fireplace's button.
    p.use_hotspot(HALF_HOTSPOTS[1]);
    assert_eq!(p.scene(), SceneId(HALVES[1]));
    let shown: Vec<u32> = (0..=50).filter(|&i| p.shows(i)).collect();
    let expected: Vec<u32> = (24..=49).collect();
    assert_eq!(shown, expected);
    // A button shows its close-up; there it presses in, drawn pressed, and lets out,
    // drawn so.
    p.use_hotspot(30);
    assert_eq!((p.scene(), p.rows()), (close_up(30), [0; 6]));
    let out = p.state.menu;
    p.use_hotspot(30);
    assert_eq!((p.scene(), p.rows()), (close_up(30), [0, 0, 0, 0b10, 0, 0]));
    assert_ne!(p.state.menu, out);
    let pressed = p.state.menu;
    p.use_hotspot(30);
    assert_eq!((p.scene(), p.rows()), (close_up(30), [0; 6]));
    assert_eq!(p.state.menu, out);
    p.use_hotspot(30);
    assert_eq!(p.state.menu, pressed);
    // Another button of the row presses in there and shows its own close-up, where
    // the first is drawn at rest; a button of another row shows its close-up, where
    // it presses in; the other half keeps them.
    p.use_hotspot(31);
    assert_eq!(p.scene(), close_up(31));
    assert_eq!(p.rows(), [0, 0, 0, 0b11, 0, 0]);
    p.use_hotspot(47);
    assert_eq!((p.scene(), p.rows()), (close_up(47), [0, 0, 0, 0b11, 0, 0]));
    p.use_hotspot(47);
    assert_eq!(p.rows(), [0, 0, 0, 0b11, 0, 1]);
    p.use_hotspot(HALF_HOTSPOTS[0]);
    assert_eq!(p.scene(), SceneId(HALVES[0]));
    p.use_hotspot(0);
    assert_eq!((p.scene(), p.rows()), (close_up(0), [0, 0, 0, 0b11, 0, 1]));
    p.use_hotspot(0);
    assert_eq!(p.rows(), [128, 0, 0, 0b11, 0, 1]);
    // Every close-up has its half's buttons, the other half and the fireplace's button.
    for place in [0, 23, 24, 47] {
        p.press_button(place);
        let half = if place < 24 { 0..24 } else { 24..48 };
        let shown = (0..=50).filter(|&i| p.shows(i)).count();
        assert_eq!(shown, half.len() + 2, "{place}");
        p.press_button(place);
    }
    assert_ne!(p.state.menu, at_rest);
    println!("{}", p.replays());
}

#[test]
fn the_fireplace_turns_round_only_at_the_engine_s_pattern() {
    let mut p = player();
    p.go(GRID);
    // No button pressed: back out to the library side.
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), scene(FIREPLACE));
    // Every button off the pattern, one at a time, either way: back out, and the
    // grid's buttons are let out on coming back.
    for place in 0..BUTTONS {
        p.go(GRID);
        assert_eq!(p.rows(), [0; 6]);
        let mut rows = PATTERN;
        rows[(place / 8) as usize] ^= 128 >> (place % 8);
        p.set_rows(rows);
        p.use_hotspot(TURN_ROUND);
        assert_eq!(p.scene(), scene(FIREPLACE), "{place}");
    }
    // The pattern: into the hidden room; turning back lets the buttons out.
    p.go(GRID);
    p.set_rows(PATTERN);
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), scene(HIDDEN_ROOM));
    p.use_hotspot(TURN_BACK);
    assert_eq!((p.scene(), p.rows()), (scene(GRID), [0; 6]));
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), scene(FIREPLACE));
    println!("{}", p.replays());
}

#[test]
fn the_hidden_room_s_pages_and_the_green_book_to_d_ni() {
    let mut p = player();
    p.go(GRID);
    p.set_rows(PATTERN);
    assert!(grid_scenes().contains(&p.scene()));
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), scene(HIDDEN_ROOM));
    // Either page can be taken; taking the other puts the first back.
    let both = p.state.menu;
    p.use_hotspot(RED_PAGE);
    assert_eq!(p.value(HELD), RED_FIREPLACE_PAGE);
    assert_ne!(p.state.menu, both);
    p.use_hotspot(BLUE_PAGE);
    assert_eq!(p.value(HELD), BLUE_FIREPLACE_PAGE);
    p.use_hotspot(BLUE_PAGE);
    assert_eq!((p.value(HELD), p.state.menu), (0, both));
    p.use_hotspot(RED_PAGE);
    // The green book links to D'ni, the page still held.
    p.use_hotspot(ON_TO_BOOK);
    assert_eq!(p.scene(), scene(BEFORE_BOOK));
    p.go(GREEN_BOOK);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), scene(ARRIVAL));
    assert_eq!(p.value(HELD), RED_FIREPLACE_PAGE);
    println!("{}", p.replays());
}
