//! Myst Island's fireplace, from the archives extracted from the real source disc:
//! Myst Island and D'ni lowered with state into one disc that starts on the island,
//! compiled and played by `ld-vm`. From the dock, play walks into the library's
//! fireplace; there the grid's buttons show their close-ups, where they press in, the
//! fireplace's button turns back out into the library with no button pressed and with
//! any one button off the engine's pattern, and turns round into the hidden room at the
//! pattern. There either fireplace page can be taken, and the green book beyond links to
//! D'ni's arrival; with the white page held (as if brought from the dock vault), Atrus
//! takes it and comes back for the good ending, after which his Myst book links home. The
//! archives are not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_fireplace -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game, start_card};

/// An archive from the first extract stage output under `work/` that has it.
fn archive(name: &str) -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join(format!("files/{name}.dat")))
        .find(|p| p.is_file())
}

/// State shared by every age: the ending, the page held and the brothers' books.
const ENDING: u32 = 106;
const HELD: u32 = 1000;
const RED_BOOK: u32 = 1001;
const BLUE_BOOK: u32 = 1002;
/// The pages held: the fireplace's blue and red pages, and the white page.
const BLUE_FIREPLACE_PAGE: u16 = 6;
const RED_FIREPLACE_PAGE: u16 = 12;
const WHITE_PAGE: u16 = 13;
/// The good ending.
const GOOD: u16 = 4;

/// The fireplace grid's rows, top to bottom.
const ROWS: [u32; 6] = [1101, 1102, 1103, 1104, 1105, 1106];
/// The pattern the engine turns the fireplace round at, by row, the leftmost button
/// the highest bit.
const PATTERN: [u16; 6] = [195, 107, 163, 147, 204, 250];

/// Myst Island's cards: the fireplace facing the library, the grid, the hidden room and
/// the green book; the grid's halves and the first close-up of its buttons, which the
/// lowering adds.
const FIREPLACE: SceneId = SceneId(4159);
const GRID: SceneId = SceneId(4162);
const HIDDEN_ROOM: SceneId = SceneId(4166);
const GREEN_BOOK: SceneId = SceneId(4168);
const HALVES: [SceneId; 2] = [SceneId(41680), SceneId(41681)];
const FIRST_CLOSE_UP: u32 = 41620;
/// D'ni's cards: the arrival, Atrus's room, a view across it, the book on his desk,
/// open.
const ARRIVAL: SceneId = SceneId(5038);
const ROOM: SceneId = SceneId(5014);
const ACROSS: SceneId = SceneId(5024);
const DESK_BOOK_CARD: SceneId = SceneId(5013);
const OPEN_BOOK: SceneId = SceneId(5017);
/// Where a link to Myst Island's library arrives.
const HOME: SceneId = SceneId(4329 << 16 | 4396);

/// The grid's hotspots: its buttons, row by row from the top left; the fireplace's
/// button; the halves' hotspots. The hidden room's: the blue and the red page. The
/// green book's link. Atrus's room's: the book on the desk and his hand; the open
/// book's link.
const BUTTONS: u32 = 48;
const TURN_ROUND: u32 = 48;
const HALF_HOTSPOTS: [u32; 2] = [49, 50];
const BLUE_PAGE: u32 = 1;
const RED_PAGE: u32 = 2;
const LINK: u32 = 0;
const DESK_BOOK: u32 = 0;
const HAND: u32 = 1;

/// Myst Island and D'ni lowered into one disc that starts on the island, the page held
/// at the start set to `held`, compiled and started; `None` without the archives.
fn player(held: u16) -> Option<Player> {
    let (Some(myst_path), Some(dni_path)) = (archive("myst"), archive("dunny")) else {
        eprintln!("skipped: no extracted myst.dat and dunny.dat under work/extract");
        return None;
    };
    let open = |p: &PathBuf| Archive::open(BufReader::new(File::open(p).unwrap())).unwrap();
    let (mut a, mut b) = (open(&myst_path), open(&dni_path));
    let myst = Stack::read("myst", &mut a).unwrap();
    let dni = Stack::read("dunny", &mut b).unwrap();
    let myst_graph = NavGraph::build(&myst, start_card("myst").unwrap()).unwrap();
    let dni_graph = NavGraph::build(&dni, start_card("dunny").unwrap()).unwrap();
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
    let mut disc = lower_game(&mut ages).unwrap().disc;
    disc.variables
        .iter_mut()
        .find(|v| v.id == VariableId(HELD))
        .unwrap()
        .initial = held;
    // The clock tower's gears have more looks than a titleset holds, and clips that
    // could take more bytes than its menus hold, until the menus no play reaches are
    // pruned; the native writer takes up to 32,767 program chains in a titleset's menu
    // domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some(Player::new(disc, &limits))
}

