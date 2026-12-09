//! The marker switches and the dock vault of Myst Island, from the archive extracted
//! from the real source disc, lowered with state, compiled and played by `ld-vm`: the
//! vault opens when the dock switch is turned off while the seven other switches are
//! on, and its page can then be taken; it stays shut otherwise; and leaving the dock
//! shuts it and turns the dock switch back on. The keys are found by walking to each
//! switch, not written down. The clock tower's switch is behind the clock tower's
//! puzzle, which the lowering does not carry yet, so the test copies the switch's
//! hotspot onto the card in front of the clock tower before lowering. The archive is
//! not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_vault -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

// Variables.
const DOCK_SWITCH: u32 = 4;
const DOCK_VAULT: u32 = 41;
const HELD_PAGE: u32 = 1000;
const WHITE_PAGE: u16 = 13;

/// The clock tower's switch: its card and hotspot, and the card in front of the clock
/// tower, on the shore, that its copy is put on.
const CLOCK_TOWER_SWITCH: (u16, u16) = (4018, 3);
const SHORE: u16 = 4003;

/// The marker switches but the dock's and the clock tower's: the variable, a card that
/// shows it and the hotspot that flips it there.
const SWITCHES: [(u32, u32, u32); 6] = [
    (2, 4184, 1),
    (5, 4218, 3),
    (6, 4292, 1),
    (7, 4178, 1),
    (8, 4730, 3),
    (9, 4550, 0),
];

/// The dock, its switch and the page in the vault.
const DOCK: SceneId = SceneId(4143);
const DOCK_SWITCH_HOTSPOT: u32 = 4;
const PAGE_HOTSPOT: u32 = 2;
/// The dock's ways out that the vault's state does not hide.
const WAYS_OUT: [u32; 3] = [1, 5, 6];

/// The flag of a hotspot enabled when its card is shown.
const ENABLED: u16 = 2;

const SHUT: u16 = 0;
const OPEN_EMPTY: u16 = 1;
const OPEN_WITH_PAGE: u16 = 2;

/// Myst Island, with the clock tower's switch copied onto the shore, lowered with state,
/// compiled and started, with the clock tower's switch as [`SWITCHES`] gives the others,
/// or `None` without the archive.
fn player() -> Option<(Player, (u32, u32, u32))> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let mut stack = Stack::read("myst", &mut archive).unwrap();
    let (card, index) = CLOCK_TOWER_SWITCH;
    let mut copy = stack.cards[&card].hotspots[usize::from(index)].clone();
    let shore = stack.cards.get_mut(&SHORE).unwrap();
    let copy_index = u16::try_from(shore.hotspots.len()).unwrap();
    copy.record.index = copy_index;
    copy.record.flags |= ENABLED;
    shore.hotspots.push(copy);
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack_with_state(&stack, &graph, &mut archive)
        .unwrap()
        .disc;
    // Some scenes have more menus than a titleset holds until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        ..Limits::NATIVE
    };
    let clock_tower = (3, SHORE.into(), copy_index.into());
    Some((Player::new(disc, &limits), clock_tower))
}

impl Player {
    fn flip_switch(&mut self, (variable, card, hotspot): (u32, u32, u32)) {
        let before = self.value(variable);
        self.walk_to(SceneId(card));
        self.use_hotspot(hotspot);
        assert_eq!(self.value(variable), 1 - before, "switch {variable}");
    }

    fn flip_dock_switch(&mut self) {
        let before = self.value(DOCK_SWITCH);
        self.walk_to(DOCK);
        self.use_hotspot(DOCK_SWITCH_HOTSPOT);
        assert_eq!(self.scene(), DOCK);
        assert_eq!(self.value(DOCK_SWITCH), 1 - before);
    }

    fn vault(&self) -> u16 {
        self.value(DOCK_VAULT)
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_dock_vault_opens_only_with_the_seven_other_switches_on() {
    let Some((mut p, clock_tower)) = player() else {
        return;
    };

    // With the clock tower's switch off, the dock switch opens nothing, whether the
    // others are on or one more is off.
    for &switch in &SWITCHES[1..] {
        p.flip_switch(switch);
    }
    for _ in 0..2 {
        p.flip_dock_switch();
        assert_eq!(p.vault(), SHUT);
    }
    p.flip_switch(SWITCHES[0]);

    // With the seven on, turning the dock switch on then off opens the vault with the
    // page, which can be taken.
    p.flip_switch(clock_tower);
    p.flip_dock_switch();
    assert_eq!(p.vault(), SHUT);
    p.flip_dock_switch();
    assert_eq!(p.vault(), OPEN_WITH_PAGE);
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!((p.vault(), p.value(HELD_PAGE)), (OPEN_EMPTY, WHITE_PAGE));
    println!("to the page: {} keys", p.keys.len());
    p.replays();

    // Each way out shuts the vault and turns the dock switch back on; off again, the
    // vault opens empty, as the page is held.
    for way_out in WAYS_OUT {
        p.use_hotspot(way_out);
        assert_ne!(p.scene(), DOCK);
        assert_eq!(p.value(DOCK_SWITCH), 1);
        assert_eq!(p.value(HELD_PAGE), WHITE_PAGE);
        p.walk_to(DOCK);
        assert_eq!(p.vault(), SHUT);
        p.flip_dock_switch();
        assert_eq!(p.vault(), OPEN_EMPTY);
    }
    p.replays();
}
