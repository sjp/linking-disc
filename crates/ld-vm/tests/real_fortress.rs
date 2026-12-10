//! Mechanical's fortress rotation, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: the rotation room's speed lever
//! turns the fortress through each of its four directions and round again, its brake
//! and the simulator's levers do nothing, the stairs out of the fortress lead to the
//! island the direction faces, and from each island play goes back up and turns the
//! fortress to every direction; a doorway shows the big cog at one direction only. The
//! keys are found by walking and riding and by the buttons' hotspots, not written down.
//! The archive is not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_fortress -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::BTreeSet;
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

/// The fortress's direction, and its directions.
const DIRECTION: u16 = 5;
const DIRECTIONS: u16 = 4;
/// The elevator's rotation, which takes play up to the rotation room.
const ROTATION: u16 = 11;
/// The code lock's shapes, which play has no need to turn on the way.
const SHAPES: [u16; 4] = [16, 17, 18, 19];

/// The rotation room, its speed lever and its brake.
const ROOM: u16 = 6156;
const SPEED_LEVER: u32 = 1;
const BRAKE: u32 = 2;
/// The elevator room and its lever, which turns the elevator to the way up.
const ELEVATOR_ROOM: u16 = 6180;
const ELEVATOR_LEVER: u32 = 1;
/// The fortress by its stairs, and the hotspot down them.
const STAIRS: u16 = 6137;
const STAIRS_OUT: u32 = 0;
/// The foot of the stairs on each island, by direction.
const ISLANDS: [u16; 4] = [6146, 6144, 6145, 6147];
/// A doorway that shows the big cog by the direction.
const DOORWAY: u16 = 6126;
/// The simulator and its two levers.
const SIMULATOR: u16 = 6044;
const SIMULATOR_LEVERS: [u32; 2] = [2, 4];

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
    fn direction(&self) -> u16 {
        self.value(AGE | u32::from(DIRECTION))
    }

    /// Goes to the card, riding the elevator where the way passes it, without turning
    /// the fortress, the elevator or the code lock.
    fn try_go(&mut self, card: u16) -> bool {
        let keep: Vec<u32> = [DIRECTION, ROTATION]
            .into_iter()
            .chain(SHAPES)
            .map(|n| AGE | u32::from(n))
            .collect();
        self.try_ride_keeping(scene(card), &keep)
    }

    fn go(&mut self, card: u16) {
        assert!(
            self.try_go(card),
            "{} cannot go to {card} facing {}",
            self.scene(),
            self.direction()
        );
    }

    /// Goes up to the rotation room, turning the elevator to the way up if it does not
    /// face it.
    fn go_to_room(&mut self) {
        if self.try_go(ROOM) {
            return;
        }
        self.go(ELEVATOR_ROOM);
        for _ in 0..10 {
            self.use_hotspot(ELEVATOR_LEVER);
            if self.try_go(ROOM) {
                return;
            }
        }
        panic!("no step of the elevator leads up to the rotation room");
    }

    /// Goes up to the rotation room and turns the fortress until it faces `direction`.
    fn turn_to(&mut self, direction: u16) {
        self.go_to_room();
        while self.direction() != direction {
            self.use_hotspot(SPEED_LEVER);
        }
    }

    /// Goes down the fortress's stairs, to the island it faces.
    fn go_down_the_stairs(&mut self) {
        self.go(STAIRS);
        self.use_hotspot(STAIRS_OUT);
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_speed_lever_turns_the_fortress_through_every_direction() {
    let Some(mut p) = player() else { return };
    p.go_to_room();
    assert_eq!(p.direction(), 0);
    for step in 1..=DIRECTIONS {
        p.use_hotspot(SPEED_LEVER);
        assert_eq!((p.scene(), p.direction()), (scene(ROOM), step % DIRECTIONS));
    }
    assert!(!p.shows(BRAKE));
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_stairs_follow_the_direction_from_each_direction_to_each() {
    let Some(mut p) = player() else { return };
    for from in 0..DIRECTIONS {
        p.turn_to(from);
        p.go_down_the_stairs();
        assert_eq!(p.scene(), scene(ISLANDS[usize::from(from)]));
        for to in (0..DIRECTIONS).filter(|&to| to != from) {
            // From the island the fortress faces, back up, round to another, and down
            // to that one's island; then back again.
            p.turn_to(to);
            p.go_down_the_stairs();
            assert_eq!(p.scene(), scene(ISLANDS[usize::from(to)]));
            p.turn_to(from);
            p.go_down_the_stairs();
            assert_eq!(p.scene(), scene(ISLANDS[usize::from(from)]));
        }
    }
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_doorway_shows_the_big_cog_at_one_direction() {
    let Some(mut p) = player() else { return };
    let mut menus = Vec::new();
    for direction in 0..DIRECTIONS {
        p.turn_to(direction);
        p.go(DOORWAY);
        menus.push(p.state.menu);
    }
    // One look for the direction with the cog, one for the others.
    assert_eq!(menus.iter().collect::<BTreeSet<_>>().len(), 2);
    let cog: Vec<usize> = (0..menus.len())
        .filter(|&d| menus.iter().filter(|&&m| m == menus[d]).count() == 1)
        .collect();
    assert_eq!(cog.len(), 1, "{menus:?}");
    println!("the doorway shows the big cog facing direction {}", cog[0]);
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_simulator_keeps_nothing() {
    let Some(mut p) = player() else { return };
    p.go(SIMULATOR);
    for lever in SIMULATOR_LEVERS {
        assert!(!p.shows(lever), "lever {lever}");
    }
    assert_eq!(p.direction(), 0);
    p.replays();
}
