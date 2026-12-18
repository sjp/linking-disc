//! Stoneship's generator and compass rose, from the archive extracted from the real
//! source disc, lowered with state, compiled and played by `ld-vm`: from the age's
//! arrival the pump drains the lighthouse, the chest is emptied through its valve and
//! floats up with the lighthouse flooded again, its key unlocks the trapdoor, and the
//! generator's handle at the top turns the power on; with the tunnels drained, a side
//! door opens only with the power on, and the compass rose's buttons work only then: a
//! wrong one makes the power fail, until the handle is used again, and the right one
//! lights the ship's chamber, which opens the way through the ship's cabin to the book
//! back to Myst Island. The archive is not in the repository, so the test is ignored by
//! default; run it with
//! `cargo test -p ld-vm --test real_power -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{Button, Effect, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

/// `stone.dat` from the first extract stage output under `work/` that has one.
fn stone_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/stone.dat"))
        .find(|p| p.is_file())
}

/// Where Stoneship's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 1 << 16;

/// The power (off, on, failed), the ship's chamber light, a side door open, the key's
/// place (held 1), the trapdoor (open 1) and the part of the island drained.
const POWER: u32 = AGE | 14;
const LIGHT: u32 = AGE | 16;
const SIDE_DOOR: u32 = AGE | 15;
const KEY: u32 = AGE | 8;
const TRAPDOOR: u32 = AGE | 5;
const PUMP: u32 = AGE | 1100;
const ON: u16 = 1;
const FAILED: u16 = 2;

/// The cards: the pump, the chest's valve, the chest, the trapdoor, the generator, the
/// battery, a side door in the tunnels, the compass rose (zoomed into from the tunnel's
/// end), the ship's cabin's door, the cabin, the book on its table, its close-up and the
/// linking book.
const PUMP_CARD: SceneId = SceneId(2185);
const VALVE: SceneId = SceneId(2132);
const CHEST: SceneId = SceneId(2138);
const TRAPDOOR_CARD: SceneId = SceneId(2143);
const GENERATOR: SceneId = SceneId(2161);
const BATTERY: SceneId = SceneId(2160);
const SIDE_DOOR_CARD: SceneId = SceneId(2289);
const ROSE: SceneId = SceneId(2314 << 16 | 2111);
const CABIN_DOOR: SceneId = SceneId(2226);
const CABIN: SceneId = SceneId(2081);
const BOOK: SceneId = SceneId(2080);
const BOOK_CLOSE_UP: SceneId = SceneId(2055);
const LINKING_BOOK: SceneId = SceneId(2056);

/// The hotspots: the pump's buttons for the lighthouse, the brothers' tunnels and the
/// ship's cabin's tunnel; the valve; the chest's lid and its key; the trapdoor's lock
/// and the trapdoor; the generator's handle; the side door; the cabin's door, the way
/// on to the book, raising it, and the book.
const LIGHTHOUSE_BUTTON: u32 = 0;
const TUNNELS_BUTTON: u32 = 1;
const CABIN_TUNNEL_BUTTON: u32 = 2;
const VALVE_HANDLE: u32 = 0;
const LID: u32 = 0;
const KEY_IN_CHEST: u32 = 5;
const LOCK: u32 = 0;
const TRAPDOOR_HOTSPOT: u32 = 2;
const HANDLE: u32 = 0;
const SIDE_DOOR_BUTTON: u32 = 1;
const OPEN_CABIN_DOOR: u32 = 4;
const TO_BOOK: u32 = 0;
const RAISE_BOOK: u32 = 1;
const BOOK_HOTSPOT: u32 = 0;
/// The compass rose's buttons.
const ROSE_BUTTONS: u32 = 32;

/// Stoneship lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = stone_archive() else {
        eprintln!("skipped: no extracted stone.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("stone", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("stone").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
}

/// Whether a button sets `variable` to `value`.
fn sets(button: &Button, variable: u32, value: u16) -> bool {
    button.action.effects.iter().any(|e| {
        matches!(e, Effect::Set { variable: v, value: k } if *v == VariableId(variable) && *k == value)
    })
}

impl Player {
    /// Walks to `scene` changing no state of the age.
    fn go(&mut self, scene: SceneId) {
        let keep: Vec<u32> = self.disc.variables.iter().map(|v| v.id.0).collect();
        assert!(
            self.try_walk_keeping(scene, &keep),
            "{} cannot walk to {scene}",
            self.scene()
        );
    }

