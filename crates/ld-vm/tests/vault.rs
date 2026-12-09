//! The marker switches and the dock vault on a synthetic stack shaped like Myst Island's,
//! lowered with state, compiled and played by `ld-vm` key by key, each sequence then
//! replayed as a script from first play: the vault opens
//! when the dock switch is turned off while the seven other switches are on, and its
//! page can then be taken; it stays shut otherwise; and leaving the dock shuts it and
//! turns the dock switch back on.

mod common;

use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const TAKE_PAGE: u16 = 3;
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: the dock switch just turned off, just turned on, and the
// way out of the dock.
const SWITCH_OFF: u16 = 113;
const SWITCH_ON: u16 = 114;
const LEAVE_DOCK: u16 = 198;

// Catalogue numbers of Myst Island.
const DOCK_SWITCH: u16 = 4;
const OTHER_SWITCHES: [u16; 7] = [2, 3, 5, 6, 7, 8, 9];
const DOCK_VAULT: u16 = 41;
const HELD_PAGE: u32 = 1000;
const WHITE_PAGE: u16 = 13;

/// The vault's values.
const SHUT: u16 = 0;
const OPEN_EMPTY: u16 = 1;
const OPEN_WITH_PAGE: u16 = 2;

/// The cards: a path from which each switch's card and the dock are reached, the card of
/// each of the seven other switches (numbered as its variable), and the dock.
const PATH: u16 = 1;
const DOCK: u16 = 4;

/// The dock's hotspots: the switch, the page in the vault, and the two ways out.
const DOCK_SWITCH_HOTSPOT: u32 = 0;
const PAGE_HOTSPOT: u32 = 1;
const WAYS_OUT: [u32; 2] = [2, 3];
/// The hotspot of a switch's own card that toggles it.
const SWITCH_HOTSPOT: u32 = 0;

const ENABLED: u16 = 2;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// The stack, read as Myst Island:
///
/// - 1, the path: goes to the seven switch cards and the dock, in that order.
/// - 2, 3, 5 to 9: toggle their switch, and go back to the path.
/// - 4, the dock: the dock switch, which toggles var 4 and then calls 114 if it is now
///   on or 113 if it is now off; the white page in the vault; and two ways out, to the
///   path and to card 2, each through 198.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let mut card = |id: u16, hotspots: HotspotListBuilder| {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, 0, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
    };
    let path = (0..)
        .zip(OTHER_SWITCHES.iter().chain([&DOCK]))
        .fold(HotspotListBuilder::new(), |list, (n, &to)| {
            list.go_to(0, rect(n), to)
        });
    card(PATH, path);
    for switch in OTHER_SWITCHES {
        card(
            switch,
            HotspotListBuilder::new()
                .hotspot(
                    5,
                    ENABLED,
                    rect(0),
                    0,
                    &script(&[(TOGGLE_VARIABLE, switch, &[])]),
                )
                .go_to(0, rect(1), PATH),
        );
    }
    let flip = |handler: u16| script(&[(TOGGLE_VARIABLE, DOCK_SWITCH, &[]), (handler, 0, &[])]);
    let leave = |to: u16| script(&[(LEAVE_DOCK, 0, &[]), (CHANGE_CARD, 0, &[to, 0])]);
    card(
        DOCK,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &SwitchPayload::new(DOCK_SWITCH)
                    .sub(5, &flip(SWITCH_ON))
                    .sub(5, &flip(SWITCH_OFF))
                    .words(),
            )
            .hotspot(
                5,
                ENABLED,
                rect(1),
                0,
                &script(&[(TAKE_PAGE, DOCK_VAULT, &[803])]),
            )
            .hotspot(5, ENABLED, rect(2), 0, &leave(PATH))
            .hotspot(5, ENABLED, rect(3), 0, &leave(2)),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, PATH).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn vault(&self) -> u16 {
        self.value(DOCK_VAULT.into())
    }

    fn dock_switch(&self) -> u16 {
        self.value(DOCK_SWITCH.into())
    }

    /// Walks to each switch's card and flips it.
    fn flip(&mut self, switches: &[u16]) {
        for &switch in switches {
            self.walk_to(scene(switch));
            self.use_hotspot(SWITCH_HOTSPOT);
            assert_eq!(self.scene(), scene(switch));
        }
    }

    /// At the dock, flips its switch.
    fn flip_dock_switch(&mut self) {
        self.walk_to(scene(DOCK));
        let before = self.dock_switch();
        self.use_hotspot(DOCK_SWITCH_HOTSPOT);
        assert_eq!(self.scene(), scene(DOCK));
        assert_eq!(self.dock_switch(), 1 - before);
    }

    /// Turns the seven other switches on, and the dock switch on then off.
    fn open_vault(&mut self) {
        self.flip(&OTHER_SWITCHES);
        self.flip_dock_switch();
        assert_eq!(self.vault(), SHUT);
        self.flip_dock_switch();
    }
}

