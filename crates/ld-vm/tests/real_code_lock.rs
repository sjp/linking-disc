//! Mechanical's code lock, from the archive extracted from the real source disc, lowered
//! with state, compiled and played by `ld-vm`: the wheels turn a symbol per press and
//! show their close-ups, the lock's button goes back to the lock's card at wrong symbols
//! and at the engine's answer opens the staircase and shows it, the wheels start again
//! at their first symbol once the lock is left, and the button pressed again shuts the
//! staircase; and in every state play reaches on the lock's cards with the staircase
//! shut, every symbol of every wheel is shown on its close-up, every combination is set,
//! and the staircase opens only at the answer. The keys are found by walking and by the
//! buttons' hotspots, not written down. The archive is not in the repository, so the
//! test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_code_lock -- --ignored --nocapture`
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

/// `mechan.dat` from the first extract stage output under `work/` that has one.
fn mechan_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/mechan.dat"))
        .find(|p| p.is_file())
}

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

/// The staircase open, and the lock's wheels, left to right.
const STAIRCASE: u16 = 4;
const WHEELS: [u16; 4] = [16, 17, 18, 19];

/// The symbols the engine opens the staircase at, left to right.
const ANSWER: [u16; 4] = [2, 8, 5, 1];

/// The lock, the close-ups of its wheels that the lowering adds, left to right, and the
/// staircase, which the lock's button shows as it opens.
const LOCK: SceneId = SceneId(6267);
const CLOSE_UPS: [SceneId; 4] = [
    SceneId(62671),
    SceneId(62672),
    SceneId(62673),
    SceneId(62674),
];
const STAIRS: SceneId = SceneId(6264);
/// The book back to Myst Island, at the foot of the staircase.
const MYST_BOOK: SceneId = SceneId(6262);

/// The lock's hotspots: the wheels, left to right, and the button.
const WHEEL_HOTSPOTS: [u32; 4] = [0, 1, 2, 3];
const BUTTON: u32 = 4;

/// Mechanical lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = mechan_archive() else {
        eprintln!("skipped: no extracted mechan.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("mechan").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
}

fn variable(number: u16) -> u32 {
    AGE | u32::from(number)
}

impl Player {
    fn wheels(&self) -> [u16; 4] {
        WHEELS.map(|w| self.value(variable(w)))
    }

    fn staircase(&self) -> u16 {
        self.value(variable(STAIRCASE))
    }

    /// Goes to the lock without turning its wheels or opening the staircase.
    fn go_to_lock(&mut self) {
        let keep: Vec<u32> = std::iter::once(STAIRCASE)
            .chain(WHEELS)
            .map(variable)
            .collect();
        assert!(
            self.try_ride_keeping(LOCK, &keep),
            "{} cannot go to the lock",
            self.scene()
        );
    }

    /// Turns each wheel to its symbol of `symbols`.
    fn set_wheels(&mut self, symbols: [u16; 4]) {
        for (place, symbol) in symbols.into_iter().enumerate() {
            while self.value(variable(WHEELS[place])) != symbol {
                self.use_hotspot(WHEEL_HOTSPOTS[place]);
                assert_eq!(self.scene(), CLOSE_UPS[place]);
            }
        }
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_lock_opens_the_staircase_at_the_answer_and_shuts_it() {
    let Some(mut p) = player() else { return };
    // Each card of the lock draws only its own wheel: a look per symbol on a close-up,
    // one on the lock's card.
    for close_up in CLOSE_UPS {
        assert_eq!(p.disc.scene(close_up).unwrap().variants.len() + 1, 10);
    }
    assert!(p.disc.scene(LOCK).unwrap().variants.is_empty());
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| m.scene == LOCK || CLOSE_UPS.contains(&m.scene))
        .count();
    println!("{menus} menus for the lock and its close-ups");
    p.go_to_lock();
    assert_eq!((p.wheels(), p.staircase()), ([0, 0, 0, 0], 0));
    let keep: Vec<u32> = std::iter::once(STAIRCASE)
        .chain(WHEELS)
        .map(variable)
        .collect();
    assert!(
        !p.try_ride_keeping(MYST_BOOK, &keep),
        "the staircase is shut"
    );
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (LOCK, 0), "wrong symbols");
    p.set_wheels([2, 8, 5, 0]);
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (LOCK, 0), "wrong symbols");
    p.set_wheels(ANSWER);
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (STAIRS, 1));
    println!("to the staircase: {} keys", p.keys.len());
    assert!(p.try_ride_keeping(MYST_BOOK, &keep), "down the staircase");
    p.go_to_lock();
    assert_eq!(p.wheels(), [0, 0, 0, 0], "the wheels start again");
    p.use_hotspot(BUTTON);
    assert_eq!(p.staircase(), 0, "the button shuts the staircase again");
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_symbol_is_shown_and_only_the_answer_opens() {
    let Some(mut p) = player() else { return };
    p.go_to_lock();
    let lock: Vec<SceneId> = std::iter::once(LOCK).chain(CLOSE_UPS).collect();
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut shown: BTreeSet<(usize, u16)> = BTreeSet::new();
    let mut combinations = BTreeSet::new();
    let mut opened = 0;
    while let Some(state) = queue.pop_front() {
        let here = p.scene_in(&state);
        let wheels = WHEELS.map(|w| p.value_in(&state, variable(w)));
        if let Some(place) = CLOSE_UPS.iter().position(|&c| c == here) {
            shown.insert((place, wheels[place]));
        }
        combinations.insert(wheels);
        for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
            let next = vm.press(state, key).unwrap();
            if p.value_in(&next, variable(STAIRCASE)) == 1 {
                assert_eq!(wheels, ANSWER, "from {here}");
                assert_eq!(p.scene_in(&next), STAIRS);
                opened += 1;
            }
            if lock.contains(&p.scene_in(&next)) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    println!("{} states on the lock's cards", seen.len());
    assert_eq!(
        shown.len(),
        40,
        "every symbol of every wheel on its close-up"
    );
    assert_eq!(combinations.len(), 10_000);
    assert!(opened > 0);
}
