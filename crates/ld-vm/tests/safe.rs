//! The cabin safe on a synthetic stack shaped like Myst Island's, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: each dial turns a digit per press and shows its close-up, which
//! draws only that dial; the handle opens the safe onto the matches only at the
//! engine's combination, and at any other goes back to the safe; the dials start again
//! at 0 each time the safe is entered from elsewhere; and in every state play reaches,
//! the matches are reached from the safe only at the combination, and every combination
//! can be set.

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
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::Key;

// Opcodes.
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: a dial of the safe, and the handle's mouse-down, drag and
// mouse-up.
const DIAL: u16 = 121;
const HANDLE: [u16; 3] = [122, 123, 124];

// Catalogue numbers of Myst Island: the safe's dials, left to right, and the match.
const DIALS: [u32; 3] = [67, 68, 69];
const MATCH: u32 = 70;
const MATCH_HELD: u16 = 0;

/// The combination the engine opens the safe at, left to right.
const COMBINATION: [u16; 3] = [7, 2, 4];

/// The cards, numbered as on Myst Island: the cabin's door, the safe and the matches
/// in it; and the close-ups of the dials, left to right, which the lowering adds.
const DOOR: u16 = 4099;
const SAFE: u16 = 4100;
const MATCHES: u16 = 4103;
const CLOSE_UPS: [u32; 3] = [41001, 41002, 41003];

/// The hotspots of the safe: the handle; the dials, right to left as on Myst Island;
/// the way back to the door. And the match on the matches' card.
const HANDLE_HOTSPOT: u32 = 0;
const DIAL_HOTSPOTS: [u32; 3] = [3, 2, 1];
const TAKE_MATCH: u32 = 1;

/// The images of the dials' digits, ten per dial.
const DIGIT_IMAGES: u16 = 1000;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// A control with the handlers that also plays frames (kind 12), as the handle is.
fn handle_control([down, drag, up]: [u16; 3]) -> Vec<u16> {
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

/// The stack, read as Myst Island:
///
/// - 4099, the cabin's door: to the safe.
/// - 4100, the safe: the handle, a control whose handlers are the handle's; the three
///   dials, right to left, each a script calling handler 121 with its variable word;
///   back to the door; and the dials' digits (vars 67 to 69).
/// - 4103, the matches: a match taken while none is held (var 70); back to the safe
///   and to the door.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for id in DIGIT_IMAGES..DIGIT_IMAGES + 30 {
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
    card(DOOR, HotspotListBuilder::new().go_to(0, rect(0), SAFE));
    let mut safe =
        HotspotListBuilder::new().hotspot(12, ENABLED, rect(0), 0, &handle_control(HANDLE));
    for (n, variable) in [69, 68, 67].into_iter().enumerate() {
        let at = i16::try_from(n).unwrap() + 1;
        safe = safe.hotspot(5, ENABLED, rect(at), 0, &script(&[(DIAL, variable, &[])]));
    }
    safe = safe.go_to(0, rect(4), DOOR);
    for (n, variable) in [67u16, 68, 69].into_iter().enumerate() {
        let first = DIGIT_IMAGES + 10 * u16::try_from(n).unwrap();
        let at = i16::try_from(n).unwrap() + 5;
        safe = safe.hotspot(
            8,
            DRAWS_IMAGES,
            rect(at),
            0,
            &image_switch(variable, first, 10),
        );
    }
    card(SAFE, safe);
    card(
        MATCHES,
        HotspotListBuilder::new()
            .go_to(0, rect(0), SAFE)
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &SwitchPayload::new(MATCH as u16)
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &script(&[(SET_VARIABLE, MATCH as u16, &[MATCH_HELD])]))
                    .words(),
            )
            .hotspot(
                5,
                ENABLED,
                rect(2),
                0,
                &script(&[(CHANGE_CARD, 0, &[DOOR, 0])]),
            ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, DOOR).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The safe's card and the close-ups of its dials.
fn safe_scenes() -> [SceneId; 4] {
    [
        scene(SAFE),
        SceneId(CLOSE_UPS[0]),
        SceneId(CLOSE_UPS[1]),
        SceneId(CLOSE_UPS[2]),
    ]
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
                assert_eq!(self.scene(), SceneId(CLOSE_UPS[place]));
            }
        }
    }
}

#[test]
fn the_dials_turn_and_show_their_close_ups() {
    let mut p = player();
    p.walk_to(scene(SAFE));
    assert_eq!(p.dials(), [0, 0, 0]);
    // A dial turns a digit and shows its close-up, where it turns on; another dial's
    // turns that one and shows its own.
    p.use_hotspot(DIAL_HOTSPOTS[0]);
    assert_eq!((p.scene(), p.dials()), (SceneId(CLOSE_UPS[0]), [1, 0, 0]));
    p.use_hotspot(DIAL_HOTSPOTS[0]);
    assert_eq!((p.scene(), p.dials()), (SceneId(CLOSE_UPS[0]), [2, 0, 0]));
    p.use_hotspot(DIAL_HOTSPOTS[2]);
    assert_eq!((p.scene(), p.dials()), (SceneId(CLOSE_UPS[2]), [2, 0, 1]));
    // Round from 9 to 0.
    for _ in 0..9 {
        p.use_hotspot(DIAL_HOTSPOTS[2]);
    }
    assert_eq!(p.dials(), [2, 0, 0]);
    // Each card of the safe draws only its own dial: a close-up has a look per digit
    // of its dial, the safe's card one.
    for (place, id) in CLOSE_UPS.into_iter().enumerate() {
        let close_up = p.disc.scene(SceneId(id)).unwrap();
        assert_eq!(close_up.variants.len(), 9, "dial {place}");
    }
    assert!(p.disc.scene(scene(SAFE)).unwrap().variants.is_empty());
    p.replays();
}

#[test]
fn the_handle_opens_the_safe_only_at_the_combination() {
    let mut p = player();
    p.walk_to(scene(SAFE));
    // At any other combination the handle goes back to the safe.
    p.use_hotspot(HANDLE_HOTSPOT);
    assert_eq!(p.scene(), scene(SAFE));
    p.set_dials([7, 2, 5]);
    p.use_hotspot(HANDLE_HOTSPOT);
    assert_eq!((p.scene(), p.dials()), (scene(SAFE), [7, 2, 5]));
    // Leaving the safe sets the dials back to 0.
    p.walk_to(scene(DOOR));
    p.walk_to(scene(SAFE));
    assert_eq!(p.dials(), [0, 0, 0]);
    // At the combination it opens onto the matches.
    p.set_dials(COMBINATION);
    p.use_hotspot(HANDLE_HOTSPOT);
    assert_eq!(p.scene(), scene(MATCHES));
    p.use_hotspot(TAKE_MATCH);
    assert_eq!(p.value(MATCH), MATCH_HELD);
    p.replays();
}

#[test]
fn the_matches_are_reached_only_at_the_combination() {
    let p = player();
    let vm = p.vm();
    let safe = safe_scenes();
    let mut combinations = BTreeSet::new();
    let mut opened = 0;
    for state in p.every_state() {
        let here = p.scene_in(&state);
        if !safe.contains(&here) {
            continue;
        }
        let dials = DIALS.map(|d| p.value_in(&state, d));
        combinations.insert(dials);
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) == scene(MATCHES) {
                assert_eq!(dials, COMBINATION, "from {here}");
                opened += 1;
            }
        }
    }
    assert_eq!(combinations.len(), 1000);
    assert!(opened > 0);
}
