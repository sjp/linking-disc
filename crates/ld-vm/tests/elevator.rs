//! Mechanical's elevator rotation on a synthetic stack shaped like the age, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: the elevator room's lever turns the elevator one step of ten
//! per press, going round, with the room's picture of each step and the cog at rest;
//! the elevator's door, seen from the walkway, opens and lets the player into the car
//! only at the step the engine opens it at; at the top of the shaft, whose buttons are
//! read with the countdown of the escape, which nothing lowered starts, there is always
//! a way on; and in every state play reaches, every step is reached and the car only
//! at the door's step.

mod common;

use std::collections::BTreeSet;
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
use ld_vm::Key;

// Opcodes.
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD: u16 = 34;

// Mechanical's age handlers: the rotation lever's mouse-down, drag and mouse-up, and
// the elevator room's `INIT`; the escape's countdown and its wait at the top.
const LEVER: [u16; 3] = [106, 107, 108];
const ROOM_INIT: u16 = 204;
const COUNTDOWN: u16 = 122;
const WAIT: u16 = 126;

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

// Catalogue numbers of Mechanical: the elevator door open (computed from the
// rotation), the rotation, the cog, and the escape's countdown.
const DOOR_OPEN: u16 = 7;
const ROTATION: u16 = 11;
const COG: u16 = 12;
const COUNTDOWN_STATE: u16 = 14;

/// The step the engine opens the door at, and the steps.
const DOOR_STEP: u16 = 4;
const STEPS: u16 = 10;

/// The cards, numbered as in Mechanical: the walkway before the elevator room, the
/// room, the elevator's door, its car and the top of its shaft.
const WALKWAY: u16 = 6179;
const ROOM: u16 = 6180;
const DOOR: u16 = 6172;
const CAR: u16 = 6119;
const TOP: u16 = 6120;

/// The hotspots: the room's lever, the door's way into the car.
const LEVER_HOTSPOT: u32 = 1;
const STEP_IN: u32 = 0;

/// The images of the rotation's steps and the cog's positions.
const STEP_IMAGES: u16 = 1000;
const COG_IMAGES: u16 = 1100;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// A control with the handlers that also plays frames (kind 12), as the lever is.
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    let mut words = vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ];
    words.extend([0; 6]);
    words
}

/// An image switch on `variable` with one image per value from `first`.
fn image_switch(variable: u16, first: u16, values: u16) -> Vec<u16> {
    (first..first + values)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some(PART))
        })
        .words()
}

