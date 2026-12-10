//! Mechanical's elevator rotation, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: the elevator room's lever turns
//! the elevator through each of its ten steps and round again, and the elevator's door,
//! seen from the walkway, is open, and the elevator can be stepped into, at exactly the
//! step the engine opens it at. The keys are found by walking and by the buttons'
//! hotspots, not written down. The archive is not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-vm --test real_elevator -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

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

/// The elevator's rotation, and its steps.
const ROTATION: u16 = 11;
const STEPS: u16 = 10;

/// The elevator room, and its lever.
const ROOM: u16 = 6180;
const LEVER: u32 = 1;
/// The elevator's door from the walkway, the hotspot that steps into it, and the
/// elevator's car.
const DOOR: u16 = 6172;
const STEP_IN: u32 = 0;
const CAR: u16 = 6119;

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

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn rotation(&self) -> u16 {
        self.value(AGE | u32::from(ROTATION))
    }

    /// Walks to the card without turning the elevator.
    fn walk_keeping_rotation(&mut self, card: u16) {
        let keep = [AGE | u32::from(ROTATION)];
        assert!(
            self.try_walk_keeping(scene(card), &keep),
            "{} cannot walk to {card} at step {}",
            self.scene(),
            self.rotation()
        );
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_lever_turns_the_elevator_through_every_step() {
    let Some(mut p) = player() else { return };
    p.walk_to(scene(ROOM));
    assert_eq!(p.rotation(), 0);
    let mut menus = std::collections::BTreeSet::new();
    for step in 1..=STEPS {
        menus.insert(p.state.menu);
        p.use_hotspot(LEVER);
        assert_eq!((p.scene(), p.rotation()), (scene(ROOM), step % STEPS));
    }
    // Each step shows the room's picture of it.
    assert_eq!(menus.len(), usize::from(STEPS));
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_door_opens_at_one_step_only() {
    let Some(mut p) = player() else { return };
    let mut open = Vec::new();
    for step in 0..STEPS {
        p.walk_keeping_rotation(DOOR);
        assert_eq!(p.rotation(), step);
        if p.shows(STEP_IN) {
            open.push(step);
        }
        p.walk_keeping_rotation(ROOM);
        p.use_hotspot(LEVER);
    }
    assert_eq!(open.len(), 1, "{open:?}");
    // Back at the step the door opens at, the elevator is stepped into.
    while p.rotation() != open[0] {
        p.use_hotspot(LEVER);
    }
    p.walk_keeping_rotation(DOOR);
    p.use_hotspot(STEP_IN);
    assert_eq!(p.scene(), scene(CAR));
    println!("the door opens at step {}", open[0]);
    p.replays();
}
