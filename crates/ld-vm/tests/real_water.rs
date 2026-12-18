//! Channelwood's water, from the archive extracted from the real source disc, lowered
//! with state, compiled and played by `ld-vm`: the tank valve and each pipe valve, from
//! every view of its handle, open and shut; and with the water sent to each end of the
//! pipes in turn, the lever of the pump bridge and those at one end of the three
//! elevators work only with the water at them, the book room's also only with the pipe
//! bridge out, and each elevator then rides. The keys are found by walking and by
//! the buttons' hotspots, not written down. The archive is not in the repository, so
//! the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_water -- --ignored --nocapture`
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

/// `channel.dat` from the first extract stage output under `work/` that has one.
fn channel_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/channel.dat"))
        .find(|p| p.is_file())
}

/// Where Channelwood's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 4 << 16;

/// The pump bridge raised, the spiral stair's lower door open, the pipe bridge out,
/// the tank valve and the pipe valves.
const PUMP_BRIDGE: u16 = 1;
const LOWER_DOOR: u16 = 5;
const PIPE_BRIDGE: u16 = 6;
const TANK: u16 = 8;
const PIPE_VALVES: [u16; 6] = [9, 10, 11, 12, 13, 14];

/// The tank valve's card and its hotspot; the three views of each pipe valve, by valve,
/// each with its handle as hotspot 0; the pipe bridge's crank.
const TANK_CARD: u16 = 3280;
const TANK_HOTSPOT: u32 = 0;
const VALVE_VIEWS: [[u16; 3]; 6] = [
    [3326, 3327, 3328],
    [3690, 3691, 3692],
    [3729, 3730, 3731],
    [3768, 3769, 3770],
    [3807, 3808, 3809],
    [3846, 3847, 3848],
];
const HANDLE: u32 = 0;
const CRANK_CARD: u16 = 3225;
const CRANK: u32 = 0;
/// The spiral stair's lower door from inside the stairs, and the hotspot that opens it.
const STAIR_DOOR: u16 = 3552;
const OPEN_DOOR: u32 = 1;

/// The pump bridge's lever, and at one end of each elevator the lever's card, the
/// lever and the card the ride arrives on: the first, the second and the book room's.
const PUMP: u16 = 3161;
const PUMP_LEVER: u32 = 1;
const ELEVATORS: [(u16, u32, u16); 3] = [(3247, 0, 3246), (3252, 0, 3256), (3259, 0, 3262)];

/// What the water works at the end it is sent to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Pump,
    Elevator(usize),
    Nothing,
}

/// The settings of the pipe valves that send the water to each end, the pipe bridge
/// out or not, and what the water works there, in an order that walks the age: the
/// pump bridge raised opens the way to the pipe bridge and the book room's elevator,
/// and the first elevator to the upper walkway and the second elevator, and to the
/// stairs, whose lower door, once opened, keeps the way up open without it.
const ROUTES: [([u16; 6], u16, End); 8] = [
    ([0, 1, 0, 0, 0, 0], 0, End::Pump),
    ([0, 1, 1, 1, 0, 0], 0, End::Elevator(0)),
    ([1, 0, 0, 0, 0, 0], 0, End::Elevator(1)),
    ([0, 1, 1, 0, 0, 0], 0, End::Nothing),
    ([0, 1, 1, 0, 0, 0], 1, End::Elevator(2)),
    ([0, 1, 0, 0, 1, 0], 1, End::Nothing),
    ([0, 0, 0, 0, 0, 0], 1, End::Nothing),
    ([0, 0, 0, 0, 0, 1], 1, End::Pump),
];

