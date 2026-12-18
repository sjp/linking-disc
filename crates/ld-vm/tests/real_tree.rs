//! The cabin's boiler and the tree elevator of Myst Island, from the archive extracted
//! from the real source disc, lowered with state, compiled and played by `ld-vm`: the
//! safe is opened at its combination, a match from it lights the pilot, the boiler's
//! valve raises the tree a position per press of its picture, the alcove is entered at
//! the island's level and taken down to the chamber under the tree and its book room,
//! where the book to Channelwood is, the valve there brings it back up, and the pressure
//! release takes it down from the top to the island; and in every state play reaches
//! around the cabin and the tree from the opened safe, the alcove is entered only with
//! the pilot lit and at the levels the game allows, save codes keep the pilot, the tree
//! moves as time moves it in the game, and every position is reached. The keys are
//! found by walking and by the buttons' hotspots, not written down. The archive is not
//! in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_tree -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};
use ld_vm::Key;

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The match, the tree, the pilot and the gas valve.
const MATCH: u32 = 70;
const TREE: u32 = 72;
const PILOT: u32 = 98;
const VALVE: u32 = 1118;
/// The rows of the fireplace's grid.
const FIREPLACE_GRID: [u32; 6] = [1101, 1102, 1103, 1104, 1105, 1106];

const MATCH_HELD: u16 = 0;
const MATCH_LIT: u16 = 1;
const NO_MATCH: u16 = 2;
const VALVE_OPEN: u16 = 25;
const BALANCED: u16 = 12;
const TREE_TOP: u16 = 12;
/// The tree with its alcove at the island's level, where the release stops it.
const ISLAND: u16 = 4;

/// The cards: the matches in the safe, the boiler, the tree from the island,
/// the alcove, the view from it up high, the chamber under the tree, the valve there,
/// the book room and the book to Channelwood in it, and the way out of the alcove onto
/// the island.
const MATCHES: SceneId = SceneId(4103);
const BOILER: SceneId = SceneId(4098);
const TREE_OUTSIDE: SceneId = SceneId(4601);
const ALCOVE: SceneId = SceneId(4630);
const LOOKOUT: SceneId = SceneId(4632);
const CHAMBER: SceneId = SceneId(4641);
const BASEMENT: SceneId = SceneId(4642);
const BOOK_ROOM: SceneId = SceneId(4647);
const BOOK: SceneId = SceneId(4649);
const ISLAND_SIDE: SceneId = SceneId(4628);

/// The hotspots: the side of the matchbox and the match; the pilot
/// and the boiler's wheels; the way into the alcove and the tree's picture from the
/// island; the release, the lookout, the way out and the tree's picture in the alcove;
/// the basement's wheels, way into the alcove and tree's picture.
const STRIKE: u32 = 2;
const TAKE_MATCH: u32 = 4;
const PILOT_HOTSPOT: u32 = 2;
const SHUT_WHEEL: u32 = 3;
const OPEN_WHEEL: u32 = 4;
const INTO_ALCOVE: u32 = 0;
const TREE_PICTURE: u32 = 4;
const RELEASE: u32 = 0;
const TO_LOOKOUT: u32 = 1;
const WAY_OUT: u32 = 2;
const ALCOVE_TREE: u32 = 3;
const BASEMENT_SHUT_WHEEL: u32 = 1;
const BASEMENT_OPEN_WHEEL: u32 = 2;
const BASEMENT_INTO_ALCOVE: u32 = 3;
const BASEMENT_TREE: u32 = 7;

/// Myst Island lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    // Some scenes have more menus than a titleset holds, and the clock tower's gears
    // clips that could take more bytes than its menus hold, until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some(Player::new(lowering.disc, &limits))
}

/// Where the tree goes in the game as time passes, from `tree` with `pressure`, no
/// lower than `floor`.
fn moved(pressure: u16, tree: u16, floor: u16) -> u16 {
    if pressure > BALANCED && tree < TREE_TOP {
        tree + 1
    } else if pressure < BALANCED && tree > floor {
        tree - 1
    } else {
        tree
    }
}

impl Player {
    fn tree(&self) -> u16 {
        self.value(TREE)
    }

    /// Opens the safe, takes a match from it, strikes it and lights the pilot with it.
    fn light_pilot(&mut self) {
        // The walk sets the safe's dials; it leaves the fireplace's grid, whose patterns
        // are too many to walk through.
        assert!(self.try_walk_keeping(MATCHES, &FIREPLACE_GRID));
        self.use_hotspot(TAKE_MATCH);
        assert_eq!(self.value(MATCH), MATCH_HELD);
        self.use_hotspot(STRIKE);
        assert_eq!(self.value(MATCH), MATCH_LIT);
        self.walk_to(BOILER);
        self.use_hotspot(PILOT_HOTSPOT);
        assert_eq!((self.value(PILOT), self.value(MATCH)), (1, NO_MATCH));
    }

    /// Turns the valve with the wheels of the card shown until it is at `value`.
    fn set_valve(&mut self, shut: u32, open: u32, value: u16) {
        while self.value(VALVE) < value {
            self.use_hotspot(open);
        }
        while self.value(VALVE) > value {
            self.use_hotspot(shut);
        }
    }

