//! The tower rotation on a synthetic stack shaped like Myst Island's, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: the map's button steps the tower through the positions whose
//! marker switch is on, in the order the game turns it, with "no position" after the
//! last, and draws the tower's line for each; and the key plaque's way to its key card,
//! the window's view and the ladder-top view follow the position, so that each key card
//! is reached only with the tower at its position.

mod common;

use std::collections::BTreeMap;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{ContentHash, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: the map's loop, and the tower's mouse-down, drag and
// mouse-up.
const MAP_LOOP: u16 = 202;
const TOWER_HANDLERS: [u16; 3] = [106, 107, 108];

// Catalogue numbers of Myst Island: the four marker switches that the positions are
// lined up with, the gears open and the ship afloat, the tower's computed views, and
// the tower's state.
const ROCKET_SWITCH: u16 = 9;
const GEARS_SWITCH: u16 = 6;
const DOCK_SWITCH: u16 = 4;
const CABIN_SWITCH: u16 = 2;
const SWITCHES: [u16; 4] = [CABIN_SWITCH, DOCK_SWITCH, GEARS_SWITCH, ROCKET_SWITCH];
const GEARS_OPEN: u16 = 40;
const SHIP_AFLOAT: u16 = 10;
const KEY_PLAQUE: u16 = 14;
const WINDOW_VIEW: u16 = 15;
const LADDER_VIEW: u16 = 16;
const TOWER: u32 = 1100;

/// The tower's values: no position, then the four in the order of the key plaques.
const NO_POSITION: u16 = 0;
const ROCKET: u16 = 1;
const GEARS: u16 = 2;
const DOCK: u16 = 3;
const CABIN: u16 = 4;

/// The cards: a path from which every other card is reached, a card for each switch
/// (numbered as its variable), the map, the key plaque, the window, the ladder top, a
/// card that opens the gears and floats the ship, and a key card for each position.
const PATH: u16 = 1;
const MAP: u16 = 10;
const PLAQUE: u16 = 11;
const WINDOW: u16 = 12;
const LADDER: u16 = 13;
const GEARS_AND_SHIP: u16 = 14;
const FIRST_KEY: u16 = 20;

/// The map's control, the plaque's way to the key cards and a switch card's toggle.
const TOWER_HOTSPOT: u32 = 0;
const PLAQUE_HOTSPOT: u32 = 0;
const SWITCH_HOTSPOT: u32 = 0;
const GEARS_HOTSPOT: u32 = 0;
const SHIP_HOTSPOT: u32 = 1;

/// The images drawn over the window and the ladder top: one per value of their
/// variable, from these IDs.
const WINDOW_IMAGES: u16 = 300;
const LADDER_IMAGES: u16 = 310;
/// The images of the map's buildings, lit, by switch.
const BUILDING_IMAGES: u16 = 200;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// An image switch on `variable` with one image per value from `first`.
fn image_switch(variable: u16, first: u16, values: u16) -> Vec<u16> {
    (first..first + values)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some(PART))
        })
        .words()
}

