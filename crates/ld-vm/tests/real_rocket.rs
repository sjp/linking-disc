//! The rocket of Myst Island, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: with the generator giving the
//! right power, each slider steps up and down on its close-up, the lever shows the
//! Selenitic book at the engine's notes and not with a note off on any slider, the book
//! opens and then links to Selenitic, and without the power the same notes show
//! nothing; the piano's keys are in two halves; and a save code that keeps the power
//! puts the generator on buttons that give it. The keys are found by walking and by
//! the buttons' hotspots, not written down. The archive is not in the repository, so
//! the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_rocket -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_compile::savecode::SaveCodes;
use ld_ir::{Button, Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The buttons down, the voltage, the rocket powered, the sliders and the panel's
/// scratch value, which holds the book.
const DOWN: u32 = 1119;
const VOLTAGE: u32 = 1131;
const POWERED: u32 = 1132;
const SLIDERS: [u32; 5] = [1121, 1122, 1123, 1124, 1125];
const BOOK_STATE: u32 = 4530 << 16 | 105;

/// The weight of each button, the voltage the rocket needs, and the notes the engine
/// compares the sliders with.
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
const RIGHT: u16 = 59;
const ANSWER: [u16; 5] = [28, 16, 13, 23, 30];

/// The cards: the generator, the rocket's door, the rocket, the panel and its
/// close-ups, the piano and its halves, and the library, where codes arrive.
const GENERATOR: SceneId = SceneId(4297);
const DOOR: SceneId = SceneId(4537);
const ROCKET: SceneId = SceneId(4528);
const PANEL: SceneId = SceneId(4530);
const CLOSE_UPS: [u32; 5] = [45300, 45301, 45302, 45303, 45304];
const PIANO: SceneId = SceneId(4532);
const HALVES: [u32; 2] = [45320, 45321];
const LIBRARY: SceneId = SceneId(4329 << 16 | 4396);

/// The hotspots: the rocket's door and the way in it opens; the panel's book, lever and
/// way out; a key of each half of the piano, and the piano's way out.
const OPEN_DOOR: u32 = 1;
const GO_IN: u32 = 0;
const BOOK: u32 = 5;
const PULL: u32 = 6;
const PANEL_OUT: u32 = 7;
const HALF_KEYS: [u32; 2] = [7, 0];
const PIANO_OUT: u32 = 37;

/// Myst Island lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    // Some scenes have more menus than a titleset holds, and the clock tower's gears
    // clips that could take more bytes than its menus hold, until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some(Player::new(lowering.disc, &limits))
}

/// The first combination of the buttons, as bits, that gives the right voltage.
fn powering() -> u16 {
    (0..1024u16)
        .find(|&down| {
            let sum: u16 = (0..10)
                .filter(|i| down & (1 << i) != 0)
                .map(|i| WEIGHTS[i])
                .sum();
            sum == RIGHT
        })
        .unwrap()
}

impl Player {
    /// Presses the generator's buttons to go from the buttons down to `down`.
    fn set_generator(&mut self, down: u16) {
        self.walk_to(GENERATOR);
        for place in 0..10u32 {
            if (self.value(DOWN) ^ down) & (1 << place) != 0 {
                if self.scene() != SceneId(42970 + place) {
                    self.use_hotspot(place);
                }
                self.use_hotspot(place);
            }
        }
        assert_eq!(self.value(DOWN), down);
    }

    /// Steps slider `place` a note up or down on its close-up, showing it first.
    fn step(&mut self, place: usize, up: bool) {
        let close_up = SceneId(CLOSE_UPS[place]);
        let hotspot = u32::try_from(place).unwrap();
        if self.scene() != close_up {
            self.use_hotspot(hotspot);
            assert_eq!(self.scene(), close_up);
        }
        // The upper half of the track, from 212 to 281, steps up; the lower down.
        let half = |b: &Button| (b.rect.bottom <= 247) == up;
        assert!(self.try_use_where(|b| b.id.0 % BUTTON_ID_STEP == hotspot && half(b)));
        assert_eq!(self.scene(), close_up);
    }

    /// Steps each slider to its note in `notes`, and goes back to the panel.
    fn set_sliders(&mut self, notes: [u16; 5]) {
        for (place, &note) in notes.iter().enumerate() {
            while self.value(SLIDERS[place]) != note {
                let up = self.value(SLIDERS[place]) > note;
                self.step(place, up);
            }
        }
        if self.scene() != PANEL {
            self.use_hotspot(PANEL_OUT);
        }
        assert_eq!(self.scene(), PANEL);
    }

