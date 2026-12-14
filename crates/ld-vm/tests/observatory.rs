//! The observatory's date and time on a synthetic stack shaped like Myst Island's,
//! lowered with state, compiled and played by `ld-vm` key by key, each sequence then
//! replayed as a script from first play: a button over each part of the setting shows
//! the part's close-up, where its column's buttons step it by one and the halves of
//! its column's slider by ten, or a digit of the year to 0 and 9, stopping at the ends,
//! with a look for each value, lit whatever the lights; the panel's card draws the
//! digits at rest, and the setting is forgotten once play leaves the panel; and the go
//! button shows the sky of each date the clues name, and the start date's sky at any
//! other date, by the lights.

mod common;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Button, Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use std::io::Cursor as Bytes;

// Opcodes.
const TOGGLE: u16 = 0;
const ZOOM_IN: u16 = 17;
const ZOOM_OUT: u16 = 18;

// Myst Island's age handlers: the go button and the panel's entry; the buttons above
// (back) and below (on) each column, and the sliders, by mouse-down, drag and up.
const GO: u16 = 133;
const PANEL_INIT: u16 = 214;
const BACK: [[u16; 3]; 4] = [
    [129, 193, 194],
    [131, 193, 194],
    [196, 193, 194],
    [192, 193, 194],
];
const ON: [[u16; 3]; 4] = [
    [130, 193, 194],
    [132, 193, 194],
    [197, 193, 194],
    [195, 193, 194],
];
const SLIDERS: [[u16; 3]; 4] = [
    [170, 134, 171],
    [172, 135, 173],
    [174, 136, 175],
    [176, 137, 177],
];

// Catalogue numbers of Myst Island: the lights; the card's scratch value; the digits,
// month, day, year, time and afternoon; the sliders' image switches; the parts of the
// setting the disc keeps (month, day, the year's four digits, hour, minute) and the sky
// shown.
const LIGHTS: u16 = 71;
const SCRATCH: u16 = 105;
const DIGITS: [u16; 12] = [73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 88];
const SLIDER_IMAGES: [u16; 4] = [89, 89, 91, 92];
const PARTS: [u32; 8] = [1126, 1127, 1134, 1135, 1193, 1194, 1136, 1137];
const VIEW: u32 = 1138;

/// The cards, numbered as on Myst Island: the two places the panel is zoomed into
/// from, and the panel. And the close-ups the lowering adds.
const LEFT: u16 = 4497;
const RIGHT: u16 = 4498;
const PANEL: u16 = 4500;
const CLOSE_UPS: [u32; 8] = [45000, 45001, 45002, 45003, 45004, 45005, 45006, 45007];

/// The panel's hotspots: the sliders 0 to 3, the go button 4, the buttons above the
/// columns 5 to 8 (time, year, day, month) and below 9 to 12, the digits 13 to 24, the
/// way out 26 and the viewer 27; the buttons the lowering adds over each part's digits
/// follow, from 28.
const GO_BUTTON: u32 = 4;
const ABOVE: [u32; 4] = [8, 7, 6, 5];
const BELOW: [u32; 4] = [12, 11, 10, 9];
const OUT: u32 = 26;
const SHOW_PART: u32 = 28;

/// The images: the card, dark and lit; the digits, the months and the afternoon mark;
/// the knob; the sky, dark and lit.
const CARD_DARK: u16 = 101;
const CARD_LIT: u16 = 102;
const DIGIT_IMAGES: u16 = 103;
const MONTHS: u16 = 104;
const MARKS: u16 = 105;
const KNOB: u16 = 106;
const SKY_DARK: u16 = 107;
const SKY_LIT: u16 = 108;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;

