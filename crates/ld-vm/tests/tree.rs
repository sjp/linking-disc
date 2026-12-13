//! The cabin's boiler and the tree elevator on a synthetic stack shaped like Myst
//! Island's, lowered with state, compiled and played by `ld-vm` key by key, each
//! sequence then replayed as a script from first play: a match taken from the box is
//! struck and lights the pilot, and goes out on leaving the cabin; the valve wheels turn
//! the valve a step at a time, in the cabin and under the tree; the tree moves one
//! position per press of its picture, up while the pilot is lit and the pressure above
//! the balance, down otherwise; its alcove is entered only at the island's level or at
//! the bottom, and so only through a lit pilot and the right pressure; the pressure
//! release takes the tree down no lower than the island; and every position of the tree
//! is reached, inside the alcove as well.

mod common;

use std::collections::BTreeSet;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::{FindingKind, Key, Options, State, check, checkpoint_codes, component_options};

// Opcodes.
const SET_VARIABLE: u16 = 1;
const ENABLE_HOTSPOTS: u16 = 19;
const DISABLE_HOTSPOTS: u16 = 20;
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: leaving the cabin, the matchbox's and the pilot's hover
// areas (enter and leave), the boiler's and the basement's valve wheels and the
// pressure release (mouse down, drag and mouse up), and the tree cards' `INIT`
// handlers.
const LEAVE_CABIN: u16 = 169;
const MATCHBOX: [u16; 2] = [181, 182];
const PILOT_LIGHT: [u16; 2] = [185, 147];
const BOILER_OPEN: [u16; 3] = [146, 148, 149];
const BOILER_SHUT: [u16; 3] = [150, 148, 151];
const BASEMENT_OPEN: [u16; 3] = [153, 152, 154];
const BASEMENT_SHUT: [u16; 3] = [155, 152, 156];
const RELEASE: [u16; 3] = [128, 167, 168];
const TREE_CARD: u16 = 216;
const TREE_ENTRY: u16 = 217;

// Catalogue numbers of Myst Island: the match, the tree, the way out of the tree, the
// pilot, the valve's picture, the boiler lit, and the valve.
const MATCH: u32 = 70;
const TREE: u32 = 72;
const WAY_OUT: u16 = 95;
const PILOT: u32 = 98;
const VALVE_PICTURE: u16 = 99;
const BOILER_LIT: u16 = 305;
const VALVE: u32 = 1118;

const MATCH_HELD: u16 = 0;
const MATCH_LIT: u16 = 1;
const NO_MATCH: u16 = 2;
/// The valve fully open, the pressure that holds the tree, the tree at the top and at
/// the island's level, where the release stops it.
const VALVE_OPEN: u16 = 25;
const BALANCED: u16 = 12;
const TREE_TOP: u16 = 12;
const ISLAND: u16 = 4;

/// The cards, numbered as on Myst Island: the cabin with the boiler, the boiler, the
/// cabin's door, the safe and the matches in it; the tree from the island, the alcove
/// inside it and the view from it up high; the chamber under the tree, the valve there
/// and the book room.
const CABIN: u16 = 4097;
const BOILER: u16 = 4098;
const DOOR: u16 = 4099;
const SAFE: u16 = 4100;
const MATCHES: u16 = 4103;
const TREE_OUTSIDE: u16 = 4601;
const ALCOVE: u16 = 4630;
const LOOKOUT: u16 = 4632;
const CHAMBER: u16 = 4641;
const BASEMENT: u16 = 4642;
const BOOK_ROOM: u16 = 4647;

/// The hotspots: the matchbox's side and the match on the matches' card; the pilot and
/// the valve wheels on the boiler's; the way into the alcove and the tree's picture
/// from the island; the release, the lookout, the way out and the tree's picture in the
/// alcove; and the valve wheels, the way into the alcove and the tree's picture under
/// the tree.
const STRIKE: u32 = 2;
const TAKE_MATCH: u32 = 4;
const PILOT_HOTSPOT: u32 = 0;
const SHUT_WHEEL: u32 = 1;
const OPEN_WHEEL: u32 = 2;
const INTO_ALCOVE: u32 = 0;
const TREE_PICTURE: u32 = 1;
const RELEASE_HOTSPOT: u32 = 0;
const TO_LOOKOUT: u32 = 1;
const ALCOVE_WAY_OUT: u32 = 2;
const ALCOVE_TREE: u32 = 3;
const BASEMENT_SHUT_WHEEL: u32 = 0;
const BASEMENT_OPEN_WHEEL: u32 = 1;
const BASEMENT_INTO_ALCOVE: u32 = 2;
const BASEMENT_TREE: u32 = 3;