/// Channelwood lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = channel_archive() else {
        eprintln!("skipped: no extracted channel.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("channel", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("channel").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn channel(&self, number: u16) -> u16 {
        self.value(AGE | u32::from(number))
    }

    /// Walks to the card without touching the valves or the pipe bridge, nor shutting
    /// the spiral stair's lower door once it is open (it opens only from the stairs,
    /// which the first elevator leads to); `false`, with nothing pressed, if play cannot
    /// get there so.
    fn try_walk_dry(&mut self, card: u16) -> bool {
        let door = (self.channel(LOWER_DOOR) == 1).then_some(LOWER_DOOR);
        let keep: Vec<u32> = [TANK, PIPE_BRIDGE]
            .into_iter()
            .chain(PIPE_VALVES)
            .chain(door)
            .map(|n| AGE | u32::from(n))
            .collect();
        self.try_walk_keeping(scene(card), &keep)
    }

    fn walk_dry(&mut self, card: u16) {
        assert!(
            self.try_walk_dry(card),
            "{} cannot walk to {card} with the water as it is",
            self.scene()
        );
    }

    /// Walks to the card and uses the hotspot, if the scene shows it, until `number`
    /// has `value`.
    fn set_on(&mut self, card: u16, hotspot: u32, number: u16, value: u16) {
        self.walk_dry(card);
        if self.channel(number) != value {
            self.use_hotspot(hotspot);
        }
        assert_eq!(self.channel(number), value, "{number} on {card}");
    }

    /// Opens the tank, sets the pipe valves and puts the pipe bridge out or in.
    fn route(&mut self, pipes: [u16; 6], bridge: u16) {
        self.set_on(TANK_CARD, TANK_HOTSPOT, TANK, 1);
        for ((views, valve), value) in VALVE_VIEWS.iter().zip(PIPE_VALVES).zip(pipes) {
            self.set_on(views[0], HANDLE, valve, value);
        }
        if self.channel(PIPE_BRIDGE) != bridge {
            self.set_on(CRANK_CARD, CRANK, PIPE_BRIDGE, bridge);
        }
        // Walking on may not have touched what was set.
        assert_eq!(self.channel(TANK), 1);
        assert_eq!(PIPE_VALVES.map(|v| self.channel(v)), pipes);
        assert_eq!(self.channel(PIPE_BRIDGE), bridge);
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_tank_and_each_valve_from_every_view_open_and_shut() {
    let Some(mut p) = player() else { return };
    for value in [1, 0] {
        p.set_on(TANK_CARD, TANK_HOTSPOT, TANK, value);
    }
    for (views, valve) in VALVE_VIEWS.iter().zip(PIPE_VALVES) {
        for &card in views {
            p.walk_to(scene(card));
            let before = p.channel(valve);
            p.use_hotspot(HANDLE);
            assert_eq!((p.scene(), p.channel(valve)), (scene(card), 1 - before));
        }
    }
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn each_lever_works_only_with_the_water_sent_to_it() {
    let Some(mut p) = player() else { return };
    // Each lever, the pump's first: checked with the water at it, and without.
    let mut checked = [[0; 2]; 4];
    // With the tank shut, no lever works: it only sounds.
    p.walk_dry(PUMP);
    assert!(!p.works(PUMP_LEVER));
    checked[0][0] += 1;
    for (n, (bottom, lever, _)) in ELEVATORS.into_iter().enumerate() {
        if p.try_walk_dry(bottom) {
            assert!(!p.works(lever), "{bottom}");
            checked[n + 1][0] += 1;
        }
    }
    for (pipes, bridge, end) in ROUTES {
        p.route(pipes, bridge);
        p.walk_dry(PUMP);
        let works = end == End::Pump;
        assert_eq!(p.works(PUMP_LEVER), works, "{pipes:?}");
        checked[0][usize::from(works)] += 1;
        if works {
            let raised = p.channel(PUMP_BRIDGE);
            p.use_hotspot(PUMP_LEVER);
            assert_eq!(p.channel(PUMP_BRIDGE), 1 - raised);
        }
        // The elevators play can reach with the water as it is.
        for (n, (bottom, lever, top)) in ELEVATORS.into_iter().enumerate() {
            if !p.try_walk_dry(bottom) {
                continue;
            }
            let works = end == End::Elevator(n);
            assert_eq!(p.works(lever), works, "{bottom} with {pipes:?}, {bridge}");
            checked[n + 1][usize::from(works)] += 1;
            if works {
                p.use_hotspot(lever);
                assert_eq!(p.scene(), scene(top));
            }
        }
        // Once the first elevator leads up to the stairs, open their lower door, the
        // way to the second elevator.
        if p.channel(LOWER_DOOR) == 0 && p.try_walk_dry(STAIR_DOOR) {
            p.use_hotspot(OPEN_DOOR);
            assert_eq!(p.channel(LOWER_DOOR), 1);
        }
    }
    assert!(checked.iter().flatten().all(|&n| n > 0), "{checked:?}");
    p.replays();
}