    /// Pulls the lever on the panel, if it is shown; whether the book is then shown.
    fn pull(&mut self) -> bool {
        if !self.try_use(PULL) {
            return false;
        }
        self.value(BOOK_STATE) == 1
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_book_appears_only_at_the_engine_s_notes_with_the_right_power() {
    let Some(mut p) = player() else {
        return;
    };
    for id in CLOSE_UPS {
        let looks = p.disc.scene(SceneId(id)).unwrap().variants.len() + 1;
        assert_eq!(looks, 36, "{id}");
    }
    assert_eq!(p.disc.scene(PANEL).unwrap().variants.len(), 0);
    let panel_menus = p
        .program
        .menus()
        .filter(|(_, m)| m.scene == PANEL || CLOSE_UPS.contains(&m.scene.0))
        .count();
    println!("{panel_menus} menus for the panel and its close-ups");
    // Power the rocket and go in.
    p.set_generator(powering());
    assert_eq!(p.value(POWERED), 1);
    p.walk_to(DOOR);
    p.use_hotspot(OPEN_DOOR);
    p.use_hotspot(GO_IN);
    assert_eq!(p.scene(), ROCKET);
    p.walk_to(PANEL);
    for slider in SLIDERS {
        assert_eq!(p.value(slider), 35);
    }
    // A note off on any slider, either way, shows no book.
    for place in 0..5 {
        for off in [ANSWER[place] - 1, ANSWER[place] + 1] {
            let mut notes = ANSWER;
            notes[place] = off;
            p.set_sliders(notes);
            assert!(!p.pull(), "{notes:?}");
            assert_eq!(p.scene(), PANEL);
        }
    }
    // The engine's notes show it; a click opens it, and the next links to Selenitic,
    // which Myst Island alone does not have.
    p.set_sliders(ANSWER);
    assert!(p.pull());
    assert!(!p.try_use(PULL));
    p.use_hotspot(BOOK);
    assert_eq!(p.value(BOOK_STATE), 2);
    // The panel forgets the sliders and the book once play leaves it.
    p.walk_to(ROCKET);
    p.walk_to(PANEL);
    assert_eq!(p.value(BOOK_STATE), 0);
    assert!(SLIDERS.iter().all(|&s| p.value(s) == 35));
    println!("{} keys", p.keys.len());
    p.replays();
    // Without the power, the engine's notes show nothing: the power is taken away in
    // the rocket, as play cannot, and the panel entered again.
    p.walk_to(ROCKET);
    let field = p.allocation.fields[&VariableId(POWERED)];
    let g = &mut p.state.registers.gprms[usize::from(field.gprm)];
    *g &= !field.mask();
    assert_eq!(p.value(POWERED), 0);
    p.walk_to(PANEL);
    p.set_sliders(ANSWER);
    assert!(!p.pull());
    assert_eq!(p.value(BOOK_STATE), 0);
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_piano_s_keys_are_in_two_halves() {
    let Some(mut p) = player() else {
        return;
    };
    let buttons = |p: &Player, scene: SceneId| p.disc.scene(scene).unwrap().buttons.len();
    println!(
        "piano: {} buttons; halves: {} and {}",
        buttons(&p, PIANO),
        buttons(&p, SceneId(HALVES[0])),
        buttons(&p, SceneId(HALVES[1]))
    );
    assert!(buttons(&p, PIANO) <= 4);
    assert_eq!(
        buttons(&p, SceneId(HALVES[0])) + buttons(&p, SceneId(HALVES[1])),
        36 + 2 * 2
    );
    p.set_generator(powering());
    p.walk_to(DOOR);
    p.use_hotspot(OPEN_DOOR);
    p.use_hotspot(GO_IN);
    p.walk_to(PIANO);
    for (half, key) in HALVES.into_iter().zip(HALF_KEYS) {
        p.use_hotspot(key);
        assert_eq!(p.scene(), SceneId(half));
        p.use_hotspot(key);
        assert_eq!(p.scene(), SceneId(half));
        p.use_hotspot(PIANO_OUT);
        assert_eq!(p.scene(), PIANO);
    }
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn a_save_code_with_the_power_puts_the_generator_on_powering_buttons() {
    let Some(p) = player() else {
        return;
    };
    let powered = VariableId(POWERED);
    assert_eq!(p.disc.variable(powered).unwrap().life, Life::Progress);
    let codes = SaveCodes::new(&p.disc).unwrap().unwrap();
    println!("{} symbols, {} bits", codes.len(), codes.payload_bits());
    for (power, down, voltage) in [(0, 0, 0), (1, powering(), RIGHT)] {
        let values: BTreeMap<VariableId, u16> = p
            .disc
            .variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| (v.id, if v.id == powered { power } else { v.initial }))
            .collect();
        let code = codes.encode(LIBRARY, &values).unwrap();
        let loaded = codes.decode(&code).unwrap();
        assert_eq!(loaded.values[&powered], power);
        assert_eq!(loaded.values[&VariableId(DOWN)], down);
        assert_eq!(loaded.values[&VariableId(VOLTAGE)], voltage);
    }
}
