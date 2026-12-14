//! The rocket's sliders, lever, book and piano on a synthetic stack shaped like Myst
//! Island's, lowered with state, compiled and played by `ld-vm` key by key, each
//! sequence then replayed as a script from first play: a slider's hotspot shows its
//! close-up, where the upper half of its track steps it a note up and the lower half a
//! note down, stopping at the ends, with a look per note; the panel's card and the
//! other close-ups draw it at rest, and the notes are forgotten once play leaves the
//! panel; the lever shows the book only at the engine's notes with the rocket powered
//! by the generator, and a click on the book opens it; the piano's keys are in two
//! halves, each a close-up of the piano; and a save code with the rocket powered puts
//! the generator back on buttons that power it.

mod common;

use std::collections::BTreeMap;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_compile::savecode::SaveCodes;
use ld_ir::{Button, Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const CHANGE_CARD: u16 = 34;
const CHANGE_STACK: u16 = 40;

// Myst Island's age handlers: a generator button; a slider's, the lever's and a piano
// key's mouse-down, drag and mouse-up; the book's fly-by; the panel's entry (twice)
// and exit, and the piano's entry.
const BUTTON: u16 = 120;
const SLIDER: [u16; 3] = [158, 159, 160];
const LEVER: [u16; 3] = [163, 165, 166];
const KEY: [u16; 3] = [161, 157, 162];
const OPEN_BOOK: u16 = 164;
const PANEL_INIT: [u16; 2] = [219, 220];
const PANEL_EXIT: u16 = 308;
const PIANO_INIT: u16 = 205;

// Catalogue numbers of Myst Island: the rocket's power; the generator's buttons; the
// card's scratch value, which holds the book; the slider image and the piano key
// image; the sliders; the buttons down, the voltage and the rocket powered.
const POWER: u16 = 44;
const BUTTONS: [u16; 10] = [52, 53, 54, 55, 56, 57, 58, 59, 60, 61];
const SCRATCH: u16 = 105;
const SLIDER_IMAGE: u16 = 300;
const KEY_IMAGE: u16 = 301;
const SLIDERS: [u32; 5] = [1121, 1122, 1123, 1124, 1125];
const DOWN: u32 = 1119;
const VOLTAGE: u32 = 1131;
const POWERED: u32 = 1132;

/// The weight of each button and the voltage the rocket needs; the notes the engine
/// compares the sliders with, and the note a slider starts at (the bottom).
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
const RIGHT: u16 = 59;
const ANSWER: [u16; 5] = [28, 16, 13, 23, 30];
const BOTTOM: u16 = 35;

/// The cards, numbered as on Myst Island: outside; the library, where save codes
/// arrive; the generator; the rocket's door, its inside, the way to the piano, the
/// panel and the piano. And the close-ups the lowering adds.
const OUTSIDE: u16 = 4299;
const LIBRARY: u16 = 4396;
const GENERATOR: u16 = 4297;
const DOOR: u16 = 4537;
const ROCKET: u16 = 4528;
const TO_PIANO: u16 = 4529;
const PANEL: u16 = 4530;
const PIANO: u16 = 4532;
const CLOSE_UPS: [u32; 5] = [45300, 45301, 45302, 45303, 45304];
const HALVES: [u32; 2] = [45320, 45321];

/// The hotspots: the panel's sliders are 0 to 4, the book 5, the lever 6 and the way
/// out 7; the piano's keys 0 to 5 (0 to 2 on the right, 3 to 5 on the left) and its
/// ways out 6 and 7; the rocket's door 1.
const BOOK: u32 = 5;
const PULL: u32 = 6;
const PANEL_OUT: u32 = 7;
const PIANO_OUT: u32 = 6;
const OPEN_DOOR: u32 = 1;

/// The images: the card; a slider's knob and its lit knob; a key pressed; a button
/// down.
const CARD_IMAGE: u16 = 101;
const KNOB: u16 = 102;
const KNOB_LIT: u16 = 103;
const PRESSED_KEY: u16 = 104;
const PRESSED: u16 = 105;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const KNOB_RECT: [i16; 4] = [0, 0, 14, 8];

/// The `n`th hotspot of a card, in a grid across the picture.
fn rect(n: i16) -> [i16; 4] {
    let (x, y) = (n % 9, n / 9);
    [10 + 55 * x, 20 + 110 * y, 60 + 55 * x, 120 + 110 * y]
}

/// A generator button, as in the generator's own tests.
fn button(variable: u16) -> Vec<u16> {
    SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(BUTTON, 0, &[])]))
        .images(variable)
        .image(CARD_IMAGE, None)
        .image(PRESSED, Some([0, 0, 20, 20]))
        .words()
}

