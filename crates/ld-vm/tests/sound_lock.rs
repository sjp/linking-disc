//! Selenitic's sound lock on a synthetic stack shaped like the age, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: a slider's hotspot shows its close-up, where the upper half of its
//! track steps it a note up and the lower half a note down, stopping at the ends, with
//! a look per note; the lock's card and the other close-ups draw it at rest, and the
//! notes start again once play leaves the lock; and the lock's button shows the door
//! open only with every slider at the engine's note, and otherwise stays on its card.

mod common;

use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Button, Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

// Selenitic's age handlers: a slider's mouse-down, drag and mouse-up; the lock's
// button; the lock's entry.
const SLIDER: [u16; 3] = [113, 112, 114];
const BUTTON_HANDLER: u16 = 115;
const LOCK_INIT: u16 = 204;

// Catalogue numbers of Selenitic: the sliders, left to right, and the button's light.
const SLIDERS: [u16; 5] = [20, 21, 22, 23, 24];
const BUTTON_LIGHT: u16 = 28;

/// The notes the engine opens the door at, left to right, and the last note of a
/// slider's scale (the bottom of its track).
const ANSWER: [u16; 5] = [5, 9, 0, 6, 7];
const BOTTOM: u16 = 9;

/// The cards, numbered as in Selenitic: the door shut, the lock, the door open and the
/// room beyond; and the close-ups of the sliders, which the lowering adds.
const DOOR_SHUT: u16 = 1139;
const LOCK: u16 = 1147;
const DOOR_OPEN: u16 = 1140;
const BOOK_ROOM: u16 = 1034;
const CLOSE_UPS: [u32; 5] = [11471, 11472, 11473, 11474, 11475];

/// The lock's hotspots: the sliders are 0 to 4, the button 5 and the way back 6.
const BUTTON: u32 = 5;
const BACK: u32 = 6;

/// The images: the card, a slider's knob and its knob lit, and the button lit.
const CARD_IMAGE: u16 = 101;
const KNOB: u16 = 1289;
const KNOB_LIT: u16 = 1290;
const BUTTON_LIT: u16 = 1291;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const KNOB_RECT: [i16; 4] = [0, 0, 20, 13];

/// A slider as the lock's: a control (kind 10) on its variable, drawn by its knob,
/// moving down from height 84 to 203.
fn slider(variable: u16) -> Vec<u16> {
    let mut words = SwitchPayload::new(0xFFFF)
        .images(variable)
        .image(CARD_IMAGE, None)
        .image(KNOB, Some(KNOB_RECT))
        .image(KNOB_LIT, Some(KNOB_RECT))
        .words();
    let [down, drag, up] = SLIDER;
    words.extend([2, 0, 0, 84, 203, 0, 120, down, drag, up, 0, 0, 1, LOCK, 0]);
    words
}

/// The lock's button: a script calling the button's handler with the door's cards,
/// and its light.
fn button() -> Vec<u16> {
    SwitchPayload::new(0xFFFF)
        .sub(
            5,
            &script(&[(BUTTON_HANDLER, 0, &[DOOR_SHUT, DOOR_OPEN, DOOR_OPEN, 10, 0])]),
        )
        .images(BUTTON_LIGHT)
        .image(CARD_IMAGE, None)
        .image(BUTTON_LIT, Some([0, 0, 31, 30]))
        .words()
}

/// The stack, read as Selenitic:
///
/// - 1139, the door shut: to the lock.
/// - 1147, the lock: the five sliders (handlers 113, 112, 114, on vars 20 to 24), the
///   button (handler 115) and the way back; `INIT` 204.
/// - 1140, the door open: into the room.
/// - 1034, the room beyond: back to the door.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for (id, (w, h)) in [
        (KNOB, (20, 13)),
        (KNOB_LIT, (20, 13)),
        (BUTTON_LIT, (31, 30)),
    ] {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(w, h, &vec![shade; 3 * w as usize * h as usize]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(CARD_IMAGE)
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
        DOOR_SHUT,
        HotspotListBuilder::new().go_to(0, [200, 100, 300, 200], LOCK),
        None,
    );
    let mut lock = HotspotListBuilder::new();
    for (n, variable) in SLIDERS.into_iter().enumerate() {
        let left = 159 + 27 * i16::try_from(n).unwrap();
        lock = lock.hotspot(
            10,
            ENABLED | DRAWS_IMAGES,
            [left, 79, left + 20, 92],
            0,
            &slider(variable),
        );
    }
    lock = lock
        .hotspot(8, ENABLED, [331, 166, 362, 196], 0, &button())
        .go_to(1, [0, 0, 100, 332], DOOR_SHUT);
    card(
        LOCK,
        lock,
        Some(
            CardScriptBuilder::new()
                .entry(0, LOCK_INIT, 0, &[], None)
                .build(),
        ),
    );
    card(
        DOOR_OPEN,
        HotspotListBuilder::new().go_to(0, [200, 100, 300, 200], BOOK_ROOM),
        None,
    );
    card(
        BOOK_ROOM,
        HotspotListBuilder::new().go_to(0, [200, 100, 300, 200], DOOR_SHUT),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, DOOR_SHUT).unwrap();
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
    fn sliders(&self) -> [u16; 5] {
        SLIDERS.map(|s| self.value(variable(s)))
    }

    /// Steps slider `place` a note up or down on its close-up, showing it first.
    fn step(&mut self, place: usize, up: bool) {
        let close_up = SceneId(CLOSE_UPS[place]);
        let hotspot = u32::try_from(place).unwrap();
        if self.scene() != close_up {
            self.use_hotspot(hotspot);
            assert_eq!(self.scene(), close_up);
        }
        // The upper half of the track, from 78 to 209, steps up; the lower down.
        let half = |b: &Button| (b.rect.bottom <= 144) == up;
        assert!(self.try_use_where(|b| b.id.0 % BUTTON_ID_STEP == hotspot && half(b)));
        assert_eq!(self.scene(), close_up);
    }

    /// Steps each slider to its note in `notes`.
    fn set_sliders(&mut self, notes: [u16; 5]) {
        for (place, &note) in notes.iter().enumerate() {
            while self.value(variable(SLIDERS[place])) != note {
                let up = self.value(variable(SLIDERS[place])) > note;
                self.step(place, up);
            }
        }
    }

    /// Presses the lock's button; whether it shows the door open, else it stays on
    /// the card it is on.
    fn press_button(&mut self) -> bool {
        let here = self.scene();
        self.use_hotspot(BUTTON);
        if self.scene() == scene(DOOR_OPEN) {
            return true;
        }
        assert_eq!(self.scene(), here);
        false
    }
}

