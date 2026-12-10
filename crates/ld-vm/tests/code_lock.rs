//! Mechanical's code lock on a synthetic stack shaped like the age, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: each wheel turns a symbol per press and shows its close-up, which
//! draws only that wheel; the lock's button opens the staircase only at the engine's
//! answer, going to the staircase, and at any other goes back to the lock's card; once
//! the staircase is open, the button shuts it again; and in every state play reaches on
//! the lock's cards with the staircase shut, every symbol of every wheel is shown on its
//! close-up, every combination is set, and the staircase opens only at the answer.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::Key;

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const PLAY_SOUND: u16 = 24;
const CHANGE_CARD: u16 = 34;

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

// Catalogue numbers of Mechanical: the staircase open, the lock's result (computed by
// the engine from the staircase and the wheels) and the wheels, left to right.
const STAIRCASE: u16 = 4;
const RESULT: u16 = 15;
const WHEELS: [u16; 4] = [16, 17, 18, 19];

/// The symbols the engine opens the staircase at, left to right.
const ANSWER: [u16; 4] = [2, 8, 5, 1];

/// The cards, numbered as in Mechanical: the way to the lock, the lock, the staircase
/// seen from above and the room at its foot; and the close-ups of the wheels, left to
/// right, which the lowering adds.
const LANDING: u16 = 6245;
const LOCK: u16 = 6267;
const STAIRS: u16 = 6264;
const BOOK_ROOM: u16 = 6257;
const CLOSE_UPS: [u32; 4] = [62671, 62672, 62673, 62674];

/// The hotspots of the lock: the wheels, left to right, and the button.
const WHEEL_HOTSPOTS: [u32; 4] = [0, 1, 2, 3];
const BUTTON: u32 = 4;

/// The images of the wheels' symbols, ten per wheel, and of the staircase.
const SYMBOL_IMAGES: u16 = 1000;
const STAIRCASE_IMAGES: u16 = 1100;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 40 * n, 100, 50 + 40 * n, 200]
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
/// - 6245, the landing: to the lock, and to the staircase.
/// - 6267, the lock: the four wheels, each a sound and a toggle of its variable (which
///   the game turns a symbol on); the button, a switch on the lock's result: already
///   open, the staircase shut (var 4 toggled); right, the staircase opened and shown
///   (var 4 toggled, to 6264); wrong, a sound; back to the landing; and the wheels'
///   symbols (vars 16 to 19).
/// - 6264, the staircase: back to the landing; down to the room while it is open; and
///   the staircase drawn open or shut.
/// - 6257, the room at the foot of the staircase: back up.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for id in (SYMBOL_IMAGES..SYMBOL_IMAGES + 40).chain(STAIRCASE_IMAGES..STAIRCASE_IMAGES + 2) {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder| {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, 0, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
    };
    card(
        LANDING,
        HotspotListBuilder::new()
            .go_to(0, rect(0), LOCK)
            .go_to(0, rect(1), STAIRS),
    );
    let mut lock = HotspotListBuilder::new();
    for (n, wheel) in WHEELS.into_iter().enumerate() {
        let at = i16::try_from(n).unwrap();
        lock = lock.hotspot(
            5,
            ENABLED,
            rect(at),
            0,
            &script(&[(PLAY_SOUND, 0, &[6267]), (TOGGLE_VARIABLE, wheel, &[])]),
        );
    }
    lock = lock
        .hotspot(
            7,
            ENABLED,
            rect(4),
            0,
            &SwitchPayload::new(RESULT)
                .sub(5, &script(&[(TOGGLE_VARIABLE, STAIRCASE, &[])]))
                .sub(
                    5,
                    &script(&[
                        (TOGGLE_VARIABLE, STAIRCASE, &[]),
                        (CHANGE_CARD, 0, &[STAIRS, 0]),
                    ]),
                )
                .sub(5, &script(&[(PLAY_SOUND, 0, &[6267])]))
                .words(),
        )
        .go_to(0, rect(5), LANDING);
    for (n, wheel) in WHEELS.into_iter().enumerate() {
        let first = SYMBOL_IMAGES + 10 * u16::try_from(n).unwrap();
        let at = i16::try_from(n).unwrap() + 6;
        lock = lock.hotspot(
            8,
            DRAWS_IMAGES,
            rect(at),
            0,
            &image_switch(wheel, first, 10),
        );
    }
    card(LOCK, lock);
    card(
        STAIRS,
        HotspotListBuilder::new()
            .go_to(0, rect(0), LANDING)
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &SwitchPayload::new(STAIRCASE)
                    .sub(5, &[0])
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[BOOK_ROOM, 0])]))
                    .words(),
            )
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(2),
                0,
                &image_switch(STAIRCASE, STAIRCASE_IMAGES, 2),
            ),
    );
    card(
        BOOK_ROOM,
        HotspotListBuilder::new().go_to(0, rect(0), STAIRS),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, LANDING).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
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

    /// Turns each wheel to its symbol of `symbols`.
    fn set_wheels(&mut self, symbols: [u16; 4]) {
        for (place, symbol) in symbols.into_iter().enumerate() {
            while self.value(variable(WHEELS[place])) != symbol {
                self.use_hotspot(WHEEL_HOTSPOTS[place]);
                assert_eq!(self.scene(), SceneId(CLOSE_UPS[place]));
            }
        }
    }
}

