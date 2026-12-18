//! The observatory of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: each part of the date and
//! time steps on its close-up, drawn lit whatever the lights, by one with the buttons
//! above and below its column and by ten with the halves of its slider, or for each
//! digit of the year to 0 and 9, stopping at its ends; the go button shows the
//! sky of each date the clues name, and the start date's sky a minute off it; and the
//! setting is forgotten once play leaves the panel. The keys are found by walking and
//! by the buttons' hotspots, not written down. The archive is not in the repository, so
//! the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_observatory -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{Button, MediaRef, SceneId, VariableId};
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

/// The parts of the setting the disc keeps (month, day, the year's four digits, hour,
/// minute), the sky shown, and the lights.
const PARTS: [u32; 8] = [1126, 1127, 1134, 1135, 1193, 1194, 1136, 1137];
const VIEW: u32 = 1138;
const LIGHTS: u32 = 71;

/// The cards: the panel, zoomed into from 4497 or 4498, and the close-ups of the parts.
const PANEL: u32 = 4500;
const FROM: [u32; 2] = [4497, 4498];
const CLOSE_UPS: [u32; 8] = [45000, 45001, 45002, 45003, 45004, 45005, 45006, 45007];

/// The panel's hotspots: the sliders by column (month, day, year, time), the go
/// button, the buttons above and below each column, the way out, and the first of the
/// buttons over each part's digits.
const GO: u32 = 4;
const ABOVE: [u32; 4] = [8, 7, 6, 5];
const BELOW: [u32; 4] = [12, 11, 10, 9];
const OUT: u32 = 26;
const SHOW_PART: u32 = 28;
/// The column that steps each part.
const COLUMN: [usize; 8] = [0, 1, 2, 2, 2, 2, 3, 3];

/// The dates the clues name, as the parts the disc keeps.
const CLUES: [[u16; 8]; 3] = [
    [9, 11, 1, 9, 8, 4, 10, 4],
    [0, 17, 1, 2, 0, 7, 5, 46],
    [10, 23, 9, 7, 9, 1, 18, 57],
];

fn panel(from: u32) -> SceneId {
    SceneId(from << 16 | PANEL)
}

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

impl Player {
    /// Steps the part at `place` by `step` on its close-up, showing it first: by one
    /// with a button, by ten with a half of the slider, or for a digit of the year to
    /// its ends (`step` -10 and 10). Whether the part changed; at the end it would step
    /// past there is no button.
    fn step(&mut self, place: usize, step: i32) -> bool {
        let close_up = SceneId(CLOSE_UPS[place]);
        if self.scene() != close_up {
            self.use_hotspot(SHOW_PART + u32::try_from(place).unwrap());
            assert_eq!(self.scene(), close_up);
        }
        let column = COLUMN[place];
        let before = self.value(PARTS[place]);
        let pressed = match step {
            -1 => self.try_use(ABOVE[column]),
            1 => self.try_use(BELOW[column]),
            _ => {
                // The slider covers its track; the upper half steps back.
                let hotspot = u32::try_from(column).unwrap();
                self.try_use_where(|b: &Button| {
                    b.id.0 % BUTTON_ID_STEP == hotspot && (b.rect.bottom <= 141) == (step < 0)
                })
            }
        };
        assert_eq!(self.scene(), close_up);
        assert_eq!(pressed, self.value(PARTS[place]) != before);
        pressed
    }

    /// Sets each part to `parts`, by tens then ones.
    fn set(&mut self, parts: [u16; 8]) {
        for (place, &want) in parts.iter().enumerate() {
            loop {
                let diff = i32::from(want) - i32::from(self.value(PARTS[place]));
                if diff == 0 {
                    break;
                }
                let by = if diff.abs() >= 10 { 10 } else { 1 };
                assert!(self.step(place, by * diff.signum()));
            }
        }
    }

    /// Goes back to the panel's card and presses the go button; the sky shown.
    fn go(&mut self) -> u16 {
        if self.scene() != panel(FROM[0]) {
            self.use_hotspot(OUT);
        }
        assert_eq!(self.scene(), panel(FROM[0]));
        self.use_hotspot(GO);
        assert_eq!(self.scene(), panel(FROM[0]));
        self.value(VIEW)
    }

    /// The still of the scene shown.
    fn shown(&self) -> MediaRef {
        let scene = self.disc.scene(self.scene()).unwrap();
        scene.still_in(&|id: VariableId| self.value(id.0))
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn each_part_steps_on_its_close_up_and_stops_at_its_ends() {
    let Some(mut p) = player() else { return };
    p.walk_to(panel(FROM[0]));
    let ends: [(u16, u16); 8] = [
        (0, 11),
        (1, 31),
        (0, 9),
        (0, 9),
        (0, 9),
        (0, 9),
        (0, 23),
        (0, 59),
    ];
    for (place, (first, last)) in ends.into_iter().enumerate() {
        while p.step(place, 10) {}
        assert!(!p.step(place, 1));
        assert_eq!(p.value(PARTS[place]), last);
        while p.step(place, -10) {}
        assert!(!p.step(place, -1));
        assert_eq!(p.value(PARTS[place]), first);
    }
    // The close-ups are drawn lit, whatever the lights.
    for close_up in CLOSE_UPS {
        let scene = p.disc.scene(SceneId(close_up)).unwrap();
        let still = |lights: u16| {
            scene.still_in(&|id: VariableId| {
                if id.0 == LIGHTS {
                    lights
                } else {
                    p.value(id.0)
                }
            })
        };
        assert_eq!(still(0), still(1), "{close_up}");
    }
    // Leaving the panel forgets the setting.
    p.set([3, 4, 5, 6, 7, 8, 9, 10]);
    p.use_hotspot(OUT);
    p.walk_to(panel(FROM[1]));
    let start: Vec<u16> = PARTS.iter().map(|&n| p.value(n)).collect();
    assert_eq!(start, [0, 1, 0, 0, 0, 0, 0, 0]);
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn each_date_the_clues_name_shows_its_sky() {
    let Some(mut p) = player() else { return };
    p.walk_to(panel(FROM[0]));
    let start = p.shown();
    assert_eq!(p.go(), 0);
    let mut skies = vec![start];
    for (k, clue) in CLUES.into_iter().enumerate() {
        let mut off = clue;
        off[7] += 1;
        p.set(off);
        assert_eq!(p.go(), 0, "{clue:?}");
        assert_eq!(p.shown(), start);
        p.set(clue);
        assert_eq!(p.go(), u16::try_from(k + 1).unwrap(), "{clue:?}");
        let sky = p.shown();
        assert!(!skies.contains(&sky), "{clue:?}");
        skies.push(sky);
    }
    p.replays();
}