/// The stack, read as Mechanical:
///
/// - 6179, the walkway: to the room and to the door.
/// - 6180, the room: the step drawn (var 11); the lever, a control whose handlers are
///   the rotation lever's; back to the walkway; the cog drawn (var 12); its `INIT`
///   calls 204.
/// - 6172, the door: its picture by var 7; a switch on var 7 that steps into the car
///   when the door is open; back to the walkway.
/// - 6119, the car: back to the door, and up to the top.
/// - 6120, the top: by the countdown (var 14), out to the walkway or nothing; the
///   middle button, which starts the countdown (122); down to the car.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let pict = direct_pict(544, 333, &[9; 3 * 544 * 333]);
    archive = archive.resource(*b"PICT", 102, None, &pict);
    for id in (STEP_IMAGES..STEP_IMAGES + STEPS).chain(COG_IMAGES..COG_IMAGES + 6) {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        // The door shows whether it is open.
        let view = if id == DOOR {
            CardBuilder::new().conditional_image(DOOR_OPEN, &[101, 102])
        } else {
            CardBuilder::new().image(101)
        };
        let view = view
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
        WALKWAY,
        HotspotListBuilder::new()
            .go_to(0, rect(0), ROOM)
            .go_to(0, rect(1), DOOR),
        None,
    );
    card(
        ROOM,
        HotspotListBuilder::new()
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(0),
                0,
                &image_switch(ROTATION, STEP_IMAGES, STEPS),
            )
            .hotspot(12, ENABLED, rect(1), 0, &control(LEVER))
            .go_to(0, rect(2), WALKWAY)
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(3),
                0,
                &image_switch(COG, COG_IMAGES, 6),
            ),
        Some(
            CardScriptBuilder::new()
                .entry(0, ROOM_INIT, 0, &[ROOM], None)
                .build(),
        ),
    );
    card(
        DOOR,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &SwitchPayload::new(DOOR_OPEN)
                    .sub(5, &[0])
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[CAR, 0])]))
                    .words(),
            )
            .go_to(0, rect(1), WALKWAY),
        None,
    );
    card(
        CAR,
        HotspotListBuilder::new().go_to(0, rect(0), DOOR).hotspot(
            5,
            ENABLED,
            rect(1),
            0,
            &script(&[(CHANGE_CARD, 0, &[TOP, 0])]),
        ),
        None,
    );
    card(
        TOP,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &SwitchPayload::new(COUNTDOWN_STATE)
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[WALKWAY, 0])]))
                    .sub(5, &script(&[(WAIT, 0, &[])]))
                    .sub(5, &[0])
                    .words(),
            )
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &SwitchPayload::new(COUNTDOWN_STATE)
                    .sub(
                        5,
                        &script(&[(SET_VARIABLE, COUNTDOWN_STATE, &[1]), (COUNTDOWN, 0, &[])]),
                    )
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .words(),
            )
            .hotspot(
                7,
                ENABLED,
                rect(2),
                0,
                &SwitchPayload::new(COUNTDOWN_STATE)
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[CAR, 0])]))
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .words(),
            ),
        Some(
            CardScriptBuilder::new()
                .entry(0, SET_VARIABLE, COUNTDOWN_STATE, &[0], None)
                .build(),
        ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, WALKWAY).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn rotation(&self) -> u16 {
        self.value(AGE | u32::from(ROTATION))
    }
}

#[test]
fn the_lever_turns_the_elevator_a_step_at_a_time() {
    let mut p = player();
    p.walk_to(scene(ROOM));
    assert_eq!(p.rotation(), 0);
    for step in 1..=2 * STEPS {
        p.use_hotspot(LEVER_HOTSPOT);
        assert_eq!((p.scene(), p.rotation()), (scene(ROOM), step % STEPS));
    }
    // The room has a look per step, the cog drawn at rest in each.
    let room = p.disc.scene(scene(ROOM)).unwrap();
    assert_eq!(room.variants.len(), usize::from(STEPS) - 1);
    p.replays();
}

#[test]
fn the_door_opens_only_at_its_step() {
    let mut p = player();
    for step in 0..STEPS {
        p.walk_to(scene(DOOR));
        assert_eq!(p.rotation(), step);
        assert_eq!(p.shows(STEP_IN), step == DOOR_STEP, "{step}");
        p.walk_to(scene(ROOM));
        p.use_hotspot(LEVER_HOTSPOT);
    }
    while p.rotation() != DOOR_STEP {
        p.use_hotspot(LEVER_HOTSPOT);
    }
    p.walk_to(scene(DOOR));
    p.use_hotspot(STEP_IN);
    assert_eq!(p.scene(), scene(CAR));
    // Up to the top of the shaft and out, as the countdown has not started.
    p.walk_to(scene(TOP));
    p.walk_to(scene(WALKWAY));
    p.replays();
}

#[test]
fn every_step_is_reached_and_the_car_only_at_the_doors() {
    let p = player();
    let vm = p.vm();
    let mut steps = BTreeSet::new();
    let mut entered = 0;
    for state in p.every_state() {
        let step = p.value_in(&state, AGE | u32::from(ROTATION));
        steps.insert(step);
        if p.scene_in(&state) != scene(DOOR) {
            continue;
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) == scene(CAR) {
                assert_eq!(step, DOOR_STEP);
                entered += 1;
            }
        }
    }
    assert_eq!(steps.len(), usize::from(STEPS));
    assert!(entered > 0);
}