/// The images of the tree, one per position, the valve and the pilot.
const TREE_IMAGES: u16 = 1000;
const VALVE_IMAGES: u16 = 1100;
const PILOT_IMAGES: u16 = 1200;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// A control with the handlers (kind 11).
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ]
}

/// An image switch on `variable` with one image per value from `first`.
fn image_switch(variable: u16, first: u16, values: u16) -> Vec<u16> {
    (first..first + values)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some(PART))
        })
        .words()
}

fn go(to: u16) -> Vec<u16> {
    script(&[(CHANGE_CARD, 0, &[to, 0])])
}

/// The stack, read as Myst Island:
///
/// - 4097, the cabin: to the boiler and to the door; the pilot's picture (var 98).
/// - 4098, the boiler: the pilot, a hover area (147 on leaving); the valve's shut and
///   open wheels; the valve's picture (var 99) and the fire (var 305); back.
/// - 4099, the door: out to the tree (handler 169 first); to the safe and the cabin.
/// - 4100, the safe, open: to the matches, and back to the door.
/// - 4103, the matches: back to the cabin, the safe and the door; the side of the box,
///   a hover area (182 on leaving); a match taken while none is held (var 70), enabled
///   by the box's lid, whose script sets no variable.
/// - 4601, the tree from the island: the way into the alcove, disabled in the data and
///   enabled by `INIT` 217 at the island's level; the tree's picture (var 72), the
///   target of `INIT` 216; back to the cabin's door.
/// - 4630, the alcove: the release; the lookout, enabled by 217 from 6 up; the way out
///   by var 95 (to the chamber at the bottom, to the island at its level); the tree's
///   picture.
/// - 4632, the lookout: back into the alcove; the tree's picture.
/// - 4641, the chamber: to the basement valve and to the book room.
/// - 4642, under the tree: the valve's wheels; the way into the alcove, enabled by 217
///   at the bottom; the tree's picture; back to the chamber.
/// - 4647, the book room: back to the chamber.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let ids = (TREE_IMAGES..TREE_IMAGES + 13)
        .chain(VALVE_IMAGES..VALVE_IMAGES + 6)
        .chain(PILOT_IMAGES..PILOT_IMAGES + 4);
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
    let tree_picture = image_switch(TREE as u16, TREE_IMAGES, 13);
    card(
        CABIN,
        HotspotListBuilder::new()
            .go_to(0, rect(0), BOILER)
            .go_to(0, rect(1), DOOR)
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(2),
                0,
                &image_switch(PILOT as u16, PILOT_IMAGES, 2),
            ),
        None,
    );
    card(
        BOILER,
        HotspotListBuilder::new()
            .hotspot(13, 0, rect(0), 0, &PILOT_LIGHT)
            .hotspot(11, ENABLED, rect(1), 0, &control(BOILER_SHUT))
            .hotspot(11, ENABLED, rect(2), 0, &control(BOILER_OPEN))
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(3),
                0,
                &image_switch(VALVE_PICTURE, VALVE_IMAGES, 6),
            )
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(4),
                0,
                &image_switch(BOILER_LIT, PILOT_IMAGES + 2, 2),
            )
            .go_to(0, rect(5), CABIN),
        None,
    );
    card(
        DOOR,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(LEAVE_CABIN, 0, &[]), (CHANGE_CARD, 0, &[TREE_OUTSIDE, 0])]),
            )
            .go_to(0, rect(1), SAFE)
            .go_to(0, rect(2), CABIN),
        None,
    );
    card(
        SAFE,
        HotspotListBuilder::new()
            .go_to(0, rect(0), MATCHES)
            .go_to(0, rect(1), DOOR),
        None,
    );
    card(
        MATCHES,
        HotspotListBuilder::new()
            .go_to(0, rect(0), CABIN)
            .go_to(0, rect(1), SAFE)
            .hotspot(13, 0, rect(2), 0, &MATCHBOX)
            .go_to(0, rect(3), DOOR)
            .hotspot(
                7,
                0,
                rect(4),
                0,
                &SwitchPayload::new(MATCH as u16)
                    .sub(5, &[0])
                    .sub(5, &script(&[(DISABLE_HOTSPOTS, 0, &[1, 0xFFFF])]))
                    .sub(5, &script(&[(SET_VARIABLE, MATCH as u16, &[MATCH_HELD])]))
                    .words(),
            )
            .hotspot(
                5,
                ENABLED,
                rect(5),
                0,
                &script(&[
                    (DISABLE_HOTSPOTS, 0, &[1, 0xFFFF]),
                    (ENABLE_HOTSPOTS, 0, &[1, 4]),
                ]),
            ),
        None,
    );
    let init = |picture: u16, entry: Option<(u16, [u16; 2])>| {
        let mut script = CardScriptBuilder::new().entry(picture, TREE_CARD, 0, &[], None);
        if let Some((target, range)) = entry {
            script = script.entry(target, TREE_ENTRY, 0, &range, None);
        }
        Some(script.build())
    };
    card(
        TREE_OUTSIDE,
        HotspotListBuilder::new()
            .hotspot(5, 0, rect(0), 0, &go(ALCOVE))
            .hotspot(8, DRAWS_IMAGES, rect(1), 0, &tree_picture)
            .go_to(0, rect(2), DOOR),
        init(1, Some((0, [ISLAND, ISLAND]))),
    );
    card(
        ALCOVE,
        HotspotListBuilder::new()
            .hotspot(11, ENABLED, rect(0), 0, &control(RELEASE))
            .hotspot(3, 0, rect(1), LOOKOUT, &[])
            .hotspot(
                7,
                ENABLED,
                rect(2),
                0,
                &SwitchPayload::new(WAY_OUT)
                    .sub(5, &go(CHAMBER))
                    .sub(5, &go(TREE_OUTSIDE))
                    .sub(5, &[0])
                    .words(),
            )
            .hotspot(8, DRAWS_IMAGES, rect(3), 0, &tree_picture),
        init(3, Some((1, [6, TREE_TOP]))),
    );
    card(
        LOOKOUT,
        HotspotListBuilder::new().go_to(4, rect(0), ALCOVE).hotspot(
            8,
            DRAWS_IMAGES,
            rect(1),
            0,
            &tree_picture,
        ),
        init(1, None),
    );
    card(
        CHAMBER,
        HotspotListBuilder::new()
            .go_to(0, rect(0), BASEMENT)
            .go_to(0, rect(1), BOOK_ROOM),
        None,
    );
    card(
        BASEMENT,
        HotspotListBuilder::new()
            .hotspot(11, ENABLED, rect(0), 0, &control(BASEMENT_SHUT))
            .hotspot(11, ENABLED, rect(1), 0, &control(BASEMENT_OPEN))
            .hotspot(5, 0, rect(2), 0, &go(ALCOVE))
            .hotspot(8, DRAWS_IMAGES, rect(3), 0, &tree_picture)
            .go_to(0, rect(4), CHAMBER),
        init(3, Some((2, [0, 0]))),
    );
    card(
        BOOK_ROOM,
        HotspotListBuilder::new().go_to(0, rect(0), CHAMBER),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, CABIN).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// Where the tree goes in the game as time passes, from `tree` with `pressure`, no