/// The dates the clues name, as the parts the disc keeps.
const CLUES: [[u16; 8]; 3] = [
    [9, 11, 1, 9, 8, 4, 10, 4],
    [0, 17, 1, 2, 0, 7, 5, 46],
    [10, 23, 9, 7, 9, 1, 18, 57],
];
/// The places of the year's digits among the parts.
const YEAR_DIGITS: std::ops::RangeInclusive<usize> = 2..=5;

/// A slider: a control (kind 10) drawn by its knob, moving down from 94 to 188.
fn slider(column: usize) -> Vec<u16> {
    let mut words = SwitchPayload::new(0xFFFF)
        .images(SLIDER_IMAGES[column])
        .image(CARD_DARK, None)
        .image(KNOB, Some([0, 0, 17, 9]))
        .image(KNOB, Some([0, 0, 17, 9]))
        .words();
    let [down, drag, up] = SLIDERS[column];
    words.extend([2, 0, 0, 94, 188, 0, 0, down, drag, up, 0, 0, 0, 0]);
    words
}

/// A button held to step a column: a control (kind 11) with no images.
fn step(handlers: [u16; 3]) -> Vec<u16> {
    let [down, drag, up] = handlers;
    vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ]
}

/// The digits shown by a variable: an image list of `count` parts of `image`, each
/// `width` wide.
fn digits(variable: u16, image: u16, count: i16, width: i16, height: i16) -> Vec<u16> {
    let mut payload = SwitchPayload::new(0xFFFF).images(variable);
    for n in 0..count {
        payload = payload.image(image, Some([n * width, 0, n * width + width, height]));
    }
    payload.words()
}