/// The stack, read as Myst Island:
///
/// - 1, the path: goes to every other card but the key cards.
/// - 2, 4, 6, 9: toggle their switch, and go back to the path.
/// - 10, the map: the tower, a control whose handlers are the tower's; the four
///   switches' buildings, which only the map's `INIT` handler draws; back to the path.
/// - 11, the key plaque: goes to key card 20 + the plaque shown (var 14), none at no
///   position; back to the path.
/// - 12, the window, and 13, the ladder top: an image for each view (vars 15 and 16);
///   back to the path.
/// - 14: opens the gears (var 40) and floats the ship (var 10).
/// - 21 to 24, the key cards: back to the path.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let ids = (BUILDING_IMAGES..BUILDING_IMAGES + 10)
        .chain(WINDOW_IMAGES..WINDOW_IMAGES + 7)
        .chain(LADDER_IMAGES..LADDER_IMAGES + 3);
    for id in ids {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let others = SWITCHES
        .iter()
        .chain(&[MAP, PLAQUE, WINDOW, LADDER, GEARS_AND_SHIP]);
    let path = (0..)
        .zip(others)
        .fold(HotspotListBuilder::new(), |list, (n, &to)| {
            list.go_to(0, rect(n), to)
        });
    card(PATH, path, None);
    let toggle = |variable| script(&[(TOGGLE_VARIABLE, variable, &[])]);
    for switch in SWITCHES {
        card(
            switch,
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(0), 0, &toggle(switch))
                .go_to(0, rect(1), PATH),
            None,
        );
    }
    let [down, drag, up] = TOWER_HANDLERS;
    let mut map = HotspotListBuilder::new().hotspot(
        11,
        ENABLED,
        rect(0),
        0,
        &[
            0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
        ],
    );
    for (n, switch) in (1..).zip(SWITCHES) {
        map = map.hotspot(
            8,
            0,
            rect(n),
            0,
            &SwitchPayload::new(0xFFFF)
                .images(switch)
                .image(0xFFFF, None)
                .image(BUILDING_IMAGES + switch, Some(PART))
                .words(),
        );
    }
    let map_init = CardScriptBuilder::new()
        .entry(0, MAP_LOOP, 0, &[0], None)
        .build();
    card(MAP, map.go_to(0, rect(5), PATH), Some(map_init));
    let plaque = (0..5).fold(SwitchPayload::new(KEY_PLAQUE), |p, value| {
        if value == 0 {
            p.sub(5, &[0])
        } else {
            p.sub(5, &script(&[(CHANGE_CARD, 0, &[FIRST_KEY + value, 0])]))
        }
    });
    card(
        PLAQUE,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), 0, &plaque.words())
            .go_to(0, rect(1), PATH),
        None,
    );
    for (id, variable, first, values) in [
        (WINDOW, WINDOW_VIEW, WINDOW_IMAGES, 7),
        (LADDER, LADDER_VIEW, LADDER_IMAGES, 3),
    ] {
        card(
            id,
            HotspotListBuilder::new()
                .hotspot(
                    8,
                    DRAWS_IMAGES,
                    rect(0),
                    0,
                    &image_switch(variable, first, values),
                )
                .go_to(0, rect(1), PATH),
            None,
        );
    }
    card(
        GEARS_AND_SHIP,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &toggle(GEARS_OPEN))
            .hotspot(5, ENABLED, rect(1), 0, &toggle(SHIP_AFLOAT))
            .go_to(0, rect(2), PATH),
        None,
    );
    for position in [ROCKET, GEARS, DOCK, CABIN] {
        card(
            FIRST_KEY + position,
            HotspotListBuilder::new().go_to(0, rect(0), PATH),
            None,
        );
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started, with how each still is made.
fn player() -> (Player, BTreeMap<ContentHash, Still>) {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, PATH).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    (Player::new(lowering.disc, &Limits::NATIVE), lowering.stills)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn tower(&self) -> u16 {
        self.value(TOWER)
    }

    /// Walks to each switch's card and flips it.
    fn flip(&mut self, switches: &[u16]) {
        for &switch in switches {
            self.walk_to(scene(switch));
            self.use_hotspot(SWITCH_HOTSPOT);
        }
    }

    /// At the map, turns the tower once, and returns where it stops.
    fn turn(&mut self) -> u16 {
        self.walk_to(scene(MAP));
        self.use_hotspot(TOWER_HOTSPOT);
        assert_eq!(self.scene(), scene(MAP));
        self.tower()
    }

    /// Turns the tower until it is at `position`.
    fn turn_to(&mut self, position: u16) {
        for _ in 0..5 {
            if self.tower() == position {
                return;
            }
            self.turn();
        }
        panic!("the tower does not reach {position}");
    }

    /// The still of the menu shown.
    fn still(&self) -> ContentHash {
        let menu = self.program.menu(self.state.menu).unwrap();
        menu.still.unwrap().hash
    }

    /// The image drawn over the still shown, from `first`: the value its image switch
    /// shows.
    fn shown(&self, stills: &BTreeMap<ContentHash, Still>, first: u16) -> u16 {
        let still = &stills[&self.still()];
        let [layer] = still.layers.as_slice() else {
            panic!("{still:?}");
        };
        layer.image.id - first
    }
}

