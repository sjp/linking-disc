//! Mechanical's escape from the elevator at the top of the fortress on a synthetic
//! stack shaped like the age, lowered with state, compiled and played by `ld-vm` key by
//! key, each sequence then replayed as a script from first play: at the top of the
//! shaft the middle button starts the countdown, after which pressing it again stays in
//! the elevator and rides down to the middle of the shaft, and the doorway steps out,
//! the elevator leaving without the player, each with the floor and the countdown the
//! game leaves; having stepped out, play reaches the rotation room and calls the
//! elevator back up with its button; and in every state play reaches, the way to the
//! rotation room is open only with the elevator gone from the top.

mod common;

use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD: u16 = 34;

// Mechanical's age handlers: the countdown's start and the wait for it, the elevator's
// rides (a movie), and the rotation room's call button stopping the gears' movie.
const START: u16 = 122;
const WAIT: u16 = 126;
const RIDE: u16 = 121;
const STOP_GEARS: u16 = 124;

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

// Catalogue numbers of Mechanical: the elevator's floor, the countdown at the top, and
// the player in the car.
const FLOOR: u16 = 13;
const COUNTDOWN: u16 = 14;
const IN_CAR: u16 = 23;

/// The floors, and the countdown's values.
const BOTTOM: u16 = 0;
const MIDDLE: u16 = 1;
const TOP_FLOOR: u16 = 2;
const COUNTING: u16 = 1;
const RUN_OUT: u16 = 2;

/// The cards, numbered as in Mechanical: the car at the bottom, at the top of the shaft
/// and in its middle; outside the top, the way on with the elevator there or gone, the
/// elevator's door from outside, the landing and the rotation room.
const CAR: u16 = 6119;
const TOP: u16 = 6120;
const MIDDLE_CAR: u16 = 6327;
const OUTSIDE: u16 = 6150;
const WAY_ON: u16 = 6151;
const DOOR: u16 = 6154;
const LANDING: u16 = 6155;
const ROOM: u16 = 6156;

/// The hotspots, as in Mechanical: at the top, the doorway, the top, middle and bottom
/// buttons; the rotation room's call button.
const DOORWAY: u32 = 0;
const TOP_BUTTON: u32 = 1;
const MIDDLE_BUTTON: u32 = 2;
const DOWN: u32 = 3;
const CALL: u32 = 3;

const ENABLED: u16 = 2;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// A script that rides the elevator to `floor` and goes to `card`.
fn ride(floor: u16, card: u16) -> Vec<u16> {
    script(&[
        (RIDE, 0, &[0, 1770]),
        (SET_VARIABLE, FLOOR, &[floor]),
        (CHANGE_CARD, 0, &[card, 0]),
    ])
}

/// A switch on the countdown whose first branch is `idle` and whose others do nothing.
fn idle_only(idle: &[u16]) -> Vec<u16> {
    SwitchPayload::new(COUNTDOWN)
        .sub(5, idle)
        .sub(5, &[0])
        .sub(5, &[0])
        .words()
}