/// A slider as the panel's: a control (kind 10) on the slider image, drawn by its knob,
/// moving down from height 216 to 277 in 36 steps.
fn slider() -> Vec<u16> {
    let mut words = SwitchPayload::new(0xFFFF)
        .images(SLIDER_IMAGE)
        .image(CARD_IMAGE, None)
        .image(KNOB, Some(KNOB_RECT))
        .image(KNOB_LIT, Some(KNOB_RECT))
        .words();
    let [down, drag, up] = SLIDER;
    words.extend([2, 0, 0, 216, 277, 0, 36, down, drag, up, 0, 0, 0, 0]);
    words
}

/// The lever: a control with frames (kind 12) and no image list.
fn lever() -> Vec<u16> {
    let [down, drag, up] = LEVER;
    let mut words = vec![
        0xFFFF, 0, 0, 0, 2, 0, 0, 0, 333, 0, 13, down, drag, up, 0, 0, 0,
    ];
    words.extend([0; 6]);
    words
}

/// A piano key: a control (kind 11) on the key image, with its note in its first list.
fn key(note: u16) -> Vec<u16> {
    let mut words = SwitchPayload::new(0xFFFF)
        .images(KEY_IMAGE)
        .image(CARD_IMAGE, Some([0, 0, 20, 30]))
        .image(PRESSED_KEY, Some([0, 0, 20, 30]))
        .words();
    let [down, drag, up] = KEY;
    words.extend([3, 0, 544, 0, 333, 0, 0, down, drag, up, 1, note, 0, 0]);
    words
}

/// The stack, read as Myst Island:
///
/// - 4299, outside: to the generator, the rocket's door, the library and, which the
///   island does not have, straight into the rocket, so that the panel can be played
///   without power.
/// - 4396, the library: back outside.
/// - 4297, the generator: the ten buttons (handler 120) and the way out.
/// - 4537, the rocket's door: into the rocket with the right power (var 44).
/// - 4528, inside the rocket: to the panel, the way to the piano and outside.
/// - 4529: to the piano and back.
/// - 4530, the panel: the five sliders, the book (by var 105: nothing, handler 164, a
///   link to Selenitic), the lever and the way out; `INIT` 219 and 220, `EXIT` 308.
/// - 4532, the piano: six keys, three right of the keyboard's middle and three left,
///   and two ways out; `INIT` 205.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for (id, (w, h)) in [
        (KNOB, (14, 8)),
        (KNOB_LIT, (14, 8)),
        (PRESSED_KEY, (20, 30)),
        (PRESSED, (20, 20)),
    ] {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(w, h, &vec![shade; 3 * w as usize * h as usize]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card =
        |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>, exit: Option<Vec<u8>>| {
            let view = CardBuilder::new()
                .image(CARD_IMAGE)
                .references(
                    id,
                    0,
                    if init.is_some() { id } else { 0 },
                    if exit.is_some() { id } else { 0 },
                )
                .build();
            archive = std::mem::take(&mut archive)
                .resource(*b"VIEW", id, None, &view)
                .resource(*b"RLST", id, None, &hotspots.build());
            if let Some(init) = init {
                archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
            }
            if let Some(exit) = exit {
                archive = std::mem::take(&mut archive).resource(*b"EXIT", id, None, &exit);
            }
        };
    card(
        OUTSIDE,
        HotspotListBuilder::new()
            .go_to(0, rect(0), GENERATOR)
            .go_to(0, rect(1), DOOR)
            .go_to(0, rect(2), LIBRARY)
            .go_to(0, rect(3), ROCKET),
        None,
        None,
    );
    card(
        LIBRARY,
        HotspotListBuilder::new().go_to(0, rect(0), OUTSIDE),
        None,
        None,
    );
    let mut generator = HotspotListBuilder::new();
    for (n, &variable) in BUTTONS.iter().enumerate() {
        let at = i16::try_from(n).unwrap();
        generator = generator.hotspot(8, ENABLED | DRAWS_IMAGES, rect(at), 0, &button(variable));
    }
    card(GENERATOR, generator.go_to(1, rect(10), OUTSIDE), None, None);
    card(
        DOOR,
        HotspotListBuilder::new()
            .go_to(0, rect(0), OUTSIDE)
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &SwitchPayload::new(POWER)
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[ROCKET, 0])]))
                    .words(),
            ),
        None,
        None,
    );
    card(
        ROCKET,
        HotspotListBuilder::new()
            .go_to(0, rect(0), PANEL)
            .go_to(0, rect(1), TO_PIANO)
            .go_to(0, rect(2), OUTSIDE),
        None,
        None,
    );
    card(
        TO_PIANO,
        HotspotListBuilder::new()
            .go_to(0, rect(0), PIANO)
            .go_to(1, rect(1), ROCKET),
        None,
        None,
    );
    let mut panel = HotspotListBuilder::new();
    for n in 0..5 {
        let left = 197 + 16 * n;
        panel = panel.hotspot(
            10,
            ENABLED | DRAWS_IMAGES,
            [left, 273, left + 14, 281],
            0,
            &slider(),
        );
    }
    panel = panel
        .hotspot(
            7,
            ENABLED,
            [224, 41, 310, 136],
            0,
            &SwitchPayload::new(SCRATCH)
                .sub(5, &[0])
                .sub(5, &script(&[(OPEN_BOOK, 0, &[])]))
                .sub(5, &script(&[(CHANGE_STACK, 0, &[0, 5530, 2282])]))
                .words(),
        )
        .hotspot(12, ENABLED, [305, 215, 345, 286], 0, &lever())
        .go_to(1, [0, 0, 124, 332], ROCKET);
    card(
        PANEL,
        panel,
        Some(
            CardScriptBuilder::new()
                .entry(1, PANEL_INIT[0], 0, &[0, 1, 2, 3, 4], None)
                .entry(1, PANEL_INIT[1], 0, &[], None)
                .build(),
        ),
        Some(
            CardScriptBuilder::new()
                .entry(0, PANEL_EXIT, 0, &[], Some(1))
                .build(),
        ),
    );
    let mut piano = HotspotListBuilder::new();
    for (n, left) in [400i16, 370, 340, 200, 170, 140].into_iter().enumerate() {
        let note = 9530 + u16::try_from(n).unwrap();
        piano = piano.hotspot(11, ENABLED, [left, 165, left + 20, 197], 0, &key(note));
    }
    card(
        PIANO,
        piano
            .go_to(2, [439, 0, 544, 332], TO_PIANO)
            .go_to(1, [0, 0, 92, 332], TO_PIANO),
        Some(
            CardScriptBuilder::new()
                .entry(0, PIANO_INIT, 0, &[], None)
                .build(),
        ),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, OUTSIDE).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The panel's scratch value, which holds the book: put away, shown, open.