#[test]
fn the_wheels_turn_and_show_their_close_ups() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    assert_eq!(p.wheels(), [0, 0, 0, 0]);
    // A wheel turns a symbol and shows its close-up, where it turns on; another wheel's
    // turns that one and shows its own.
    p.use_hotspot(WHEEL_HOTSPOTS[0]);
    assert_eq!(
        (p.scene(), p.wheels()),
        (SceneId(CLOSE_UPS[0]), [1, 0, 0, 0])
    );
    p.use_hotspot(WHEEL_HOTSPOTS[0]);
    assert_eq!(
        (p.scene(), p.wheels()),
        (SceneId(CLOSE_UPS[0]), [2, 0, 0, 0])
    );
    p.use_hotspot(WHEEL_HOTSPOTS[3]);
    assert_eq!(
        (p.scene(), p.wheels()),
        (SceneId(CLOSE_UPS[3]), [2, 0, 0, 1])
    );
    // Round from 9 to 0.
    for _ in 0..9 {
        p.use_hotspot(WHEEL_HOTSPOTS[3]);
    }
    assert_eq!(p.wheels(), [2, 0, 0, 0]);
    // Each card of the lock draws only its own wheel: a close-up has a look per symbol
    // of its wheel, the lock's card one.
    for (place, id) in CLOSE_UPS.into_iter().enumerate() {
        let close_up = p.disc.scene(SceneId(id)).unwrap();
        assert_eq!(close_up.variants.len(), 9, "wheel {place}");
    }
    assert!(p.disc.scene(scene(LOCK)).unwrap().variants.is_empty());
    // Leaving the lock sets the wheels back to their first symbol.
    p.walk_to(scene(LANDING));
    p.walk_to(scene(LOCK));
    assert_eq!(p.wheels(), [0, 0, 0, 0]);
    p.replays();
}

#[test]
fn the_button_opens_the_staircase_only_at_the_answer_and_shuts_it() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    // At any other symbols the button goes back to the lock's card.
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (scene(LOCK), 0));
    p.set_wheels([2, 8, 5, 2]);
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (scene(LOCK), 0));
    // At the answer it opens the staircase and shows it, from where play goes down.
    p.set_wheels(ANSWER);
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.staircase()), (scene(STAIRS), 1));
    p.walk_to(scene(BOOK_ROOM));
    // Pressed again, the button shuts the staircase, whatever the wheels show.
    p.walk_to(scene(LOCK));
    p.set_wheels([3, 8, 5, 1]);
    p.use_hotspot(BUTTON);
    assert_eq!(p.staircase(), 0);
    p.walk_to(scene(STAIRS));
    assert!(!p.shows(1), "the way down is shut");
    p.replays();
}

#[test]
fn every_symbol_is_shown_and_the_staircase_opens_only_at_the_answer() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    let lock: Vec<SceneId> = std::iter::once(scene(LOCK))
        .chain(CLOSE_UPS.map(SceneId))
        .collect();
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut shown: BTreeSet<(usize, u16)> = BTreeSet::new();
    let mut combinations = BTreeSet::new();
    let mut opened = 0;
    while let Some(state) = queue.pop_front() {
        let here = p.scene_in(&state);
        let wheels = WHEELS.map(|w| p.value_in(&state, variable(w)));
        if let Some(place) = CLOSE_UPS.iter().position(|&c| SceneId(c) == here) {
            shown.insert((place, wheels[place]));
        }
        combinations.insert(wheels);
        for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
            let next = vm.press(state, key).unwrap();
            if p.value_in(&next, variable(STAIRCASE)) == 1 {
                assert_eq!(wheels, ANSWER, "from {here}");
                assert_eq!(p.scene_in(&next), scene(STAIRS));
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