/// The stack, read as Myst Island:
///
/// - 4497 and 4498: each zooms into the panel, and 4497 turns the lights on and off.
/// - 4500, the panel: the four sliders, the go button (handler 133), the eight
///   buttons above and below the columns, the twelve digits, a hotspot never enabled,
///   the way out (zooming out) and the viewer, which `INIT` 214 names.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let mut archive = MohawkBuilder::new();
    for (id, (w, h)) in [
        (CARD_DARK, (544usize, 333usize)),
        (CARD_LIT, (544, 333)),
        (DIGIT_IMAGES, (176, 29)),
        (MONTHS, (180, 108)),
        (MARKS, (72, 26)),
        (KNOB, (17, 9)),
        (SKY_DARK, (512, 512)),
        (SKY_LIT, (512, 512)),
    ] {
        // A picture whose every row differs, so that each window of the sky does.
        let mut rgb = Vec::with_capacity(3 * w * h);
        for y in 0..h {
            for x in 0..w {
                let shade = u8::try_from((y * 7 + x * 3 + usize::from(id)) % 251).unwrap();
                rgb.extend([shade, shade, shade]);
            }
        }
        let picture = direct_pict(u32::try_from(w).unwrap(), u32::try_from(h).unwrap(), &rgb);
        archive = archive.resource(*b"PICT", id, None, &picture);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .conditional_image(LIGHTS, &[CARD_DARK, CARD_LIT])
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let zoom = script(&[(ZOOM_IN, 0, &[PANEL, 5])]);
    card(
        LEFT,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, [0, 0, 270, 333], 0, &zoom)
            .hotspot(
                5,
                ENABLED,
                [274, 0, 544, 100],
                0,
                &script(&[(TOGGLE, LIGHTS, &[])]),
            )
            .go_to(0, [274, 200, 544, 333], RIGHT),
        None,
    );
    card(
        RIGHT,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, [0, 0, 270, 333], 0, &zoom)
            .go_to(0, [274, 0, 544, 333], LEFT),
        None,
    );
    let mut panel = HotspotListBuilder::new();
    for (column, left) in [313, 349, 385, 421].into_iter().enumerate() {
        panel = panel.hotspot(
            10,
            ENABLED | DRAWS_IMAGES,
            [left, 90, left + 17, 99],
            0,
            &slider(column),
        );
    }
    let go = SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(GO, 0, &[6500])]))
        .images(SCRATCH)
        .image(CARD_DARK, Some([277, 178, 302, 204]))
        .image(KNOB, Some([0, 0, 17, 9]))
        .words();
    panel = panel.hotspot(8, ENABLED, [277, 128, 302, 154], 0, &go);
    // Above, then below, from the time's column to the month's.
    for (top, handlers) in [(67, BACK), (198, ON)] {
        for (column, left) in [(3, 419), (2, 384), (1, 348), (0, 311)] {
            panel = panel.hotspot(
                11,
                ENABLED,
                [left, top, left + 19, top + 20],
                0,
                &step(handlers[column]),
            );
        }
    }
    // The digits: the month, then the others 16 pixels wide, the afternoon mark last.
    panel = panel.hotspot(
        8,
        DRAWS_IMAGES,
        [126, 247, 186, 274],
        0,
        &digits(DIGITS[0], MONTHS, 12, 15, 27),
    );
    for (n, left) in [193, 209, 235, 251, 268, 284, 306, 323, 344, 360]
        .into_iter()
        .enumerate()
    {
        panel = panel.hotspot(
            8,
            DRAWS_IMAGES,
            [left, 246, left + 16, 275],
            0,
            &digits(DIGITS[n + 1], DIGIT_IMAGES, 11, 16, 29),
        );
    }
    panel = panel
        .hotspot(
            8,
            DRAWS_IMAGES,
            [383, 248, 419, 274],
            0,
            &digits(DIGITS[11], MARKS, 2, 36, 26),
        )
        .hotspot(0, 4, [62, 36, 511, 311], 0, &[])
        .hotspot(
            5,
            ENABLED,
            [0, 300, 544, 333],
            0,
            &script(&[(ZOOM_OUT, 0, &[6])]),
        )
        .hotspot(
            8,
            DRAWS_IMAGES,
            [122, 90, 227, 196],
            0,
            &SwitchPayload::new(0xFFFF)
                .images(LIGHTS)
                .image(SKY_DARK, Some([0, 0, 105, 106]))
                .image(SKY_LIT, Some([0, 0, 105, 106]))
                .words(),
        );
    card(
        PANEL,
        panel,
        Some(
            CardScriptBuilder::new()
                .entry(27, PANEL_INIT, 0, &[4, 0, 1, 2, 3], None)
                .build(),
        ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, LEFT).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

/// The panel's scene zoomed into from `from`.
fn panel(from: u16) -> SceneId {
    SceneId(u32::from(from) << 16 | u32::from(PANEL))
}

/// The column that steps each part, and the slider's hotspot is the column's.
const COLUMN: [usize; 8] = [0, 1, 2, 2, 2, 2, 3, 3];

impl Player {
    /// Shows the close-up of the part at `place`, from any card of the panel.
    fn show(&mut self, place: usize) {
        let close_up = SceneId(CLOSE_UPS[place]);
        if self.scene() != close_up {
            self.use_hotspot(SHOW_PART + u32::try_from(place).unwrap());
            assert_eq!(self.scene(), close_up);
        }
    }

    /// Steps the part at `place` by `step`, on its close-up: by one with a button, by
    /// ten with a half of the slider, or for a digit of the year to its ends (`step`
    /// -10 and 10). `false` if the part is at the end it would step past and stays.
    fn step(&mut self, place: usize, step: i32) -> bool {
        self.show(place);
        let column = COLUMN[place];
        let before = self.value(PARTS[place]);
        let pressed = match step {
            -1 => self.try_use(ABOVE[column]),
            1 => self.try_use(BELOW[column]),
            _ => {
                // The slider covers its track, from 90 to 193; the upper half steps back.
                let hotspot = u32::try_from(column).unwrap();
                let back = step < 0;
                self.try_use_where(|b: &Button| {
                    b.id.0 % BUTTON_ID_STEP == hotspot && (b.rect.bottom <= 141) == back
                })
            }
        };
        assert_eq!(self.scene(), SceneId(CLOSE_UPS[place]));
        // No button at the end it would step past.
        assert_eq!(pressed, self.value(PARTS[place]) != before);
        pressed
    }

    /// Sets each part to `parts`, by tens then ones.
    fn set(&mut self, parts: [u16; 8]) {
        for (place, &want) in parts.iter().enumerate() {
            loop {
                let at = i32::from(self.value(PARTS[place]));
                let diff = i32::from(want) - at;
                if diff == 0 {
                    break;
                }
                let by = if diff.abs() >= 10 { 10 } else { 1 };
                assert!(self.step(place, by * diff.signum()));
            }
        }
    }

    /// Goes back to the panel's card and presses the go button there; the sky shown.
    fn go(&mut self) -> u16 {
        if self.scene() != panel(LEFT) {
            self.use_hotspot(OUT);
        }
        self.use_hotspot(GO_BUTTON);
        assert_eq!(self.scene(), panel(LEFT));
        self.value(VIEW)
    }

    /// The still of the scene shown, in the state play is in.
    fn shown(&self) -> ld_ir::MediaRef {
        let scene = self.disc.scene(self.scene()).unwrap();
        scene.still_in(&|id: VariableId| self.value(id.0))
    }
}

#[test]
fn a_part_steps_on_its_close_up_and_is_forgotten_off_the_panel() {
    let mut p = player();
    p.walk_to(panel(LEFT));
    // The day starts at 1, where it stops going back; it steps on by one and by ten,
    // and stops at 31.
    p.show(1);
    assert_eq!(p.value(PARTS[1]), 1);
    assert!(!p.step(1, -1));
    assert!(p.step(1, 1));
    assert!(p.step(1, 10));
    assert_eq!(p.value(PARTS[1]), 12);
    assert!(p.step(1, 10));
    assert!(p.step(1, 10));
    assert_eq!(p.value(PARTS[1]), 31);
    assert!(!p.step(1, 1));
    assert!(!p.step(1, 10));
    assert!(p.step(1, -10));
    assert_eq!(p.value(PARTS[1]), 21);
    // Ten back from below 11 stops at the first day.
    for _ in 0..15 {
        assert!(p.step(1, -1));
    }
    assert!(p.step(1, -10));
    assert_eq!(p.value(PARTS[1]), 1);
    assert!(!p.step(1, -10));
    for _ in 0..20 {
        assert!(p.step(1, 1));
    }
    // Another part's close-up keeps the day, and so does the panel's card.
    assert!(p.step(6, 1));
    assert_eq!((p.value(PARTS[1]), p.value(PARTS[6])), (21, 1));
    // On a close-up the other columns' controls and the go button do nothing.
    assert!(!p.try_use(BELOW[2]));
    assert!(!p.try_use(GO_BUTTON));
    p.use_hotspot(OUT);
    assert_eq!(p.scene(), panel(LEFT));
    assert_eq!(p.value(PARTS[1]), 21);
    // The panel's controls show their column's first close-up.
    p.use_hotspot(BELOW[3]);
    assert_eq!(p.scene(), SceneId(CLOSE_UPS[6]));
    p.use_hotspot(OUT);
    // The panel draws the digits at rest: a look for each sky by the lights. Each
    // close-up, drawn lit, has a look for each value of its part.
    let looks = |p: &Player, id: SceneId| p.disc.scene(id).unwrap().variants.len() + 1;
    assert_eq!(looks(&p, panel(LEFT)), 8);
    for (close_up, values) in CLOSE_UPS.into_iter().zip([12, 32, 10, 10, 10, 10, 24, 60]) {
        assert_eq!(looks(&p, SceneId(close_up)), values, "{close_up}");
    }
    // The parts are the panel's own: leaving it forgets them.
    for part in PARTS {
        let life = &p.disc.variable(VariableId(part)).unwrap().life;
        let Life::Local(scenes) = life else {
            panic!("{life:?}")
        };
        assert_eq!(scenes.len(), 10);
    }
    p.use_hotspot(OUT);
    assert_eq!(p.scene(), SceneId(LEFT.into()));
    p.walk_to(panel(RIGHT));
    assert_eq!(p.value(PARTS[1]), 1);
    assert_eq!(p.value(PARTS[6]), 0);
    p.replays();
}

#[test]
fn the_year_is_set_a_digit_at_a_time_on_close_ups_drawn_lit() {
    let mut p = player();
    p.walk_to(panel(LEFT));
    // The year's controls on the panel's card show the thousands' close-up.
    p.use_hotspot(ABOVE[2]);
    assert_eq!(p.scene(), SceneId(CLOSE_UPS[2]));
    for place in YEAR_DIGITS {
        // Each digit starts at 0, steps by one, and its slider's halves go to 9 and
        // back to 0, stopping at the ends.
        assert_eq!(p.value(PARTS[place]), 0);
        assert!(!p.step(place, -1));
        assert!(!p.step(place, -10));
        assert!(p.step(place, 1));
        assert!(p.step(place, 10));
        assert_eq!(p.value(PARTS[place]), 9);
        assert!(!p.step(place, 1));
        assert!(!p.step(place, 10));
        assert!(p.step(place, -1));
        assert!(p.step(place, -10));
        assert_eq!(p.value(PARTS[place]), 0);
        let digit = u16::try_from(place + 1).unwrap();
        for _ in 0..digit {
            assert!(p.step(place, 1));
        }
    }
    // Each digit is kept by itself: the year is 3456.
    let year: Vec<u16> = YEAR_DIGITS.map(|place| p.value(PARTS[place])).collect();
    assert_eq!(year, [3, 4, 5, 6]);
    // A close-up looks the same whatever the lights; the panel's card does not.
    let close_up = p.shown();
    let on_panel = {
        p.use_hotspot(OUT);
        p.shown()
    };
    p.use_hotspot(OUT);
    p.use_hotspot(1);
    p.walk_to(panel(LEFT));
    assert_ne!(p.shown(), on_panel);
    p.set([0, 1, 3, 4, 5, 6, 0, 0]);
    assert_eq!(p.scene(), SceneId(CLOSE_UPS[5]));
    assert_eq!(p.shown(), close_up);
    p.replays();
}

#[test]
fn the_go_button_shows_the_sky_of_each_date_the_clues_name() {
    let mut p = player();
    p.walk_to(panel(LEFT));
    let start = p.shown();
    assert_eq!(p.value(VIEW), 0);
    // At the start date the sky stays the start's.
    assert_eq!(p.go(), 0);
    let mut skies = vec![start];
    for (k, clue) in CLUES.into_iter().enumerate() {
        // A minute off shows the start's sky; the date itself its own.
        let mut off = clue;
        off[7] += 1;
        p.set(off);
        assert_eq!(p.go(), 0, "{clue:?}");
        assert_eq!(p.shown(), start);
        p.set(clue);
        assert_eq!(p.go(), u16::try_from(k + 1).unwrap());
        let sky = p.shown();
        assert!(!skies.contains(&sky));
        skies.push(sky);
        // Stepping on leaves the sky until go is pressed again.
        assert!(p.step(0, if clue[0] == 0 { 1 } else { -1 }));
        p.use_hotspot(OUT);
        assert_eq!(p.shown(), sky);
    }
    // With the lights changed the same skies look different.
    p.walk_to(SceneId(LEFT.into()));
    p.use_hotspot(1);
    p.walk_to(panel(LEFT));
    assert_eq!(p.value(VIEW), 0);
    assert_ne!(p.shown(), start);
    p.set(CLUES[1]);
    assert_eq!(p.go(), 2);
    assert!(!skies.contains(&p.shown()));
    p.replays();
}
