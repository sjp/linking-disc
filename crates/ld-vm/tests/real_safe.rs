//! The cabin safe of Myst Island, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: the dials turn a digit per press
//! and show their close-ups, the handle goes back to the safe at a wrong combination and
//! opens it onto the matches at the engine's, a match is taken, and the dials start
//! again at 0 once the safe is left; and in every state play reaches on the safe's
//! cards, every combination can be set and the matches are reached only at the
//! engine's. The keys are found by walking and by the buttons' hotspots, not written
//! down. The archive is not in the repository, so the test is ignored by default; run
//! it with `cargo test -p ld-vm --test real_safe -- --ignored --nocapture`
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

/// The safe's dials, left to right, and the match.
const DIALS: [u32; 3] = [67, 68, 69];
const MATCH: u32 = 70;
const MATCH_HELD: u16 = 0;

/// The combination the engine opens the safe at, left to right.
const COMBINATION: [u16; 3] = [7, 2, 4];

/// The cards: the cabin's door, the safe, the close-ups of its dials (left to right)
/// that the lowering adds, and the matches.
const DOOR: SceneId = SceneId(4099);
const SAFE: SceneId = SceneId(4100);
const CLOSE_UPS: [SceneId; 3] = [SceneId(41001), SceneId(41002), SceneId(41003)];
const MATCHES: SceneId = SceneId(4103);

/// The hotspots: the safe's handle and its dials, left to right; the match.
const HANDLE: u32 = 0;
const DIAL_HOTSPOTS: [u32; 3] = [3, 2, 1];
const TAKE_MATCH: u32 = 4;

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

impl Player {
    fn dials(&self) -> [u16; 3] {
        DIALS.map(|d| self.value(d))
    }

    /// Turns each dial to its digit of `combination`.
    fn set_dials(&mut self, combination: [u16; 3]) {
        for (place, digit) in combination.into_iter().enumerate() {
            while self.value(DIALS[place]) != digit {
                self.use_hotspot(DIAL_HOTSPOTS[place]);
                assert_eq!(self.scene(), CLOSE_UPS[place]);
            }
        }
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_safe_opens_at_the_combination_onto_the_matches() {
    let Some(mut p) = player() else {
        return;
    };
    // Each card of the safe draws only its own dial, besides the handle, up or down:
    // a look per digit of its dial and position of the handle on a close-up, one per
    // position of the handle on the safe's card.
    for close_up in CLOSE_UPS {
        assert_eq!(p.disc.scene(close_up).unwrap().variants.len() + 1, 20);
    }
    assert_eq!(p.disc.scene(SAFE).unwrap().variants.len() + 1, 2);
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| m.scene == SAFE || CLOSE_UPS.contains(&m.scene))
        .count();
    println!("{menus} menus for the safe and its close-ups");
    p.walk_to(SAFE);
    assert_eq!(p.dials(), [0, 0, 0]);
    p.use_hotspot(HANDLE);
    assert_eq!(p.scene(), SAFE, "a wrong combination");
    p.set_dials([7, 2, 3]);
    p.use_hotspot(HANDLE);
    assert_eq!((p.scene(), p.dials()), (SAFE, [7, 2, 3]));
    p.walk_to(DOOR);
    p.walk_to(SAFE);
    assert_eq!(p.dials(), [0, 0, 0], "the dials start again");
    p.set_dials(COMBINATION);
    p.use_hotspot(HANDLE);
    assert_eq!(p.scene(), MATCHES);
    p.use_hotspot(TAKE_MATCH);
    assert_eq!(p.value(MATCH), MATCH_HELD);
    println!("to a match: {} keys", p.keys.len());
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_combination_is_set_and_only_one_opens() {
    let Some(mut p) = player() else {
        return;
    };
    p.walk_to(SAFE);
    let safe: Vec<SceneId> = std::iter::once(SAFE).chain(CLOSE_UPS).collect();
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut combinations = BTreeSet::new();
    let mut opened = 0;
    while let Some(state) = queue.pop_front() {
        let here = p.scene_in(&state);
        let dials = DIALS.map(|d| p.value_in(&state, d));
        combinations.insert(dials);
        for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
            let next = vm.press(state, key).unwrap();
            let there = p.scene_in(&next);
            if there == MATCHES {
                assert_eq!(dials, COMBINATION, "from {here}");
                opened += 1;
            }
            if safe.contains(&there) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    println!("{} states on the safe's cards", seen.len());
    assert_eq!(combinations.len(), 1000);
    assert!(opened > 0);
}
