//! Mechanical's escape from the elevator at the top of the fortress, from the archive
//! extracted from the real source disc, lowered with state, compiled and played by
//! `ld-vm`: at the top of the shaft the middle button starts the countdown, after which
//! pressing it again rides down to the middle of the shaft with the countdown run out,
//! and the doorway steps out with the elevator gone to the middle and the countdown
//! back at 0; having stepped out, play reaches the rotation room, whose call button
//! brings the elevator back up. The keys are found by walking and riding and by the
//! buttons' hotspots, not written down. The archive is not in the repository, so the
//! test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_escape -- --ignored --nocapture`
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

/// The elevator's floor and the countdown at the top, and their values.
const FLOOR: u16 = 13;
const COUNTDOWN: u16 = 14;
const MIDDLE: u16 = 1;
const TOP_FLOOR: u16 = 2;
const COUNTING: u16 = 1;
const RUN_OUT: u16 = 2;
/// The elevator's rotation, which takes play to the car.
const ROTATION: u16 = 11;
/// The code lock's shapes, which play has no need to turn on the way.
const SHAPES: [u16; 4] = [16, 17, 18, 19];

/// The elevator room and its lever, which turns the elevator to the walkway.
const ELEVATOR_ROOM: u16 = 6180;
const ELEVATOR_LEVER: u32 = 1;
/// The car at the top of the shaft, its doorway and its middle button; the car in the
/// middle of the shaft.
const TOP: u16 = 6120;
const DOORWAY: u32 = 0;
const MIDDLE_BUTTON: u32 = 2;
const MIDDLE_CAR: u16 = 6327;
/// Outside the top: the way on with the elevator gone, the rotation room and its call
/// button, and the elevator's door.
const WAY_ON: u16 = 6151;
const ROOM: u16 = 6156;
const CALL: u32 = 3;
const DOOR: u16 = 6154;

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
    fn floor(&self) -> u16 {
        self.value(AGE | u32::from(FLOOR))
    }

    fn countdown(&self) -> u16 {
        self.value(AGE | u32::from(COUNTDOWN))
    }

    /// Goes to the card, riding the elevator where the way passes it, without turning
    /// the elevator or the code lock, or starting the countdown.
    fn try_go(&mut self, card: u16) -> bool {
        let keep: Vec<u32> = [ROTATION, COUNTDOWN]
            .into_iter()
            .chain(SHAPES)
            .map(|n| AGE | u32::from(n))
            .collect();
        self.try_ride_keeping(scene(card), &keep)
    }

    fn go(&mut self, card: u16) {
        assert!(self.try_go(card), "{} cannot go to {card}", self.scene());
    }

    /// Goes up to the top of the shaft, turning the elevator to the walkway if it does
    /// not face it.
    fn go_to_top(&mut self) {
        if self.try_go(TOP) {
            return;
        }
        self.go(ELEVATOR_ROOM);
        for _ in 0..10 {
            self.use_hotspot(ELEVATOR_LEVER);
            if self.try_go(TOP) {
                return;
            }
        }
        panic!("no step of the elevator leads into it");
    }

    /// Goes up to the top and presses the middle button: the countdown starts, and the
    /// doorway and the middle button are the choice.
    fn start_the_countdown(&mut self) {
        self.go_to_top();
        assert_eq!((self.floor(), self.countdown()), (TOP_FLOOR, 0));
        self.use_hotspot(MIDDLE_BUTTON);
        assert_eq!((self.scene(), self.countdown()), (scene(TOP), COUNTING));
        assert!(self.shows(DOORWAY) && self.shows(MIDDLE_BUTTON));
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn staying_rides_down_to_the_middle() {
    let Some(mut p) = player() else { return };
    p.start_the_countdown();
    p.use_hotspot(MIDDLE_BUTTON);
    assert_eq!(p.scene(), scene(MIDDLE_CAR));
    assert_eq!((p.floor(), p.countdown()), (MIDDLE, RUN_OUT));
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn stepping_out_leaves_the_elevator_gone_and_opens_the_rotation_room() {
    let Some(mut p) = player() else { return };
    p.start_the_countdown();
    p.use_hotspot(DOORWAY);
    assert_eq!(p.scene(), scene(WAY_ON));
    assert_eq!((p.floor(), p.countdown()), (MIDDLE, 0));
    p.go(ROOM);
    p.use_hotspot(CALL);
    assert_eq!((p.scene(), p.floor()), (scene(DOOR), TOP_FLOOR));
    p.go(TOP);
    assert_eq!(p.countdown(), 0);
    p.replays();
}