/// lower than `floor`.
fn moved(pressure: u16, tree: u16, floor: u16) -> u16 {
    if pressure > BALANCED && tree < TREE_TOP {
        tree + 1
    } else if pressure < BALANCED && tree > floor {
        tree - 1
    } else {
        tree
    }
}

impl Player {
    fn tree(&self) -> u16 {
        self.value(TREE)
    }

    fn pressure_in(&self, state: &State) -> u16 {
        if self.value_in(state, PILOT) == 1 {
            self.value_in(state, VALVE)
        } else {
            0
        }
    }

    /// Takes a match, strikes it and lights the pilot with it.
    fn light_pilot(&mut self) {
        self.walk_to(scene(MATCHES));
        self.use_hotspot(TAKE_MATCH);
        assert_eq!(self.value(MATCH), MATCH_HELD);
        self.use_hotspot(STRIKE);
        assert_eq!(self.value(MATCH), MATCH_LIT);
        self.walk_to(scene(BOILER));
        self.use_hotspot(PILOT_HOTSPOT);
        assert_eq!((self.value(PILOT), self.value(MATCH)), (1, NO_MATCH));
    }

    /// Turns the valve with the wheels of the card shown until it is at `value`.
    fn set_valve(&mut self, shut: u32, open: u32, value: u16) {
        while self.value(VALVE) < value {
            self.use_hotspot(open);
        }
        while self.value(VALVE) > value {
            self.use_hotspot(shut);
        }
    }

    /// Presses the tree's picture until the tree is at `position`.
    fn wait_for(&mut self, picture: u32, position: u16) {
        for _ in 0..=TREE_TOP {
            if self.tree() == position {
                return;
            }
            self.use_hotspot(picture);
        }
        panic!("the tree never comes to {position}");
    }
}