impl Player {
    fn rows(&self) -> [u16; 6] {
        ROWS.map(|r| self.value(r))
    }

    /// Goes to `scene`, pressing nothing that changes the grid, the page or the books
    /// (entering Atrus's room may decide the ending).
    fn go(&mut self, scene: SceneId) {
        let keep: Vec<u32> = ROWS
            .into_iter()
            .chain([HELD, RED_BOOK, BLUE_BOOK])
            .collect();
        assert!(
            self.try_ride_keeping(scene, &keep),
            "{} cannot walk to {scene}",
            self.scene()
        );
    }

    /// Presses the grid's button at `place`, showing first its half, if it is not
    /// shown, and its close-up, unless a close-up of its row is shown.
    fn press_button(&mut self, place: u32) {
        let row = place / 8 * 8;
        if !(row..row + 8).any(|p| self.scene() == SceneId(FIRST_CLOSE_UP + p)) {
            let half = usize::from(place >= BUTTONS / 2);
            if !self.shows(place) {
                self.use_hotspot(HALF_HOTSPOTS[half]);
                assert_eq!(self.scene(), HALVES[half]);
            }
            self.use_hotspot(place);
            assert_eq!(self.scene(), SceneId(FIRST_CLOSE_UP + place));
        }
        self.use_hotspot(place);
        assert_eq!(self.scene(), SceneId(FIRST_CLOSE_UP + place));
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
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn the_fireplace_opens_only_at_the_pattern_onto_its_pages() {
    let Some(mut p) = player(0) else {
        return;
    };
    // Into the library's fireplace and round to the grid.
    p.go(GRID);
    assert_eq!(p.rows(), [0; 6]);
    let shown: Vec<u32> = (0..=50).filter(|&i| p.shows(i)).collect();
    assert_eq!(shown, [TURN_ROUND, 49, 50]);
    // No button pressed, and any one button off the pattern either way: back out.
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), FIREPLACE);
    for place in 0..BUTTONS {
        p.go(GRID);
        assert_eq!(p.rows(), [0; 6], "{place}");
        let mut rows = PATTERN;
        rows[(place / 8) as usize] ^= 128 >> (place % 8);
        p.set_rows(rows);
        p.use_hotspot(TURN_ROUND);
        assert_eq!(p.scene(), FIREPLACE, "{place}");
    }
    // The pattern: round into the hidden room.
    p.go(GRID);
    p.set_rows(PATTERN);
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), HIDDEN_ROOM);
    // Either fireplace page can be taken; taking the other puts the first back, and
    // a page held is put back where it was taken.
    p.use_hotspot(RED_PAGE);
    assert_eq!(p.value(HELD), RED_FIREPLACE_PAGE);
    p.use_hotspot(BLUE_PAGE);
    assert_eq!(p.value(HELD), BLUE_FIREPLACE_PAGE);
    p.use_hotspot(BLUE_PAGE);
    assert_eq!(p.value(HELD), 0);
    println!("{}", p.replays());
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn the_green_book_links_to_d_ni_for_the_good_ending() {
    let Some(mut p) = player(WHITE_PAGE) else {
        return;
    };
    p.go(GRID);
    p.set_rows(PATTERN);
    p.use_hotspot(TURN_ROUND);
    assert_eq!(p.scene(), HIDDEN_ROOM);
    // On to the green book, which links to D'ni with the white page still held.
    p.go(GREEN_BOOK);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), ARRIVAL);
    assert_eq!(p.value(HELD), WHITE_PAGE);
    // Atrus takes the white page and comes back; his book then links home.
    p.go(ROOM);
    p.use_hotspot(HAND);
    p.go(ACROSS);
    p.go(ROOM);
    p.use_hotspot(HAND);
    assert_eq!(p.value(ENDING), GOOD);
    p.use_hotspot(DESK_BOOK);
    assert_eq!(p.scene(), DESK_BOOK_CARD);
    p.go(OPEN_BOOK);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), HOME);
    println!("{}", p.replays());
}