#[test]
fn turning_the_dock_switch_off_with_the_seven_others_on_opens_the_vault() {
    let mut p = player();
    p.open_vault();
    assert_eq!(p.vault(), OPEN_WITH_PAGE);
    assert_eq!(p.dock_switch(), 0);

    // The page can be taken, and put back.
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!((p.vault(), p.value(HELD_PAGE)), (OPEN_EMPTY, WHITE_PAGE));
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!((p.vault(), p.value(HELD_PAGE)), (OPEN_WITH_PAGE, 0));
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!((p.vault(), p.value(HELD_PAGE)), (OPEN_EMPTY, WHITE_PAGE));

    // Turned on again, with all eight on, the dock switch shuts it.
    p.flip_dock_switch();
    assert_eq!(p.vault(), SHUT);
    assert!(!p.try_use(PAGE_HOTSPOT), "no page while the vault is shut");
    // And off again, it opens empty: the page is held.
    p.flip_dock_switch();
    assert_eq!(p.vault(), OPEN_EMPTY);
    p.replays();
}

#[test]
fn the_vault_stays_shut_unless_the_seven_others_are_on() {
    // One switch left off, any one of them.
    for left_off in OTHER_SWITCHES {
        let mut p = player();
        let others: Vec<u16> = OTHER_SWITCHES
            .into_iter()
            .filter(|&s| s != left_off)
            .collect();
        p.flip(&others);
        for _ in 0..4 {
            p.flip_dock_switch();
            assert_eq!(p.vault(), SHUT, "switch {left_off} off");
        }
        // Turned on with the dock switch off, it still opens nothing.
        p.flip(&[left_off]);
        p.flip_dock_switch();
        assert_eq!(p.vault(), SHUT);
        p.replays();
    }

    // In every state play reaches, the vault is open only with the dock switch off and
    // the seven others on.
    let p = player();
    let states = p.every_state();
    let mut open = 0;
    for state in &states {
        if p.scene_in(state) != scene(DOCK) || p.value_in(state, DOCK_VAULT.into()) == SHUT {
            continue;
        }
        open += 1;
        assert_eq!(p.value_in(state, DOCK_SWITCH.into()), 0);
        for switch in OTHER_SWITCHES {
            assert_eq!(p.value_in(state, switch.into()), 1);
        }
    }
    assert!(open > 0);
}

#[test]
fn leaving_the_dock_shuts_the_vault_and_turns_the_dock_switch_back_on() {
    for way_out in WAYS_OUT {
        for take_page in [false, true] {
            let mut p = player();
            p.open_vault();
            if take_page {
                p.use_hotspot(PAGE_HOTSPOT);
            }
            p.use_hotspot(way_out);
            assert_ne!(p.scene(), scene(DOCK));
            assert_eq!(p.dock_switch(), 1);
            // The page taken is still held.
            let held = if take_page { WHITE_PAGE } else { 0 };
            assert_eq!(p.value(HELD_PAGE), held);
            p.walk_to(scene(DOCK));
            assert_eq!((p.vault(), p.dock_switch()), (SHUT, 1));
            // Off again, the vault opens as before.
            p.flip_dock_switch();
            let vault = if take_page {
                OPEN_EMPTY
            } else {
                OPEN_WITH_PAGE
            };
            assert_eq!(p.vault(), vault);
            p.replays();
        }
    }
}