#[test]
fn the_match_lights_the_pilot_and_goes_out_on_leaving_the_cabin() {
    let mut p = player();
    assert_eq!((p.value(MATCH), p.value(PILOT)), (NO_MATCH, 0));
    p.walk_to(scene(BOILER));
    assert!(!p.try_use(PILOT_HOTSPOT), "no match");
    p.walk_to(scene(MATCHES));
    assert!(!p.try_use(STRIKE), "no match held");
    p.use_hotspot(TAKE_MATCH);
    assert!(!p.try_use(TAKE_MATCH), "one at a time");
    p.walk_to(scene(BOILER));
    assert!(!p.try_use(PILOT_HOTSPOT), "not struck");
    // Leaving the cabin drops it.
    p.walk_to(scene(TREE_OUTSIDE));
    assert_eq!(p.value(MATCH), NO_MATCH);
    // Struck, it stays lit until it lights the pilot, or the player leaves.
    p.walk_to(scene(MATCHES));
    p.use_hotspot(TAKE_MATCH);
    p.use_hotspot(STRIKE);
    p.walk_to(scene(TREE_OUTSIDE));
    assert_eq!(p.value(MATCH), NO_MATCH);
    p.light_pilot();
    p.replays();
}

#[test]
fn the_tree_takes_the_player_down_to_the_book_room_and_back() {
    let mut p = player();
    // The tree sinks with the pilot out, and the valve alone does not raise it.
    p.walk_to(scene(BOILER));
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, VALVE_OPEN);
    assert!(!p.try_use(OPEN_WHEEL), "fully open");
    p.walk_to(scene(TREE_OUTSIDE));
    assert!(!p.try_use(TREE_PICTURE), "the tree stays at the bottom");
    assert!(!p.try_use(INTO_ALCOVE));
    p.light_pilot();
    // Above the balance it rises; the alcove is open at the island's level only.
    p.walk_to(scene(TREE_OUTSIDE));
    for position in 1..=ISLAND + 1 {
        p.use_hotspot(TREE_PICTURE);
        assert_eq!(p.tree(), position);
        if position == ISLAND {
            p.use_hotspot(INTO_ALCOVE);
            assert_eq!(p.scene(), scene(ALCOVE));
            p.walk_to(scene(TREE_OUTSIDE));
        } else {
            assert!(!p.try_use(INTO_ALCOVE), "{position}");
        }
    }
    // Below the balance it sinks; caught at the island's level, it takes the player
    // down to the chamber.
    p.walk_to(scene(BOILER));
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, BALANCED);
    p.walk_to(scene(TREE_OUTSIDE));
    assert!(!p.try_use(TREE_PICTURE), "in balance");
    p.walk_to(scene(BOILER));
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, BALANCED - 1);
    p.walk_to(scene(TREE_OUTSIDE));
    p.wait_for(TREE_PICTURE, ISLAND);
    p.use_hotspot(INTO_ALCOVE);
    p.use_hotspot(ALCOVE_TREE);
    assert_eq!(p.tree(), ISLAND - 1);
    assert!(!p.try_use(ALCOVE_WAY_OUT), "between floors");
    p.wait_for(ALCOVE_TREE, 0);
    p.use_hotspot(ALCOVE_WAY_OUT);
    assert_eq!(p.scene(), scene(CHAMBER));
    p.walk_to(scene(BOOK_ROOM));
    // Under the tree, the valve raises it again; from the bottom it can be entered.
    p.walk_to(scene(BASEMENT));
    p.set_valve(BASEMENT_SHUT_WHEEL, BASEMENT_OPEN_WHEEL, BALANCED + 1);
    p.use_hotspot(BASEMENT_INTO_ALCOVE);
    p.wait_for(ALCOVE_TREE, ISLAND);
    p.use_hotspot(ALCOVE_WAY_OUT);
    assert_eq!(p.scene(), scene(TREE_OUTSIDE));
    p.replays();
}