const PANEL_BOOK: u32 = (PANEL as u32) << 16 | SCRATCH as u32;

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
    /// Presses the generator's buttons to go from the buttons down to `down`, each on
    /// its close-up.
    fn set_generator(&mut self, down: u16) {
        self.walk_to(scene(GENERATOR));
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
        self.use_hotspot(PANEL_OUT);
        assert_eq!(self.scene(), scene(PANEL));
    }

    /// Pulls the lever on the panel, if it is shown; whether the book is then shown.
    fn pull(&mut self) -> bool {
        if !self.try_use(PULL) {
            return false;
        }
        assert_eq!(self.scene(), scene(PANEL));
        self.value(PANEL_BOOK) == 1
    }

    /// Walks into the rocket by the door, with the power there is.
    fn enter_rocket(&mut self) {
        self.walk_to(scene(DOOR));
        self.use_hotspot(OPEN_DOOR);
        assert_eq!(self.scene(), scene(ROCKET));
    }
}

#[test]
fn a_slider_steps_on_its_close_up_and_is_forgotten_off_the_panel() {
    let mut p = player();
    p.walk_to(scene(PANEL));
    // A slider's hotspot shows its close-up without moving it.
    p.use_hotspot(2);
    assert_eq!(p.scene(), SceneId(CLOSE_UPS[2]));
    assert_eq!(p.value(SLIDERS[2]), BOTTOM);
    // It stops at the bottom, and steps up and down.
    p.step(2, false);
    assert_eq!(p.value(SLIDERS[2]), BOTTOM);
    p.step(2, true);
    p.step(2, true);
    assert_eq!(p.value(SLIDERS[2]), BOTTOM - 2);
    p.step(2, false);
    assert_eq!(p.value(SLIDERS[2]), BOTTOM - 1);
    // Another slider's hotspot shows its own close-up; the first keeps its note.
    p.step(4, true);
    assert_eq!(p.value(SLIDERS[4]), BOTTOM - 1);
    p.use_hotspot(PANEL_OUT);
    assert_eq!(p.scene(), scene(PANEL));
    assert_eq!(p.value(SLIDERS[2]), BOTTOM - 1);
    // It stops at the top.
    for _ in 0..40 {
        p.step(0, true);
    }
    assert_eq!(p.value(SLIDERS[0]), 0);
    // The panel draws the sliders at rest; each close-up has a look per note of its
    // own slider.
    assert_eq!(p.disc.scene(scene(PANEL)).unwrap().variants.len(), 0);
    // Each close-up is split, unseen, into two copies by the book on the panel.
    for id in CLOSE_UPS {
        assert_eq!(p.stills_of(SceneId(id)).len(), 36);
        assert_eq!(p.copies_of(SceneId(id)).len(), 2);
    }
    // The sliders are the panel's own, and its close-ups' and their copies': leaving
    // them forgets the sliders.
    for slider in SLIDERS {
        let life = &p.disc.variable(VariableId(slider)).unwrap().life;
        let Life::Local(scenes) = life else {
            panic!("{life:?}")
        };
        assert_eq!(scenes.len(), 11);
    }
    p.walk_to(scene(ROCKET));
    p.walk_to(scene(PANEL));
    for slider in SLIDERS {
        assert_eq!(p.value(slider), BOTTOM);
    }
    p.replays();
}