    /// Uses a button of the pump.
    fn pump(&mut self, button: u32) {
        self.go(PUMP_CARD);
        self.use_hotspot(button);
    }

    /// Charges the battery at the generator.
    fn charge(&mut self) {
        self.go(GENERATOR);
        self.use_hotspot(HANDLE);
        assert_eq!(self.value(POWER), ON);
    }

    /// The compass rose's buttons shown that do something: without the power they
    /// only click.
    fn rose_buttons(&self) -> usize {
        (0..ROSE_BUTTONS).filter(|&n| self.works(n)).count()
    }

    /// Reaches the generator from the arrival: drains the lighthouse, empties the chest
    /// through its valve, floods the lighthouse so the chest floats, takes the key and
    /// unlocks and opens the trapdoor.
    fn climb_the_lighthouse(&mut self) {
        self.pump(LIGHTHOUSE_BUTTON);
        self.go(VALVE);
        self.use_hotspot(VALVE_HANDLE);
        self.use_hotspot(VALVE_HANDLE);
        self.pump(LIGHTHOUSE_BUTTON);
        self.go(CHEST);
        self.use_hotspot(LID);
        self.use_hotspot(KEY_IN_CHEST);
        assert_eq!(self.value(KEY), 1);
        self.go(TRAPDOOR_CARD);
        self.use_hotspot(LOCK);
        self.use_hotspot(TRAPDOOR_HOTSPOT);
        assert_eq!(self.value(TRAPDOOR), 1);
        self.go(GENERATOR);
    }
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn the_compass_rose_works_only_with_the_power_on() {
    let Some(mut p) = player() else { return };
    p.climb_the_lighthouse();
    // The battery's light changes with the power.
    p.go(BATTERY);
    let dark = p.state.menu;
    p.charge();
    p.go(BATTERY);
    assert_ne!(p.state.menu, dark);
    // The tunnels drained, the side door opens with the power on, on the way to the
    // compass rose; the power stays on.
    p.pump(TUNNELS_BUTTON);
    assert_eq!(p.value(POWER), ON);
    p.go(SIDE_DOOR_CARD);
    p.use_hotspot(SIDE_DOOR_BUTTON);
    assert_eq!(p.value(SIDE_DOOR), 1);
    p.go(ROSE);
    assert_eq!(p.rose_buttons(), 32);
    // A wrong button makes the power fail, and then none works.
    assert!(p.try_use_where(|b| sets(b, POWER, FAILED)));
    assert_eq!(p.scene(), ROSE);
    assert_eq!((p.value(POWER), p.value(LIGHT)), (FAILED, 0));
    assert_eq!(p.rose_buttons(), 0);
    // Charged again, the right button lights the ship's chamber.
    p.charge();
    p.go(ROSE);
    assert_eq!(p.rose_buttons(), 32);
    assert!(p.try_use_where(|b| sets(b, LIGHT, 1)));
    assert_eq!((p.value(POWER), p.value(LIGHT)), (ON, 1));
    // The lit chamber opens the way through the cabin to the book back to Myst Island.
    p.pump(CABIN_TUNNEL_BUTTON);
    assert_eq!(p.value(PUMP), 1);
    p.go(CABIN_DOOR);
    p.use_hotspot(OPEN_CABIN_DOOR);
    p.go(CABIN);
    p.use_hotspot(TO_BOOK);
    assert_eq!(p.scene(), BOOK);
    p.use_hotspot(RAISE_BOOK);
    p.use_hotspot(BOOK_HOTSPOT);
    assert_eq!(p.scene(), BOOK_CLOSE_UP);
    p.go(LINKING_BOOK);
    println!("{}", p.replays());
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn the_cabin_s_book_needs_the_chamber_lit() {
    let Some(mut p) = player() else { return };
    // With the chamber dark, the cabin shows no way on to the book.
    p.pump(CABIN_TUNNEL_BUTTON);
    p.go(CABIN_DOOR);
    p.use_hotspot(OPEN_CABIN_DOOR);
    p.go(CABIN);
    assert!(!p.shows(TO_BOOK));
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn the_compass_rose_has_a_few_looks() {
    let Some(p) = player() else { return };
    // The chains that play the buttons' clicks are not looks, nor are the menus that
    // play the music's cue over a look as play arrives (the rose has no motion).
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| m.scene == ROSE && m.clips.is_empty())
        .count();
    println!("compass rose: {menus} menus");
    assert!(menus <= 6, "{menus}");
}
