//! The dock imager of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: the panel's digits step
//! the selection, the play button turns the water and the mountain on and off and shows
//! the imager again for the other recordings, and the erase button lights at a first
//! press and erases at a second, any other button of the panel putting the light out;
//! and in every state play reaches in the forechamber, every selection is set, every
//! recording shown and played, and each erased only by the second press. The keys are
//! found by walking and by the buttons' hotspots, not written down. The archive is not
//! in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_imager -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{MediaRef, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, original_scene, start_card};
use ld_vm::Key;

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The erase button lit, the selection, the imager on and the recordings erased.
const ARMED: u32 = 310;
const SELECTION: u32 = 1108;
const ON: u32 = 1109;
const ERASED: u32 = 1110;

/// The selections of the recordings, by picture from 1 (the mountain, the water, Atrus
/// and the marker switches), each erased by its bit in that order.
const RECORDINGS: [u16; 4] = [40, 67, 8, 47];

/// The cards: the panel and the imager, and those of the forechamber around them.
const PANEL: SceneId = SceneId(4709);
const IMAGER: SceneId = SceneId(4698);
const FORECHAMBER: std::ops::RangeInclusive<u32> = 4689..=4710;

/// The panel's hotspots: the erase button, each digit down and up. The imager's play
/// button.
const ERASE: u32 = 0;
const LEFT_DOWN: u32 = 3;
const LEFT_UP: u32 = 4;
const RIGHT_DOWN: u32 = 5;
const RIGHT_UP: u32 = 6;
const PLAY: u32 = 0;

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

/// The picture the imager shows for a selection, by the recordings erased: 0 none, or
/// the recording's place from 1.
fn picture(selection: u16, erased: u16) -> u16 {
    RECORDINGS
        .iter()
        .position(|&s| s == selection)
        .filter(|&i| erased & (1 << i) == 0)
        .map_or(0, |i| u16::try_from(i).unwrap() + 1)
}

impl Player {
    /// The still of the menu shown.
    fn still(&self) -> Option<MediaRef> {
        self.program.menu(self.state.menu).unwrap().still
    }

    /// Steps the panel's digits to `selection`.
    fn set_selection(&mut self, selection: u16) {
        assert_eq!(self.scene(), PANEL);
        while self.value(SELECTION) / 10 != selection / 10 {
            let up = self.value(SELECTION) / 10 < selection / 10;
            self.use_hotspot(if up { LEFT_UP } else { LEFT_DOWN });
        }
        while self.value(SELECTION) != selection {
            let up = self.value(SELECTION) < selection;
            self.use_hotspot(if up { RIGHT_UP } else { RIGHT_DOWN });
        }
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_imager_plays_and_erases_its_recordings() {
    let Some(mut p) = player() else {
        return;
    };
    // The panel has a look for each selection, lit or not; the imager one for nothing
    // shown, the mountain and the water. The panel is split, unseen, into three copies
    // by the selection.
    assert_eq!(p.stills_of(PANEL).len(), 200);
    assert_eq!(p.copies_of(PANEL).len(), 3);
    assert_eq!(p.disc.scene(IMAGER).unwrap().variants.len() + 1, 3);
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| [PANEL, IMAGER].contains(&original_scene(m.scene)))
        .count();
    println!("{menus} menus for the panel and the imager");
    // The water is on from the start.
    p.walk_to(IMAGER);
    assert_eq!((p.value(SELECTION), p.value(ON)), (67, 1));
    let water = p.still();
    p.use_hotspot(PLAY);
    assert_eq!((p.scene(), p.value(ON)), (IMAGER, 0));
    let off = p.still();
    assert_ne!(water, off);
    // The mountain.
    p.walk_to(PANEL);
    p.set_selection(40);
    p.walk_to(IMAGER);
    p.use_hotspot(PLAY);
    assert_eq!(p.value(ON), 1);
    assert!(p.still() != off && p.still() != water);
    // Atrus and the marker switches play as movies: the button shows the imager again.
    for selection in [8, 47] {
        p.walk_to(PANEL);
        p.set_selection(selection);
        p.walk_to(IMAGER);
        let registers = p.state.registers.gprms;
        p.use_hotspot(PLAY);
        assert_eq!((p.scene(), p.state.registers.gprms), (IMAGER, registers));
    }
    // Erasing: a first press lights the button, a digit puts the light out, and two
    // presses erase the marker switches' recording.
    p.walk_to(PANEL);
    let unlit = p.still();
    p.use_hotspot(ERASE);
    assert_eq!(p.value(ARMED), 1);
    assert_ne!(p.still(), unlit);
    p.use_hotspot(RIGHT_UP);
    p.use_hotspot(RIGHT_DOWN);
    assert_eq!((p.value(ARMED), p.value(ERASED), p.still()), (0, 0, unlit));
    p.use_hotspot(ERASE);
    p.use_hotspot(ERASE);
    assert_eq!((p.value(ARMED), p.value(ERASED)), (0, 8));
    // And the water's, which no longer turns on.
    p.set_selection(67);
    p.use_hotspot(ERASE);
    p.use_hotspot(ERASE);
    assert_eq!(p.value(ERASED), 10);
    p.walk_to(IMAGER);
    p.use_hotspot(PLAY);
    assert_eq!((p.value(ON), p.still()), (0, off));
    println!("{} keys", p.keys.len());
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_recording_is_selected_played_and_erased_only_by_a_second_press() {
    let Some(mut p) = player() else {
        return;
    };
    p.walk_to(PANEL);
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut selections = BTreeSet::new();
    let mut played = BTreeSet::new();
    let mut erased = BTreeSet::new();
    while let Some(state) = queue.pop_front() {
        let here = p.scene_in(&state);
        let selection = p.value_in(&state, SELECTION);
        let gone = p.value_in(&state, ERASED);
        if here == PANEL {
            selections.insert(selection);
        }
        for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
            let next = vm.press(state, key).unwrap();
            let there = p.scene_in(&next);
            let now = p.value_in(&next, ERASED);
            if now != gone {
                assert_eq!((here, p.value_in(&state, ARMED)), (PANEL, 1));
                let bit = RECORDINGS.iter().position(|&s| s == selection).unwrap();
                assert_eq!(now, gone | 1 << bit);
                erased.insert(bit);
            }
            if here == IMAGER && key == Key::Enter && there == IMAGER {
                let shown = picture(selection, gone);
                if p.value_in(&state, ON) != p.value_in(&next, ON) {
                    assert!([1, 2].contains(&shown), "{selection} {gone}");
                }
                played.insert(shown);
            }
            if FORECHAMBER.contains(&there.0) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    println!("{} states in the forechamber", seen.len());
    assert_eq!(selections.len(), 100);
    assert_eq!(played, BTreeSet::from([0, 1, 2, 3, 4]));
    assert_eq!(erased.len(), 4);
}