#[test]
fn the_release_takes_the_tree_down_no_lower_than_the_island() {
    let mut p = player();
    p.light_pilot();
    p.set_valve(SHUT_WHEEL, OPEN_WHEEL, VALVE_OPEN);
    p.walk_to(scene(TREE_OUTSIDE));
    p.wait_for(TREE_PICTURE, ISLAND);
    p.use_hotspot(INTO_ALCOVE);
    assert!(!p.try_use(RELEASE_HOTSPOT), "at the island already");
    assert!(!p.try_use(TO_LOOKOUT));
    p.wait_for(ALCOVE_TREE, TREE_TOP);
    assert!(!p.try_use(ALCOVE_TREE), "at the top");
    p.use_hotspot(TO_LOOKOUT);
    assert_eq!(p.scene(), scene(LOOKOUT));
    p.walk_to(scene(ALCOVE));
    for position in (ISLAND..TREE_TOP).rev() {
        p.use_hotspot(RELEASE_HOTSPOT);
        assert_eq!(p.tree(), position);
    }
    assert!(!p.try_use(RELEASE_HOTSPOT));
    p.use_hotspot(ALCOVE_WAY_OUT);
    assert_eq!(p.scene(), scene(TREE_OUTSIDE));
    p.replays();
}

#[test]
fn the_alcove_needs_a_lit_pilot_and_every_position_is_reached() {
    let p = player();
    let vm = p.vm();
    let mut positions = BTreeSet::new();
    let mut in_alcove = BTreeSet::new();
    let mut lookout = BTreeSet::new();
    let mut entered = 0;
    for state in p.every_state() {
        let here = p.scene_in(&state);
        let tree = p.value_in(&state, TREE);
        positions.insert(tree);
        if here == scene(ALCOVE) {
            assert_eq!(p.value_in(&state, PILOT), 1);
            in_alcove.insert(tree);
        }
        if here == scene(LOOKOUT) {
            lookout.insert(tree);
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            let there = p.scene_in(&next);
            let from_outside = [TREE_OUTSIDE, BASEMENT].map(scene).contains(&here);
            if there == scene(ALCOVE) && from_outside {
                // Into the alcove: from the island at its level, from below at the
                // bottom.
                let at = if here == scene(TREE_OUTSIDE) {
                    ISLAND
                } else {
                    0
                };
                assert_eq!(tree, at, "from {here}");
                entered += 1;
            }
            if p.value_in(&next, PILOT) > p.value_in(&state, PILOT) {
                assert_eq!(p.value_in(&state, MATCH), MATCH_LIT);
                assert_eq!(here, scene(BOILER));
            }
            let after = p.value_in(&next, TREE);
            let tree_cards = [TREE_OUTSIDE, ALCOVE, LOOKOUT, BASEMENT].map(scene);
            if after == tree || key != Key::Enter || !tree_cards.contains(&here) {
                continue;
            }
            // The tree moves one position, as time moves it in the game: the release
            // with the pressure off, no lower than the island; otherwise with the
            // pressure.
            let menu = p.program.menu(state.menu).unwrap();
            let source = menu.button(state.button).unwrap().source;
            let released = here == scene(ALCOVE) && source.0 == RELEASE_HOTSPOT;
            let to = if released {
                moved(0, tree, ISLAND)
            } else {
                moved(p.pressure_in(&state), tree, 0)
            };
            assert_eq!(after, to, "{here} {source}");
            let picture = match here {
                _ if here == scene(ALCOVE) => ALCOVE_TREE,
                _ if here == scene(BASEMENT) => BASEMENT_TREE,
                _ => TREE_PICTURE,
            };
            assert!(released || source.0 % ld_myst::BUTTON_ID_STEP == picture);
        }
    }
    let all: BTreeSet<u16> = (0..=TREE_TOP).collect();
    assert_eq!(positions, all);
    assert_eq!(in_alcove, all);
    assert_eq!(lookout, (6..=TREE_TOP).collect());
    assert!(entered > 0);
}

#[test]
fn explored_by_components_the_alcove_always_has_a_way_out() {
    // The disc's screens keep the values of every look of the scene they are shown
    // from; coming back, they must not put the tree between the bottom and the island
    // with the pressure in balance, which play never gives inside the alcove.
    let p = player();
    let base = Options {
        codes: checkpoint_codes(&p.disc),
        allow: [
            FindingKind::UnusedMenu,
            FindingKind::UnreachableMenu,
            FindingKind::UnconfirmedMenu,
        ]
        .into(),
        ..Options::default()
    };
    let options = component_options(&p.disc, &Limits::NATIVE, &base).unwrap();
    let report = check(&p.program, &options);
    let stuck: Vec<_> = report
        .findings
        .iter()
        .chain(&report.allowed)
        .filter(|f| f.kind() == FindingKind::NoWayOut)
        .collect();
    assert!(stuck.is_empty(), "{stuck:?}");
    assert!(report.passed(), "{:?}", report.findings);
}
