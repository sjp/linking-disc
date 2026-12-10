//! Selenitic's sound lock, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: the sliders step a note per
//! press on their close-ups, a look per note, and start again once the lock is left;
//! and the lock's button shows the door open only with every slider at the engine's
//! note, every note of every slider tried with the others at theirs. The keys are found
//! by walking and by the buttons' hotspots, not written down. The archive is not in the
//! repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_sound_lock -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{Button, SceneId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state, start_card};

/// `selen.dat` from the first extract stage output under `work/` that has one.
fn selen_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/selen.dat"))
        .find(|p| p.is_file())
}

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

/// The sliders, left to right, and the last note of their scale.
const SLIDERS: [u16; 5] = [20, 21, 22, 23, 24];
const BOTTOM: u16 = 9;

/// The notes the engine opens the door at, left to right.
const ANSWER: [u16; 5] = [5, 9, 0, 6, 7];

/// The lock, the close-ups of its sliders that the lowering adds, left to right, the
/// door shut in front of it, and the door open.
const LOCK: SceneId = SceneId(1147);
const CLOSE_UPS: [SceneId; 5] = [
    SceneId(11471),
    SceneId(11472),
    SceneId(11473),
    SceneId(11474),
    SceneId(11475),
];
const DOOR_SHUT: SceneId = SceneId(1139);
const DOOR_OPEN: SceneId = SceneId(1140);

/// The lock's hotspots: the sliders are 0 to 4, the button 5.
const BUTTON: u32 = 5;

/// Selenitic lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = selen_archive() else {
        eprintln!("skipped: no extracted selen.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("selen").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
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
        let close_up = CLOSE_UPS[place];
        let hotspot = u32::try_from(place).unwrap();
        if self.scene() != close_up {
            self.use_hotspot(hotspot);
            assert_eq!(self.scene(), close_up);
        }
        // The upper half of the track steps up; the lower down.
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
        if self.scene() == DOOR_OPEN {
            return true;
        }
        assert_eq!(self.scene(), here);
        false
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_sliders_step_on_their_close_ups_and_start_again_off_the_lock() {
    let Some(mut p) = player() else { return };
    // Each card of the lock draws only its own slider: a look per note on a close-up,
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
    p.walk_to(LOCK);
    assert_eq!(p.sliders(), [0; 5]);
    p.step(1, false);
    p.step(1, false);
    p.step(1, true);
    p.step(3, false);
    assert_eq!(p.sliders(), [0, 1, 0, 1, 0]);
    for _ in 0..12 {
        p.step(4, false);
    }
    assert_eq!(p.sliders(), [0, 1, 0, 1, BOTTOM]);
    p.walk_to(DOOR_SHUT);
    p.walk_to(LOCK);
    assert_eq!(p.sliders(), [0; 5], "the sliders start again");
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_door_opens_only_at_the_engine_s_notes() {
    let Some(mut p) = player() else { return };
    p.walk_to(LOCK);
    assert!(!p.press_button(), "the notes play starts at");
    for place in 0..5 {
        for note in 0..=BOTTOM {
            let mut notes = ANSWER;
            notes[place] = note;
            p.set_sliders(notes);
            assert_eq!(p.press_button(), note == ANSWER[place], "{notes:?}");
            if p.scene() == DOOR_OPEN {
                p.walk_to(LOCK);
            }
        }
    }
    p.set_sliders(ANSWER);
    assert!(p.press_button());
    println!("to the door open: {} keys", p.keys.len());
    p.replays();
}
