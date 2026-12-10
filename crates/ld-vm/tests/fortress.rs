//! Mechanical's fortress rotation on a synthetic stack shaped like the age, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: the rotation room's speed lever turns the fortress to the
//! next of its four directions per press, going round, and its brake does nothing; the
//! stairs out of the fortress lead to the island the direction faces, and from each
//! island play can turn the fortress to every direction; the doorway shows the big cog
//! at one direction only; the simulator's levers keep nothing; and in every state play
//! reaches, every direction is reached and the stairs lead to its island alone.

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
use ld_vm::Key;

// Opcodes.
const CHANGE_CARD: u16 = 34;

// Mechanical's age handlers: the rotation room's speed lever and brake, by their
// mouse-down, drag and mouse-up, and its `INIT`; the simulator's levers and its two
// `INIT` handlers.
const SPEED_LEVER: [u16; 3] = [109, 110, 111];
const BRAKE: [u16; 3] = [112, 113, 114];
const ROOM_INIT: u16 = 205;
const SIMULATOR_LEVERS: [[u16; 3]; 2] = [[115, 116, 117], [118, 119, 120]];
const SIMULATOR_START: u16 = 209;
const SIMULATOR_INIT: u16 = 206;

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

// Catalogue numbers of Mechanical: the fortress's direction, and the big cog shown
// (computed from it).
const DIRECTION: u16 = 5;
const COG_SHOWN: u16 = 6;

/// The directions, and the one at which the doorway shows the big cog.
const DIRECTIONS: u16 = 4;
const COG_DIRECTION: u16 = 0;

/// The cards, numbered as in Mechanical: the fortress by its stairs, the way up to the
/// rotation room, the room, a doorway, the simulator, and the foot of the stairs on
/// each of the four islands, by direction.
const STAIRS: u16 = 6137;
const LANDING: u16 = 6155;
const ROOM: u16 = 6156;
const DOORWAY: u16 = 6126;
const SIMULATOR: u16 = 6044;
const ISLANDS: [u16; 4] = [6146, 6144, 6145, 6147];

/// The hotspots: the stairs out, the room's levers, the simulator's.
const STAIRS_OUT: u32 = 0;
const SPEED_HOTSPOT: u32 = 1;
const BRAKE_HOTSPOT: u32 = 2;
const SIMULATOR_HOTSPOTS: [u32; 2] = [1, 2];

/// The doorway's pictures of the cog, shown and not.
const COG_IMAGES: u16 = 1000;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// A control with the handlers that also plays frames (kind 12), as the levers are.
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    let mut words = vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ];
    words.extend([0; 6]);
    words
}

