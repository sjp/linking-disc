//! D'ni's ending with Atrus, from the archives extracted from the real source disc:
//! D'ni and Myst Island lowered with state into one disc that starts at D'ni's arrival,
//! compiled and played by `ld-vm`. With the white page held (as if brought from Myst
//! Island), entering Atrus's room he asks for it; the hand's button gives it, he is
//! away, and the same button stands for the wait until he is back, the good ending,
//! every page in both books; only then does the Myst book on his desk link home to the
//! library. Without the white page, the room gives the bad ending: the book can be
//! looked at but links nowhere. The archives are not in the repository, so the tests
//! are ignored by default; run them with
//! `cargo test -p ld-vm --test real_ending -- --ignored --nocapture`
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
/// The endings: Atrus asks, he is away, without the page, the good one.
const ASKING: u16 = 1;
const AWAY: u16 = 2;
const WITHOUT_PAGE: u16 = 3;
const GOOD: u16 = 4;
const WHITE_PAGE: u16 = 13;

/// D'ni's cards: the arrival, Atrus's room, the book on his desk, open, and a view
/// across the room to the desk.
const ARRIVAL: SceneId = SceneId(5038);
const ROOM: SceneId = SceneId(5014);
const BOOK: SceneId = SceneId(5013);
const OPEN_BOOK: SceneId = SceneId(5017);
const ACROSS: SceneId = SceneId(5024);
/// Where a link to Myst Island's library arrives.
const HOME: SceneId = SceneId(4329 << 16 | 4396);

/// The room's hotspots: the book on the desk and Atrus's hand; the open book's link.
const DESK_BOOK: u32 = 0;
const HAND: u32 = 1;
const LINK: u32 = 0;

/// D'ni and Myst Island lowered into one disc that starts at D'ni's arrival, the page
/// held at the start set to `held`, compiled and started; `None` without the archives.
fn player(held: u16) -> Option<Player> {
    let (Some(dni_path), Some(myst_path)) = (archive("dunny"), archive("myst")) else {
        eprintln!("skipped: no extracted dunny.dat and myst.dat under work/extract");
        return None;
    };
    let open = |p: &PathBuf| Archive::open(BufReader::new(File::open(p).unwrap())).unwrap();
    let (mut a, mut b) = (open(&dni_path), open(&myst_path));
    let dni = Stack::read("dunny", &mut a).unwrap();
    let myst = Stack::read("myst", &mut b).unwrap();
    let dni_graph = NavGraph::build(&dni, start_card("dunny").unwrap()).unwrap();
    let myst_graph = NavGraph::build(&myst, start_card("myst").unwrap()).unwrap();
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
    let p = Player::new(disc, &limits);
    assert_eq!(p.scene(), ARRIVAL);
    Some(p)
}

impl Player {
    fn ending(&self) -> u16 {
        self.value(ENDING)
    }

    /// Goes to `scene`, pressing nothing that changes the page or the books (entering
    /// the room may decide the ending).
    fn go(&mut self, scene: SceneId) {
        assert!(
            self.try_ride_keeping(scene, &[HELD, RED_BOOK, BLUE_BOOK]),
            "{} cannot walk to {scene}",
            self.scene()
        );
    }
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn atrus_takes_the_white_page_and_comes_back_for_the_good_ending() {
    let Some(mut p) = player(WHITE_PAGE) else {
        return;
    };
    p.go(ACROSS);
    let at_desk = p.state.menu;
    p.go(ROOM);
    assert_eq!(p.ending(), ASKING);
    assert!(!p.shows(DESK_BOOK));
    p.use_hotspot(HAND);
    assert_eq!((p.ending(), p.value(HELD)), (AWAY, 0));
    assert!(!p.shows(DESK_BOOK));
    p.go(ACROSS);
    assert_ne!(p.state.menu, at_desk);
    p.go(ROOM);
    p.use_hotspot(HAND);
    assert_eq!(p.ending(), GOOD);
    assert_eq!((p.value(RED_BOOK), p.value(BLUE_BOOK)), (127, 127));
    assert!(!p.shows(HAND));
    p.use_hotspot(DESK_BOOK);
    assert_eq!(p.scene(), BOOK);
    p.go(OPEN_BOOK);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), HOME);
    println!("{}", p.replays());
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn without_the_white_page_atrus_gives_the_bad_ending() {
    let Some(mut p) = player(0) else {
        return;
    };
    p.go(ROOM);
    assert_eq!(p.ending(), WITHOUT_PAGE);
    assert!(!p.shows(HAND));
    p.use_hotspot(DESK_BOOK);
    assert_eq!(p.scene(), BOOK);
    p.go(OPEN_BOOK);
    assert!(!p.shows(LINK));
    p.go(ARRIVAL);
    p.go(ROOM);
    assert_eq!(p.ending(), WITHOUT_PAGE);
    println!("{}", p.replays());
}
