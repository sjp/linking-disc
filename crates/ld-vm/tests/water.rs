//! Channelwood's water on a synthetic stack shaped like the age, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: the tank valve opens and shuts, and each pipe valve's handle flips
//! its valve; the levers of the pump bridge and of the three elevators work only while
//! the valves send the water to them (the book room's elevator also needs the pipe
//! bridge out); a lever that does not work from its side gives no button; and in every
//! state play reaches, no lever works without the water.

mod common;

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
use ld_vm::Key;

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD_DIRECT: u16 = 16;
const CHANGE_CARD: u16 = 34;

// Channelwood's age handlers: the tank valve opened and shut; a valve handle's
// mouse-down, drag and mouse-up from its first and second views; a working lever's,
// and one that does not work from its side; what a lever does without water, releasing
// it, the pump bridge's movie, the pipe bridge's, an elevator's ride; and the `INIT`
// handlers that name the hotspot a lever runs and the valve a handle sets.
const TANK_OPEN: u16 = 104;
const TANK_SHUT: u16 = 122;
const HANDLES: [[u16; 3]; 2] = [[111, 110, 112], [114, 113, 112]];
const LEVER: [u16; 3] = [105, 108, 128];
const DEAD_LEVER: [u16; 3] = [105, 107, 128];
const DRY: u16 = 129;
const RELEASE: u16 = 123;
const PUMP_MOVIE: u16 = 100;
const PIPE_MOVIE: u16 = 101;
const RIDE: u16 = 127;
const LEVER_INIT: u16 = 201;
const VALVE_INIT: u16 = 202;

/// Where Channelwood's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 4 << 16;

// Catalogue numbers of Channelwood: the pump bridge raised, the first elevator up, the
// water at the second elevator and at the book room's, the pipe bridge out, the water
// at the pump, the tank valve and the six pipe valves, and the water at the first
// elevator.
const PUMP_BRIDGE: u16 = 1;
const FIRST_UP: u16 = 2;
const WATER_SECOND: u16 = 3;
const WATER_BOOK_ROOM: u16 = 4;
const PIPE_BRIDGE: u16 = 6;
const WATER_PUMP: u16 = 7;
const TANK: u16 = 8;
const PIPE_VALVES: [u16; 6] = [9, 10, 11, 12, 13, 14];
const WATER_FIRST: u16 = 15;

/// The cards, numbered as in Channelwood: a junction leading to everything, the tank
/// valve, one view of each pipe valve, the pump bridge's lever and the bridge raised,
/// the pipe bridge's crank, a lever that does not work from its side, and the bottom
/// and top of each elevator: the first, the second and the book room's.
const JUNCTION: u16 = 3267;
const TANK_CARD: u16 = 3280;
const VALVE_CARDS: [u16; 6] = [3326, 3690, 3729, 3768, 3807, 3846];
const PUMP: u16 = 3161;
const PUMP_RAISED: u16 = 3164;
const PIPE_CRANK: u16 = 3225;
const DEAD: u16 = 3248;
const ELEVATORS: [(u16, u16, u16); 3] = [
    (3246, 3247, WATER_FIRST),
    (3252, 3256, WATER_SECOND),
    (3259, 3262, WATER_BOOK_ROOM),
];

/// The hotspots: the tank valve, a valve's handle, the pipe bridge's crank, and on a
/// lever's card the lever, its action (which the player cannot click) and, on the
/// pump's, the way onto the bridge.
const TANK_HOTSPOT: u32 = 0;
const HANDLE_HOTSPOT: u32 = 0;
const CRANK_HOTSPOT: u32 = 0;
const LEVER_HOTSPOT: u32 = 0;
const ACTION_HOTSPOT: u16 = 1;
const ONTO_BRIDGE: u32 = 3;

const ENABLED: u16 = 2;

/// The `n`th hotspot of a card, in rows across the picture.
fn rect(n: i16) -> [i16; 4] {
    let (column, row) = (n % 8, n / 8);
    [
        10 + 60 * column,
        20 + 110 * row,
        60 + 60 * column,
        120 + 110 * row,
    ]
}

/// A control with the handlers that also plays frames (kind 12), as the valve handles
/// and the levers are.
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    let mut words = vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ];
    words.extend([0; 6]);
    words
}