#[test]
fn the_lever_shows_the_book_only_at_the_engine_s_notes_with_power() {
    let mut p = player();
    // Without power, the right notes show nothing.
    p.walk_to(scene(PANEL));
    p.set_sliders(ANSWER);
    assert!(!p.pull());
    assert!(!p.try_use(BOOK));
    // With power, a note off on any slider shows nothing either.
    p.set_generator(powering());
    assert_eq!(p.value(POWERED), 1);
    p.enter_rocket();
    p.walk_to(scene(PANEL));
    for place in 0..5 {
        let mut notes = ANSWER;
        notes[place] += 1;
        p.set_sliders(notes);
        assert!(!p.pull(), "{notes:?}");
    }
    // At the engine's notes it shows the book, and the lever is gone while it is out;
    // a click opens the book.
    p.set_sliders(ANSWER);
    assert!(p.pull());
    assert!(!p.try_use(PULL));
    p.use_hotspot(BOOK);
    assert_eq!(p.value(PANEL_BOOK), 2);
    // Leaving the panel puts the book away.
    p.walk_to(scene(ROCKET));
    p.walk_to(scene(PANEL));
    assert_eq!(p.value(PANEL_BOOK), 0);
    // Without the right power again, the same notes show nothing.
    p.set_generator(0);
    assert_eq!(p.value(POWERED), 0);
    p.walk_to(scene(OUTSIDE));
    p.use_hotspot(3);
    p.walk_to(scene(PANEL));
    p.set_sliders(ANSWER);
    assert!(!p.pull());
    p.replays();
}

#[test]
fn the_piano_s_keys_are_in_two_halves() {
    let mut p = player();
    p.walk_to(scene(PIANO));
    // The piano's card shows the halves, with the hotspot of each half's first key,
    // and its ways out; each half its own keys and the ways out.
    let shown = |p: &Player, id: u32| p.disc.scene(SceneId(id)).unwrap().buttons.len();
    assert_eq!(shown(&p, PIANO.into()), 4);
    assert_eq!(shown(&p, HALVES[0]), 5);
    assert_eq!(shown(&p, HALVES[1]), 5);
    p.use_hotspot(3);
    assert_eq!(p.scene(), SceneId(HALVES[0]));
    // A key plays its note and changes nothing.
    for key in [3, 4, 5] {
        p.use_hotspot(key);
        assert_eq!(p.scene(), SceneId(HALVES[0]));
    }
    assert!(!p.try_use(0));
    p.use_hotspot(PIANO_OUT);
    assert_eq!(p.scene(), scene(PIANO));
    p.use_hotspot(0);
    assert_eq!(p.scene(), SceneId(HALVES[1]));
    p.use_hotspot(1);
    assert_eq!(p.scene(), SceneId(HALVES[1]));
    p.replays();
}

#[test]
fn a_save_code_keeps_the_rocket_powered() {
    let mut p = player();
    // The power follows the generator, the buttons and the breakers.
    p.set_generator(powering());
    assert_eq!((p.value(VOLTAGE), p.value(POWERED)), (RIGHT, 1));
    let clear = (0..10).find(|i| powering() & 1 << i == 0).unwrap();
    p.set_generator(powering() | 1 << clear);
    assert_eq!(p.value(POWERED), 0);
    // Save codes keep the power, and a code with it puts the generator on buttons
    // that give the right voltage.
    let powered = VariableId(POWERED);
    let variable = p.disc.variable(powered).unwrap();
    assert_eq!(variable.life, Life::Progress);
    let codes = SaveCodes::new(&p.disc).unwrap().unwrap();
    let library = scene(LIBRARY);
    for (power, down, voltage) in [(0, 0, 0), (1, powering(), RIGHT)] {
        let values: BTreeMap<VariableId, u16> = p
            .disc
            .variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| (v.id, if v.id == powered { power } else { v.initial }))
            .collect();
        let code = codes.encode(library, &values).unwrap();
        let loaded = codes.decode(&code).unwrap();
        assert_eq!(loaded.values[&powered], power);
        assert_eq!(loaded.values[&VariableId(DOWN)], down);
        assert_eq!(loaded.values[&VariableId(VOLTAGE)], voltage);
    }
}