/// The stack, read as Mechanical:
///
/// - 6137, the fortress by its stairs: a switch on var 5 down the stairs to the island
///   the fortress faces; up to the landing; to the doorway.
/// - 6155, the landing: back to the stairs, and into the room.
/// - 6156, the rotation room: back to the landing; the speed lever and the brake,
///   controls whose handlers are the room's; its `INIT` calls 205.
/// - 6126, the doorway: the big cog drawn by var 6; back to the stairs.
/// - 6146, 6144, 6145 and 6147, the islands: back up the stairs, and from the first to
///   the simulator.
/// - 6044, the simulator: back to the first island; its two levers; its `INIT` calls
///   209 and 206.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for id in COG_IMAGES..COG_IMAGES + 2 {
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
    let down_the_stairs = ISLANDS
        .iter()
        .fold(SwitchPayload::new(DIRECTION), |p, &island| {
            p.sub(5, &script(&[(CHANGE_CARD, 0, &[island, 0])]))
        })
        .words();
    card(
        STAIRS,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), 0, &down_the_stairs)
            .go_to(0, rect(1), LANDING)
            .go_to(0, rect(2), DOORWAY),
        None,
    );
    card(
        LANDING,
        HotspotListBuilder::new()
            .go_to(0, rect(0), STAIRS)
            .go_to(0, rect(1), ROOM),
        None,
    );
    card(
        ROOM,
        HotspotListBuilder::new()
            .go_to(0, rect(0), LANDING)
            .hotspot(12, ENABLED, rect(1), 0, &control(SPEED_LEVER))
            .hotspot(12, ENABLED, rect(2), 0, &control(BRAKE)),
        Some(
            CardScriptBuilder::new()
                .entry(0, ROOM_INIT, 0, &[6156, 7156, 8156, 9156], None)
                .build(),
        ),
    );
    card(
        DOORWAY,
        HotspotListBuilder::new().go_to(0, rect(0), STAIRS).hotspot(
            8,
            DRAWS_IMAGES,
            rect(1),
            0,
            &SwitchPayload::new(0xFFFF)
                .images(COG_SHOWN)
                .image(COG_IMAGES, Some(PART))
                .image(COG_IMAGES + 1, Some(PART))
                .words(),
        ),
        None,
    );
    for (n, &island) in ISLANDS.iter().enumerate() {
        let mut hotspots = HotspotListBuilder::new().go_to(0, rect(0), STAIRS);
        if n == 0 {
            hotspots = hotspots.go_to(0, rect(1), SIMULATOR);
        }
        card(island, hotspots, None);
    }
    card(
        SIMULATOR,
        HotspotListBuilder::new()
            .go_to(0, rect(0), ISLANDS[0])
            .hotspot(12, ENABLED, rect(1), 0, &control(SIMULATOR_LEVERS[0]))
            .hotspot(12, ENABLED, rect(2), 0, &control(SIMULATOR_LEVERS[1])),
        Some(
            CardScriptBuilder::new()
                .entry(1, SIMULATOR_START, 0, &[], None)
                .entry(
                    0,
                    SIMULATOR_INIT,
                    0,
                    &[6044, 7044, 8044, 9044, 10044, 11044],
                    None,
                )
                .build(),
        ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, STAIRS).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    assert_eq!(lowering.report.state.as_ref().unwrap().actions_unknown, 0);
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

impl Player {
    fn direction(&self) -> u16 {
        self.value(AGE | u32::from(DIRECTION))
    }

    /// Walks to the room and turns the fortress until it faces `direction`.
    fn turn_to(&mut self, direction: u16) {
        self.walk_to(scene(ROOM));
        while self.direction() != direction {
            self.use_hotspot(SPEED_HOTSPOT);
        }
    }
}

#[test]
fn the_speed_lever_turns_the_fortress_a_direction_at_a_time() {
    let mut p = player();
    p.walk_to(scene(ROOM));
    assert_eq!(p.direction(), 0);
    for step in 1..=2 * DIRECTIONS {
        p.use_hotspot(SPEED_HOTSPOT);
        assert_eq!((p.scene(), p.direction()), (scene(ROOM), step % DIRECTIONS));
    }
    // The brake has no button of its own.
    assert!(!p.shows(BRAKE_HOTSPOT));
    p.replays();
}

#[test]
fn the_stairs_follow_the_direction_and_each_direction_is_reached_from_each() {
    let mut p = player();
    for from in 0..DIRECTIONS {
        for to in 0..DIRECTIONS {
            p.turn_to(from);
            p.walk_to(scene(STAIRS));
            p.use_hotspot(STAIRS_OUT);
            assert_eq!(p.scene(), scene(ISLANDS[usize::from(from)]));
            p.turn_to(to);
            p.walk_to(scene(STAIRS));
            p.use_hotspot(STAIRS_OUT);
            assert_eq!(p.scene(), scene(ISLANDS[usize::from(to)]));
        }
    }
    p.replays();
}

#[test]
fn the_doorway_shows_the_cog_at_one_direction() {
    let mut p = player();
    let mut menus = Vec::new();
    for direction in 0..DIRECTIONS {
        p.turn_to(direction);
        p.walk_to(scene(DOORWAY));
        menus.push(p.state.menu);
    }
    // One look with the cog, at its direction, and one without, at every other.
    let cog = usize::from(COG_DIRECTION);
    for (direction, menu) in menus.iter().enumerate() {
        assert_eq!(*menu == menus[cog], direction == cog, "{direction}");
    }
    assert_eq!(menus.iter().collect::<BTreeSet<_>>().len(), 2);
    let doorway = p.disc.scene(scene(DOORWAY)).unwrap();
    assert_eq!(doorway.variants.len(), 1);
    p.replays();
}

#[test]
fn the_simulator_keeps_nothing() {
    let mut p = player();
    p.walk_to(scene(SIMULATOR));
    for hotspot in SIMULATOR_HOTSPOTS {
        assert!(!p.shows(hotspot));
    }
    let simulator = p.disc.scene(scene(SIMULATOR)).unwrap();
    assert!(simulator.on_enter.is_empty());
    assert_eq!(p.direction(), 0);
    p.replays();
}

#[test]
fn every_direction_is_reached_and_the_stairs_lead_to_its_island_alone() {
    let p = player();
    let vm = p.vm();
    let mut directions = BTreeSet::new();
    let mut landed = BTreeSet::new();
    for state in p.every_state() {
        let direction = p.value_in(&state, AGE | u32::from(DIRECTION));
        directions.insert(direction);
        if p.scene_in(&state) != scene(STAIRS) {
            continue;
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if let Some(island) = ISLANDS.iter().position(|&c| p.scene_in(&next) == scene(c)) {
                assert_eq!(island, usize::from(direction));
                landed.insert(island);
            }
        }
    }
    assert_eq!(directions.len(), usize::from(DIRECTIONS));
    assert_eq!(landed.len(), ISLANDS.len());
}