/// A lever's action: nothing but a sound without the water (`water` 0), the work
/// with it.
fn lever_action(water: u16, work: &[(u16, u16, &[u16])]) -> Vec<u16> {
    SwitchPayload::new(water)
        .sub(5, &script(&[(DRY, 0, &[1])]))
        .sub(5, &script(work))
        .words()
}

/// The stack, read as Channelwood:
///
/// - 3267, the junction: to each other card but the bridge raised and the elevators'
///   tops.
/// - 3280, the tank valve: opened (104) while shut and shut (122) while open (var 8);
///   back.
/// - the six valve cards: a handle, whose card's `INIT` 202 names its valve (vars 9 to
///   14), the views alternating between the first two sets of handlers; back.
/// - 3161, the pump: the lever, whose card's `INIT` 201 names the action, which raises
///   or lowers the bridge (var 1) with water at the pump (var 7); back; onto the
///   bridge while it is raised, to 3164, which leads back.
/// - 3225, the pipe bridge's crank: out or in (var 6); back.
/// - 3248: a lever that does not work from its side; back.
/// - each elevator's bottom and top: the lever, whose action rides to the other end
///   with water at the elevator (vars 15, 3 and 4), the first also setting var 2,
///   which its bottom's picture shows; back.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let pict = direct_pict(544, 333, &[9; 3 * 544 * 333]);
    archive = archive.resource(*b"PICT", 102, None, &pict);
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        // The first elevator's bottom shows whether its car is up.
        let view = if id == ELEVATORS[0].0 {
            CardBuilder::new().conditional_image(FIRST_UP, &[101, 102])
        } else {
            CardBuilder::new().image(101)
        };
        let view = view
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let init = |handler: u16, target: u16, variable: u16| {
        Some(
            CardScriptBuilder::new()
                .entry(target, handler, variable, &[], None)
                .build(),
        )
    };
    let mut junction = HotspotListBuilder::new();
    let ends = [TANK_CARD, PUMP, PIPE_CRANK, DEAD]
        .into_iter()
        .chain(VALVE_CARDS)
        .chain(ELEVATORS.iter().map(|e| e.0));
    for (n, to) in ends.enumerate() {
        junction = junction.go_to(0, rect(i16::try_from(n).unwrap()), to);
    }
    card(JUNCTION, junction, None);
    card(
        TANK_CARD,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &SwitchPayload::new(TANK)
                    .sub(5, &script(&[(TANK_OPEN, 0, &[])]))
                    .sub(5, &script(&[(TANK_SHUT, 0, &[])]))
                    .words(),
            )
            .go_to(0, rect(1), JUNCTION),
        None,
    );
    for (n, (id, valve)) in VALVE_CARDS.into_iter().zip(PIPE_VALVES).enumerate() {
        card(
            id,
            HotspotListBuilder::new()
                .hotspot(12, ENABLED, rect(0), 0, &control(HANDLES[n % 2]))
                .go_to(0, rect(1), JUNCTION),
            init(VALVE_INIT, 0, valve),
        );
    }
    card(
        PUMP,
        HotspotListBuilder::new()
            .hotspot(12, ENABLED, rect(0), 0, &control(LEVER))
            .hotspot(
                7,
                0,
                rect(1),
                0,
                &lever_action(
                    WATER_PUMP,
                    &[
                        (RELEASE, 0, &[0]),
                        (PUMP_MOVIE, 0, &[]),
                        (TOGGLE_VARIABLE, PUMP_BRIDGE, &[]),
                    ],
                ),
            )
            .go_to(0, rect(2), JUNCTION)
            .hotspot(
                7,
                ENABLED,
                rect(3),
                0,
                &SwitchPayload::new(PUMP_BRIDGE)
                    .sub(5, &[0])
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[PUMP_RAISED, 0])]))
                    .words(),
            ),
        init(LEVER_INIT, ACTION_HOTSPOT, 0),
    );
    card(
        PUMP_RAISED,
        HotspotListBuilder::new().go_to(0, rect(0), PUMP),
        None,
    );
    card(
        PIPE_CRANK,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(PIPE_MOVIE, 0, &[1]), (TOGGLE_VARIABLE, PIPE_BRIDGE, &[])]),
            )
            .go_to(0, rect(1), JUNCTION),
        None,
    );
    card(
        DEAD,
        HotspotListBuilder::new()
            .hotspot(12, ENABLED, rect(0), 0, &control(DEAD_LEVER))
            .go_to(0, rect(1), JUNCTION),
        None,
    );
    for (n, &(bottom, top, water)) in ELEVATORS.iter().enumerate() {
        let number = u16::try_from(n).unwrap() + 1;
        for (here, there, up) in [(bottom, top, 1), (top, bottom, 0)] {
            let (ride, to, first_up) = ([number, up], [there, 0], [up]);
            let mut work: Vec<(u16, u16, &[u16])> = vec![
                (RELEASE, 0, &[0]),
                (RIDE, 0, &ride),
                (CHANGE_CARD_DIRECT, 0, &to),
            ];
            if number == 1 {
                work.push((SET_VARIABLE, FIRST_UP, &first_up));
            }
            card(
                here,
                HotspotListBuilder::new()
                    .hotspot(12, ENABLED, rect(0), 0, &control(LEVER))
                    .hotspot(7, 0, rect(1), 0, &lever_action(water, &work))
                    .go_to(0, rect(2), JUNCTION),
                init(LEVER_INIT, ACTION_HOTSPOT, 0),
            );
        }
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("channel", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, JUNCTION).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// Where the water goes, as the age's pipes lead it, with the tank valve and the pipe
/// valves at `valves` and the pipe bridge out or not: the variable of the water at
/// what it works, if it works anything.
fn water_at(valves: [u16; 7], bridge: u16) -> Option<u16> {
    let [tank, first, second, third, fourth, fifth, sixth] = valves;
    match (tank, first, second) {
        (0, ..) => None,
        (_, 1, _) => Some(WATER_SECOND),
        (_, _, 1) => match (third, fourth, fifth) {
            (1, 1, _) => Some(WATER_FIRST),
            (1, _, _) => (bridge == 1).then_some(WATER_BOOK_ROOM),
            (_, _, 0) => Some(WATER_PUMP),
            _ => None,
        },
        _ => (sixth == 1).then_some(WATER_PUMP),
    }
}

impl Player {
    fn channel(&self, number: u16) -> u16 {
        self.value(AGE | u32::from(number))
    }

    fn channel_in(&self, state: &ld_vm::State, number: u16) -> u16 {
        self.value_in(state, AGE | u32::from(number))
    }

    fn valves_in(&self, state: &ld_vm::State) -> [u16; 7] {
        let mut valves = [self.channel_in(state, TANK); 7];
        for (place, &valve) in PIPE_VALVES.iter().enumerate() {
            valves[place + 1] = self.channel_in(state, valve);
        }
        valves
    }

    /// Opens or shuts the tank and sets each pipe valve to its value in `pipes`, and
    /// the pipe bridge out or in, going back to the junction.
    fn route(&mut self, tank: u16, pipes: [u16; 6], bridge: u16) {
        self.walk_to(scene(TANK_CARD));
        if self.channel(TANK) != tank {
            self.use_hotspot(TANK_HOTSPOT);
        }
        for ((card, valve), value) in VALVE_CARDS.into_iter().zip(PIPE_VALVES).zip(pipes) {
            self.walk_to(scene(card));
            if self.channel(valve) != value {
                self.use_hotspot(HANDLE_HOTSPOT);
            }
            assert_eq!(self.channel(valve), value);
        }
        self.walk_to(scene(PIPE_CRANK));
        if self.channel(PIPE_BRIDGE) != bridge {
            self.use_hotspot(CRANK_HOTSPOT);
        }
        self.walk_to(scene(JUNCTION));
    }
}

#[test]
fn the_tank_and_each_pipe_valve_open_and_shut() {
    let mut p = player();
    p.walk_to(scene(TANK_CARD));
    assert_eq!(p.channel(TANK), 0);
    p.use_hotspot(TANK_HOTSPOT);
    assert_eq!((p.scene(), p.channel(TANK)), (scene(TANK_CARD), 1));
    p.use_hotspot(TANK_HOTSPOT);
    assert_eq!(p.channel(TANK), 0);
    for (card, valve) in VALVE_CARDS.into_iter().zip(PIPE_VALVES) {
        p.walk_to(scene(card));
        p.use_hotspot(HANDLE_HOTSPOT);
        assert_eq!((p.scene(), p.channel(valve)), (scene(card), 1));
        p.use_hotspot(HANDLE_HOTSPOT);
        assert_eq!(p.channel(valve), 0);
    }
    // A lever that does not work from its side gives no button.
    p.walk_to(scene(DEAD));
    assert!(!p.try_use(LEVER_HOTSPOT));
    p.replays();
}

#[test]
fn each_lever_works_with_the_water_sent_to_it() {
    let mut p = player();
    // With the tank shut, nothing works.
    for &(bottom, ..) in &ELEVATORS {
        p.walk_to(scene(bottom));
        assert!(!p.try_use(LEVER_HOTSPOT), "{bottom}");
    }
    p.walk_to(scene(PUMP));
    assert!(!p.try_use(LEVER_HOTSPOT));
    // The second elevator: the first pipe valve to its side 1.
    p.route(1, [1, 0, 0, 0, 0, 0], 0);
    p.walk_to(scene(ELEVATORS[1].0));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!(p.scene(), scene(ELEVATORS[1].1));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!(p.scene(), scene(ELEVATORS[1].0));
    // The first elevator, which also records that it is up.
    p.route(1, [0, 1, 1, 1, 0, 0], 0);
    p.walk_to(scene(ELEVATORS[0].0));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!((p.scene(), p.channel(FIRST_UP)), (scene(ELEVATORS[0].1), 1));
    // The book room's: the water stops at the pipe bridge until it is out.
    p.route(1, [0, 1, 1, 0, 0, 0], 0);
    p.walk_to(scene(ELEVATORS[2].0));
    assert!(!p.try_use(LEVER_HOTSPOT));
    p.route(1, [0, 1, 1, 0, 0, 0], 1);
    p.walk_to(scene(ELEVATORS[2].0));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!(p.scene(), scene(ELEVATORS[2].1));
    // The pump, from the left: the bridge rises and can be crossed.
    p.route(1, [0, 0, 0, 0, 0, 1], 0);
    p.walk_to(scene(PUMP));
    assert!(!p.try_use(ONTO_BRIDGE));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!((p.scene(), p.channel(PUMP_BRIDGE)), (scene(PUMP), 1));
    p.use_hotspot(ONTO_BRIDGE);
    assert_eq!(p.scene(), scene(PUMP_RAISED));
    // And from the right, lowering it again.
    p.route(1, [0, 1, 0, 0, 0, 0], 0);
    p.walk_to(scene(PUMP));
    p.use_hotspot(LEVER_HOTSPOT);
    assert_eq!(p.channel(PUMP_BRIDGE), 0);
    p.replays();
}

#[test]
fn no_lever_works_without_the_water_in_any_state() {
    let p = player();
    let vm = p.vm();
    let mut worked = [0; 4];
    let mut settings = std::collections::BTreeSet::new();
    for state in p.every_state() {
        let here = p.scene_in(&state);
        let valves = p.valves_in(&state);
        settings.insert(valves);
        let water = water_at(valves, p.channel_in(&state, PIPE_BRIDGE));
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            let there = p.scene_in(&next);
            for (place, &(bottom, top, needs)) in ELEVATORS.iter().enumerate() {
                let ride = (here, there) == (scene(bottom), scene(top))
                    || (here, there) == (scene(top), scene(bottom));
                if ride {
                    assert_eq!(water, Some(needs), "{here} with {valves:?}");
                    worked[place] += 1;
                }
            }
            if here == scene(PUMP)
                && there == here
                && p.channel_in(&next, PUMP_BRIDGE) != p.channel_in(&state, PUMP_BRIDGE)
            {
                assert_eq!(water, Some(WATER_PUMP), "{valves:?}");
                worked[3] += 1;
            }
        }
    }
    assert_eq!(settings.len(), 128);
    assert!(worked.iter().all(|&n| n > 0), "{worked:?}");
}