/// The stack, read as Mechanical:
///
/// - 6119, the car at the bottom: up to the top, and to the middle.
/// - 6120, the top: its `INIT` sets the countdown to 0; switches on the countdown: the
///   doorway out (6150) or, while counting, stepping out (var 23 toggled, 126, the
///   elevator to the middle, the countdown back to 0, to 6151); the top button, which
///   does nothing; the middle button, which starts the countdown (var 14 = 1, 122); the
///   bottom button, a ride down to the car.
/// - 6327, the car in the middle: up to the top, the middle button doing nothing, down
///   to the car.
/// - 6150, outside the top: by the floor, on to 6151 with the elevator in the middle,
///   to its door (6154) otherwise.
/// - 6151, the way on: to the landing and back out.
/// - 6154, the elevator's door: into it at the top, and back out.
/// - 6155, the landing: to the room and back.
/// - 6156, the room: back to the landing; the call button (124, the elevator to the
///   top, to 6154).
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    card(
        CAR,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &ride(TOP_FLOOR, TOP))
            .hotspot(5, ENABLED, rect(1), 0, &ride(MIDDLE, MIDDLE_CAR)),
        None,
    );
    let step_out = script(&[
        (TOGGLE_VARIABLE, IN_CAR, &[]),
        (WAIT, 0, &[]),
        (SET_VARIABLE, FLOOR, &[MIDDLE]),
        (SET_VARIABLE, COUNTDOWN, &[0]),
        (CHANGE_CARD, 0, &[WAY_ON, 0]),
    ]);
    card(
        TOP,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &SwitchPayload::new(COUNTDOWN)
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[OUTSIDE, 0])]))
                    .sub(5, &step_out)
                    .sub(5, &[0])
                    .words(),
            )
            .hotspot(7, ENABLED, rect(1), 0, &idle_only(&[0]))
            .hotspot(
                7,
                ENABLED,
                rect(2),
                0,
                &idle_only(&script(&[
                    (SET_VARIABLE, COUNTDOWN, &[COUNTING]),
                    (START, 0, &[]),
                ])),
            )
            .hotspot(7, ENABLED, rect(3), 0, &idle_only(&ride(BOTTOM, CAR))),
        Some(
            CardScriptBuilder::new()
                .entry(0, SET_VARIABLE, COUNTDOWN, &[0], None)
                .build(),
        ),
    );
    card(
        MIDDLE_CAR,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &ride(TOP_FLOOR, TOP))
            .hotspot(5, ENABLED, rect(1), 0, &script(&[(RIDE, 0, &[0, 1])]))
            .hotspot(5, ENABLED, rect(2), 0, &ride(BOTTOM, CAR)),
        None,
    );
    let by_floor = SwitchPayload::new(FLOOR)
        .sub(5, &script(&[(CHANGE_CARD, 0, &[DOOR, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[WAY_ON, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[DOOR, 0])]))
        .words();
    card(
        OUTSIDE,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), 0, &by_floor)
            .hotspot(7, ENABLED, rect(1), 0, &by_floor),
        None,
    );
    card(
        WAY_ON,
        HotspotListBuilder::new()
            .go_to(0, rect(0), LANDING)
            .go_to(0, rect(1), OUTSIDE),
        None,
    );
    card(
        DOOR,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(CHANGE_CARD, 0, &[TOP, 0])]),
            )
            .go_to(0, rect(1), OUTSIDE),
        None,
    );
    card(
        LANDING,
        HotspotListBuilder::new()
            .go_to(0, rect(0), ROOM)
            .go_to(0, rect(1), WAY_ON),
        None,
    );
    card(
        ROOM,
        HotspotListBuilder::new()
            .go_to(0, rect(0), LANDING)
            .go_to(0, rect(1), LANDING)
            .go_to(0, rect(2), LANDING)
            .hotspot(
                5,
                ENABLED,
                rect(3),
                0,
                &script(&[
                    (STOP_GEARS, 0, &[]),
                    (SET_VARIABLE, FLOOR, &[TOP_FLOOR]),
                    (CHANGE_CARD, 0, &[DOOR, 0]),
                ]),
            ),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, CAR).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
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

    /// Goes up to the top and presses the middle button: the countdown starts.
    fn start_the_countdown(&mut self) {
        self.walk_to(scene(TOP));
        assert_eq!((self.floor(), self.countdown()), (TOP_FLOOR, 0));
        assert!(!self.shows(TOP_BUTTON));
        self.use_hotspot(MIDDLE_BUTTON);
        assert_eq!((self.scene(), self.countdown()), (scene(TOP), COUNTING));
        // The player in the car, which nothing reads, is kept nowhere.
        assert!(
            self.disc
                .variable(ld_ir::VariableId(AGE | u32::from(IN_CAR)))
                .is_none()
        );
        // The choice: stay, with the middle button again, or step out of the doorway;
        // the bottom button does nothing while the countdown runs.
        assert!(self.shows(MIDDLE_BUTTON) && self.shows(DOORWAY));
        assert!(!self.shows(DOWN));
    }
}

#[test]
fn staying_rides_down_to_the_middle() {
    let mut p = player();
    p.start_the_countdown();
    p.use_hotspot(MIDDLE_BUTTON);
    assert_eq!(p.scene(), scene(MIDDLE_CAR));
    assert_eq!((p.floor(), p.countdown()), (MIDDLE, RUN_OUT));
    // Back up, the countdown starts again from 0.
    p.walk_to(scene(TOP));
    assert_eq!((p.floor(), p.countdown()), (TOP_FLOOR, 0));
    p.replays();
}

#[test]
fn stepping_out_leaves_the_elevator_gone_and_opens_the_rotation_room() {
    let mut p = player();
    p.start_the_countdown();
    p.use_hotspot(DOORWAY);
    assert_eq!(p.scene(), scene(WAY_ON));
    assert_eq!((p.floor(), p.countdown()), (MIDDLE, 0));
    p.walk_to(scene(ROOM));
    // The call button brings the elevator back up, and the way on is shut again.
    p.use_hotspot(CALL);
    assert_eq!((p.scene(), p.floor()), (scene(DOOR), TOP_FLOOR));
    p.walk_to(scene(OUTSIDE));
    assert!(!p.try_walk_keeping(scene(WAY_ON), &[AGE | u32::from(FLOOR)]));
    p.walk_to(scene(TOP));
    assert_eq!(p.countdown(), 0);
    p.replays();
}

#[test]
fn the_rotation_room_is_reached_only_with_the_elevator_gone() {
    let p = player();
    let mut outcomes = (false, false);
    for state in p.every_state() {
        let floor = p.value_in(&state, AGE | u32::from(FLOOR));
        let countdown = p.value_in(&state, AGE | u32::from(COUNTDOWN));
        match p.scene_in(&state) {
            s if s == scene(TOP) => assert_ne!(countdown, RUN_OUT),
            s if s == scene(WAY_ON) => {
                assert_eq!(floor, MIDDLE);
                outcomes.0 = true;
            }
            s if s == scene(MIDDLE_CAR) && countdown == RUN_OUT => outcomes.1 = true,
            _ => {}
        }
    }
    assert_eq!(outcomes, (true, true));
}
