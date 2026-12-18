//! The tower rotation of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: the map's button steps the
//! tower through the positions whose marker switch is on, and the key plaque, the
//! window's view and the ladder-top view inside the tower follow the position. The keys
//! are found by walking to each switch and to the tower, not written down. The archive
//! is not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_tower -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{ContentHash, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The tower's state.
const TOWER: u32 = 1100;

/// The marker switches that the positions are lined up with: the variable, a card that
/// shows it and the hotspot that flips it there; cabin, dock, gears and rocket.
const SWITCHES: [(u32, u32, u32); 4] = [(2, 4184, 1), (4, 4143, 4), (6, 4292, 1), (9, 4550, 0)];

/// The painting in the library that turns the bookcase (var 0, from 1 to 0), and its
/// hotspot: the way to the tower's elevator is behind the bookcase.
const BOOKCASE: u32 = 0;
const PAINTING: SceneId = SceneId(4366);
const PAINTING_HOTSPOT: u32 = 0;

/// The map in the library and the tower on it.
const MAP: SceneId = SceneId(4378);
const TOWER_HOTSPOT: u32 = 0;
/// The key plaque inside the tower, and its way to the key.
const PLAQUE: SceneId = SceneId(4461);
const PLAQUE_HOTSPOT: u32 = 2;
/// The view from the tower's window, and from the top of the ladder.
const WINDOW: SceneId = SceneId(4458);
const LADDER: SceneId = SceneId(4476);

/// The positions, in the order the tower turns through them, with the card the plaque
/// leads to and the images drawn in the window and at the ladder top (gears shut, ship
/// sunk).
const POSITIONS: [(u16, u32, u16, u16); 4] = [
    // The gears, the dock, the cabin and the rocket.
    (2, 4448, 4472, 4477),
    (3, 4447, 4470, 4477),
    (4, 4450, 4475, 4478),
    (1, 4449, 4474, 4477),
];

/// Myst Island lowered with state, compiled and started, with how each still is made,
/// or `None` without the archive.
fn player() -> Option<(Player, BTreeMap<ContentHash, Still>)> {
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
    Some((Player::new(lowering.disc, &limits), lowering.stills))
}

impl Player {
    fn flip_switch(&mut self, (variable, card, hotspot): (u32, u32, u32)) {
        let before = self.value(variable);
        self.walk_to(SceneId(card));
        self.use_hotspot(hotspot);
        assert_eq!(self.value(variable), 1 - before, "switch {variable}");
    }

    /// The still of the menu shown.
    fn still<'a>(&self, stills: &'a BTreeMap<ContentHash, Still>) -> Option<&'a Still> {
        let menu = self.program.menu(self.state.menu).unwrap();
        stills.get(&menu.still.unwrap().hash)
    }

    /// The images drawn over the still shown.
    fn drawn(&self, stills: &BTreeMap<ContentHash, Still>) -> Vec<u16> {
        self.still(stills)
            .map(|s| s.layers.iter().map(|l| l.image.id).collect())
            .unwrap_or_default()
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_tower_turns_to_each_position_and_the_tower_follows_it() {
    let Some((mut p, stills)) = player() else {
        return;
    };

    // With every switch off, the tower has nowhere to go.
    p.walk_to(MAP);
    assert!(!p.try_use(TOWER_HOTSPOT));

    // The four switches on, then the bookcase turned to open the way to the tower.
    for switch in SWITCHES {
        p.flip_switch(switch);
    }
    p.walk_to(PAINTING);
    p.use_hotspot(PAINTING_HOTSPOT);
    assert_eq!(p.value(BOOKCASE), 0);

    // Inside the tower, at no position, the plaque leads nowhere and the window shows
    // the wall.
    p.walk_to(PLAQUE);
    assert!(!p.try_use(PLAQUE_HOTSPOT));
    p.walk_to(WINDOW);
    assert!(p.drawn(&stills).is_empty());
    println!("into the tower: {} keys", p.keys.len());

    // The tower turns through the four positions; at each, the map draws its line, the
    // plaque leads to its key and the views are its own.
    let mut map_stills = Vec::new();
    for (position, key, window, ladder) in POSITIONS {
        p.walk_to(MAP);
        p.use_hotspot(TOWER_HOTSPOT);
        assert_eq!(p.scene(), MAP);
        assert_eq!(p.value(TOWER), position);
        let map = p.still(&stills).unwrap();
        assert_eq!(map.lines.len(), 1);
        map_stills.push(map.clone());

        p.walk_to(PLAQUE);
        p.use_hotspot(PLAQUE_HOTSPOT);
        assert_eq!(p.scene(), SceneId(key));
        p.walk_to(WINDOW);
        assert_eq!(p.drawn(&stills), [window]);
        p.walk_to(LADDER);
        assert_eq!(p.drawn(&stills), [ladder]);
    }
    println!("through the four positions: {} keys", p.keys.len());

    // After the rocket, no position again: no line, and the plaque leads nowhere.
    p.walk_to(MAP);
    p.use_hotspot(TOWER_HOTSPOT);
    assert_eq!(p.value(TOWER), 0);
    assert!(p.still(&stills).unwrap().lines.is_empty());
    map_stills.dedup();
    assert_eq!(map_stills.len(), 4);
    p.walk_to(PLAQUE);
    assert!(!p.try_use(PLAQUE_HOTSPOT));
    p.replays();
}