#[test]
fn a_slider_steps_on_its_close_up_and_is_forgotten_off_the_lock() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    assert_eq!(p.sliders(), [0; 5]);
    // A slider's hotspot shows its close-up without moving it.
    p.use_hotspot(2);
    assert_eq!(p.scene(), SceneId(CLOSE_UPS[2]));
    assert_eq!(p.sliders(), [0; 5]);
    // It stops at the top, and steps down and up.
    p.step(2, true);
    assert_eq!(p.value(variable(SLIDERS[2])), 0);
    p.step(2, false);
    p.step(2, false);
    p.step(2, true);
    assert_eq!(p.value(variable(SLIDERS[2])), 1);
    // Another slider's hotspot shows its own close-up; the first keeps its note.
    p.step(4, false);
    assert_eq!(p.sliders(), [0, 0, 1, 0, 1]);
    // It stops at the bottom.
    for _ in 0..12 {
        p.step(0, false);
    }
    assert_eq!(p.value(variable(SLIDERS[0])), BOTTOM);
    // The ways out of a close-up lead back to the lock's card, which keeps the notes.
    p.use_hotspot(BACK);
    assert_eq!(p.scene(), scene(LOCK));
    assert_eq!(p.sliders(), [BOTTOM, 0, 1, 0, 1]);
    // The lock's card draws the sliders at rest; each close-up has a look per note of
    // its own slider.
    assert_eq!(p.disc.scene(scene(LOCK)).unwrap().variants.len(), 0);
    for id in CLOSE_UPS {
        assert_eq!(p.disc.scene(SceneId(id)).unwrap().variants.len() + 1, 10);
    }
    // The sliders are the lock's own: leaving it forgets them.
    for slider in SLIDERS {
        let life = &p.disc.variable(VariableId(variable(slider))).unwrap().life;
        let Life::Local(scenes) = life else {
            panic!("{life:?}")
        };
        assert_eq!(scenes.len(), 6);
    }
    p.walk_to(scene(DOOR_SHUT));
    p.walk_to(scene(LOCK));
    assert_eq!(p.sliders(), [0; 5]);
    p.replays();
}

#[test]
fn the_button_shows_the_door_open_only_at_the_engine_s_notes() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    // At the notes play starts at, the button stays on the lock's card.
    assert!(!p.press_button());
    // A note off on any slider, either way, keeps the door shut, on a close-up too.
    for place in 0..5 {
        for off in [ANSWER[place].wrapping_sub(1), ANSWER[place] + 1] {
            if off > BOTTOM {
                continue;
            }
            let mut notes = ANSWER;
            notes[place] = off;
            p.set_sliders(notes);
            assert!(!p.press_button(), "{notes:?}");
        }
    }
    // At the engine's notes it shows the door open, from where play goes on.
    p.set_sliders(ANSWER);
    assert!(p.press_button());
    p.walk_to(scene(BOOK_ROOM));
    // Nothing records that the door opened: the lock starts again, shut.
    p.walk_to(scene(LOCK));
    assert_eq!(p.sliders(), [0; 5]);
    assert!(!p.press_button());
    p.replays();
}

#[test]
fn every_note_of_every_slider_opens_the_door_only_at_its_own() {
    let mut p = player();
    p.walk_to(scene(LOCK));
    for place in 0..5 {
        for note in 0..=BOTTOM {
            let mut notes = ANSWER;
            notes[place] = note;
            p.set_sliders(notes);
            assert_eq!(p.press_button(), note == ANSWER[place], "{notes:?}");
            if p.scene() == scene(DOOR_OPEN) {
                p.walk_to(scene(LOCK));
            }
        }
    }
}