#[test]
fn the_tower_steps_through_the_positions_whose_switch_is_on() {
    let (mut p, stills) = player();

    // With every switch off, the tower has nowhere to go: the map shows no button.
    p.walk_to(scene(MAP));
    assert!(!p.try_use(TOWER_HOTSPOT));

    // With all four on, it turns by angle: the gears, the dock, the cabin, the rocket,
    // then no position; the map draws a line for each position, and none without one.
    p.flip(&SWITCHES);
    let mut seen = Vec::new();
    let mut map_stills = Vec::new();
    for _ in 0..5 {
        seen.push(p.turn());
        let still = &stills[&p.still()];
        assert_eq!(still.lines.len(), usize::from(p.tower() != NO_POSITION));
        map_stills.push(p.still());
    }
    assert_eq!(seen, [GEARS, DOCK, CABIN, ROCKET, NO_POSITION]);
    map_stills.sort();
    map_stills.dedup();
    assert_eq!(map_stills.len(), 5, "a still for each position");
    p.replays();

    // Positions whose switch is off are passed over; a position reached stays while
    // its switch is turned off.
    p.flip(&[GEARS_SWITCH, CABIN_SWITCH]);
    assert_eq!(p.turn(), DOCK);
    p.flip(&[DOCK_SWITCH]);
    assert_eq!(p.tower(), DOCK);
    assert_eq!(p.turn(), ROCKET);
    assert_eq!(p.turn(), NO_POSITION);
    assert_eq!(p.turn(), ROCKET);
    p.replays();
}

#[test]
fn the_plaque_and_the_views_follow_the_position() {
    let expected = [
        // Position, its switch, the window's view, the ladder-top view.
        (ROCKET, ROCKET_SWITCH, 1, 1),
        (GEARS, GEARS_SWITCH, 2, 1),
        (DOCK, DOCK_SWITCH, 3, 1),
        (CABIN, CABIN_SWITCH, 4, 2),
    ];
    for (position, switch, window, ladder) in expected {
        let (mut p, stills) = player();
        p.flip(&[switch]);
        p.turn_to(position);
        p.walk_to(scene(PLAQUE));
        p.use_hotspot(PLAQUE_HOTSPOT);
        assert_eq!(p.scene(), scene(FIRST_KEY + position));
        p.walk_to(scene(WINDOW));
        assert_eq!(p.shown(&stills, WINDOW_IMAGES), window);
        p.walk_to(scene(LADDER));
        assert_eq!(p.shown(&stills, LADDER_IMAGES), ladder);
        // The gears open and the ship afloat change the views of the gears and the
        // dock only.
        p.walk_to(scene(GEARS_AND_SHIP));
        p.use_hotspot(GEARS_HOTSPOT);
        p.use_hotspot(SHIP_HOTSPOT);
        p.walk_to(scene(WINDOW));
        let changed = match position {
            GEARS => 6,
            DOCK => 5,
            _ => window,
        };
        assert_eq!(p.shown(&stills, WINDOW_IMAGES), changed);
        p.replays();
    }

    // At no position the plaque leads nowhere and the views show the wall.
    let (mut p, stills) = player();
    p.walk_to(scene(PLAQUE));
    assert!(!p.try_use(PLAQUE_HOTSPOT));
    p.walk_to(scene(WINDOW));
    assert_eq!(p.shown(&stills, WINDOW_IMAGES), 0);
    p.walk_to(scene(LADDER));
    assert_eq!(p.shown(&stills, LADDER_IMAGES), 0);
}

#[test]
fn each_key_card_is_reached_only_at_its_position() {
    let (p, stills) = player();
    let mut reached = BTreeMap::new();
    for state in p.every_state() {
        let card = p.scene_in(&state).0;
        let tower = p.value_in(&state, TOWER);
        if let Some(position) = card
            .checked_sub(FIRST_KEY.into())
            .filter(|&k| (1..=4).contains(&k))
        {
            assert_eq!(u32::from(tower), position, "key card {card}");
            *reached.entry(position).or_insert(0) += 1;
        }
        // The map draws the line of the tower's state.
        if card == u32::from(MAP) {
            let menu = p.program.menu(state.menu).unwrap();
            let still = &stills[&menu.still.unwrap().hash];
            assert_eq!(still.lines.len(), usize::from(tower != NO_POSITION));
        }
    }
    assert_eq!(reached.len(), 4, "every key card is reached: {reached:?}");
}