    /// Presses the tree's picture until the tree is at `position`.
    fn wait_for(&mut self, picture: u32, position: u16) {
        for _ in 0..=TREE_TOP {
            if self.tree() == position {
                return;
            }
            self.use_hotspot(picture);
        }
        panic!("the tree never comes to {position}");
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_tree_takes_the_player_to_the_book_room_and_back() {
    let Some(mut p) = player() else {
        return;
    };
    // A save code keeps the pilot, which keeps the way to Channelwood open.
    assert!(
        p.disc
            .variables
            .iter()
            .any(|v| v.id == ld_ir::VariableId(PILOT) && v.life == ld_ir::Life::Progress)
    );
    p.walk_to(TREE_OUTSIDE);
    assert!(!p.works(INTO_ALCOVE), "the tree is at the bottom");
    assert!(!p.works(TREE_PICTURE), "and stays there");
    p.light_pilot();
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, VALVE_OPEN);
    println!("pilot lit, valve open: {} keys", p.keys.len());
    p.walk_to(TREE_OUTSIDE);
    p.wait_for(TREE_PICTURE, ISLAND);
    // Back in the cabin the valve is turned down; the tree waits at the island.
    p.walk_to(BOILER);
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, BALANCED - 1);
    p.walk_to(TREE_OUTSIDE);
    assert_eq!(p.tree(), ISLAND);
    p.use_hotspot(INTO_ALCOVE);
    assert_eq!(p.scene(), ALCOVE);
    p.wait_for(ALCOVE_TREE, 0);
    p.use_hotspot(WAY_OUT);
    assert_eq!(p.scene(), CHAMBER);
    p.walk_to(BOOK_ROOM);
    p.walk_to(BOOK);
    println!("from the safe to Channelwood's book: {} keys", p.keys.len());
    // The valve under the tree brings it back up to the island.
    p.walk_to(BASEMENT);
    p.set_valve(BASEMENT_SHUT_WHEEL, BASEMENT_OPEN_WHEEL, VALVE_OPEN);
    p.use_hotspot(BASEMENT_INTO_ALCOVE);
    p.wait_for(ALCOVE_TREE, ISLAND);
    p.use_hotspot(WAY_OUT);
    assert_eq!(p.scene(), ISLAND_SIDE);
    // Up to the top, and down again with the release.
    p.walk_to(TREE_OUTSIDE);
    p.use_hotspot(INTO_ALCOVE);
    p.wait_for(ALCOVE_TREE, TREE_TOP);
    p.use_hotspot(TO_LOOKOUT);
    assert_eq!(p.scene(), LOOKOUT);
    p.walk_to(ALCOVE);
    while p.try_work(RELEASE) {}
    assert_eq!(p.tree(), ISLAND);
    p.use_hotspot(WAY_OUT);
    assert_eq!(p.scene(), ISLAND_SIDE);
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_alcove_needs_the_pilot_and_every_position_is_reached() {
    let Some(mut p) = player() else {
        return;
    };
    // From the opened safe: the cabin, the walk to the tree, and the tree's cards.
    p.walk_to(MATCHES);
    let around = |s: SceneId| {
        let id = s.0;
        (4097..=4103).contains(&id) || (4184..=4200).contains(&id) || (4560..=4660).contains(&id)
    };
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let (mut positions, mut in_alcove, mut lookout) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let (mut entered, mut moves) = (0, 0);
    while let Some(state) = queue.pop_front() {
        let here = p.scene_in(&state);
        let tree = p.value_in(&state, TREE);
        let pilot = p.value_in(&state, PILOT);
        positions.insert(tree);
        if here == ALCOVE {
            assert_eq!(pilot, 1);
            in_alcove.insert(tree);
        }
        if here == LOOKOUT {
            lookout.insert(tree);
        }
        for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
            let next = vm.press(state, key).unwrap();
            let there = p.scene_in(&next);
            if there == ALCOVE && (here == TREE_OUTSIDE || here == BASEMENT) {
                assert_eq!(tree, if here == BASEMENT { 0 } else { ISLAND });
                entered += 1;
            }
            if p.value_in(&next, PILOT) > pilot {
                assert_eq!(p.value_in(&state, MATCH), MATCH_LIT);
            }
            let after = p.value_in(&next, TREE);
            if after != tree {
                let menu = p.program.menu(state.menu).unwrap();
                let hotspot = menu.button(state.button).unwrap().source.0 % ld_myst::BUTTON_ID_STEP;
                let picture = match here {
                    ALCOVE => ALCOVE_TREE,
                    BASEMENT => BASEMENT_TREE,
                    _ => u32::MAX,
                };
                let to = if here == ALCOVE && hotspot == RELEASE {
                    moved(0, tree, ISLAND)
                } else {
                    let pressure = if pilot == 1 {
                        p.value_in(&state, VALVE)
                    } else {
                        0
                    };
                    moved(pressure, tree, 0)
                };
                assert_eq!(after, to, "{here} hotspot {hotspot}");
                assert!(picture == u32::MAX || hotspot == picture || hotspot == RELEASE);
                moves += 1;
            }
            if around(there) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    println!(
        "{} states around the cabin and the tree, {entered} ways into the alcove, {moves} moves of the tree",
        seen.len()
    );
    let all: BTreeSet<u16> = (0..=TREE_TOP).collect();
    assert_eq!(positions, all);
    assert_eq!(in_alcove, all);
    assert_eq!(lookout, (6..=TREE_TOP).collect());
    assert!(entered > 0);
}
