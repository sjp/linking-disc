//! Selenitic's maze runner on a synthetic stack shaped like the age, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: the cockpit's buttons move the car through the engine's
//! table, a look for each position, turning at a place and going forward and back
//! between places only where the track goes; every position is reached from the entry,
//! the exit among them, and only by the maze's route; and the door button opens onto
//! the station at the entry and at the exit, and does nothing elsewhere.

mod common;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::State;

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

// Selenitic's age handlers: a move, named by the variable word; the hint sound; the
// door button; and the cockpit's entry handlers.
const MOVE: u16 = 100;
const HINT: u16 = 101;
const DOOR_HANDLER: u16 = 110;
const COCKPIT_INIT: [(u16, u16); 5] = [(9, 200), (1, 201), (8, 202), (7, 205), (6, 206)];
// The script opcode that sets a variable.
const SET_VARIABLE: u16 = 1;

// Catalogue numbers of Selenitic: the window, the compass, the hint light, the door's
// button's picture and the door open, the forward, turning and back lights, and the car's position.
const WINDOW: u16 = 7;
const COMPASS: u16 = 25;
const HINT_LIGHT: u16 = 27;
const DOOR_PICTURE: u16 = 29;
const DOOR_OPEN: u16 = 30;
const FORWARD_LIT: u16 = 31;
const TURNS_LIT: u16 = 32;
const BACK_LIT: u16 = 33;
const POSITION: u16 = 1100;
/// The entry and the exit, and the positions in all.
const ENTRY: u16 = 288;
const EXIT: u16 = 289;
const POSITIONS: usize = 290;

/// The cards, numbered as in Selenitic: the station at the entry, inside the car, the
/// door, the cockpit, the door open at the entry and at the exit, and the station at
/// the exit.
const STATION: u16 = 1010;
const INSIDE: u16 = 1182;
const DOOR: u16 = 1177;
const COCKPIT: u16 = 1191;
const AT_ENTRY: u16 = 1179;
const AT_EXIT: u16 = 1180;
const BEYOND: u16 = 1061;

/// The cockpit's hotspots: the moves, the hint button and the compass.
const FORWARD: u32 = 4;
const BACK: u32 = 5;
const LEFT: u32 = 6;
const RIGHT: u32 = 7;
const HINT_BUTTON: u32 = 8;
/// The door's button.
const DOOR_BUTTON: u32 = 0;

/// The images: the card, and one for each value an image list shows.
const CARD_IMAGE: u16 = 101;
const FIRST_PART: u16 = 1192;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;

/// An image list on `variable` of `count` parts, each a picture of its own.
fn parts(payload: SwitchPayload, variable: u16, first: u16, count: u16) -> SwitchPayload {
    (first..first + count).fold(payload.images(variable), |p, id| {
        p.image(id, Some([0, 0, 20, 10]))
    })
}

/// A move button: a switch on its light, nothing at 0 and the move at 1, drawn by the
/// light.
fn move_button(light: u16, step: u16, first: u16) -> Vec<u16> {
    let payload = SwitchPayload::new(light)
        .sub(5, &script(&[]))
        .sub(5, &script(&[(MOVE, step, &[])]));
    parts(payload, light, first, 2).words()
}

/// The stack, read as Selenitic:
///
/// - 1010, the station at the entry: into the car.
/// - 1182, inside the car: to the door and to the cockpit, and back out; the door's
///   picture (var 30).
/// - 1191, the cockpit: back inside; the window (var 7); the four moves (handler 100,
///   switched on vars 31, 33 and 32); the hint button (101); the compass (var 25);
///   `INIT` 200, 201, 202, 205 and 206.
/// - 1177, the door: its button (handler 110 with the exit's and the entry's cards,
///   then var 30 set), and back inside.
/// - 1179 and 1180, the door open at the entry and at the exit: out to the station, or
///   back inside.
/// - 1061, the station at the exit: into the car.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for id in FIRST_PART..FIRST_PART + 30 {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 10, &[shade; 3 * 20 * 10]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(CARD_IMAGE)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let ahead = [200, 100, 300, 200];
    let left = [0, 0, 100, 332];
    let right = [444, 0, 544, 332];
    card(
        STATION,
        HotspotListBuilder::new().go_to(0, ahead, INSIDE),
        None,
    );
    card(
        BEYOND,
        HotspotListBuilder::new().go_to(0, ahead, INSIDE),
        None,
    );
    let door_picture = parts(SwitchPayload::new(0xFFFF), DOOR_OPEN, FIRST_PART + 26, 2).words();
    card(
        INSIDE,
        HotspotListBuilder::new()
            .go_to(2, right, DOOR)
            .go_to(0, ahead, COCKPIT)
            .go_to(1, left, STATION)
            .hotspot(8, DRAWS_IMAGES, [455, 148, 544, 332], 0, &door_picture),
        None,
    );
    let shown = ENABLED | DRAWS_IMAGES;
    let mut init = CardScriptBuilder::new();
    for (target, handler) in COCKPIT_INIT {
        init = init.entry(target, handler, 0, &[], None);
    }
    let window = parts(SwitchPayload::new(0xFFFF), WINDOW, FIRST_PART, 4).words();
    let hint = parts(
        SwitchPayload::new(0xFFFF).sub(5, &script(&[(HINT, 0, &[])])),
        HINT_LIGHT,
        FIRST_PART + 4,
        2,
    )
    .words();
    let compass = parts(SwitchPayload::new(0xFFFF), COMPASS, FIRST_PART + 6, 9).words();
    card(
        COCKPIT,
        HotspotListBuilder::new()
            .go_to(2, right, INSIDE)
            .hotspot(8, DRAWS_IMAGES, [200, 26, 340, 166], 0, &window)
            .go_to(1, left, INSIDE)
            .go_to(1, [0, 0, 90, 332], INSIDE)
            .hotspot(
                8,
                shown,
                [200, 188, 335, 215],
                0,
                &move_button(FORWARD_LIT, 0, FIRST_PART + 15),
            )
            .hotspot(
                8,
                shown,
                [196, 243, 336, 275],
                0,
                &move_button(BACK_LIT, 3, FIRST_PART + 17),
            )
            .hotspot(
                8,
                shown,
                [198, 213, 262, 236],
                0,
                &move_button(TURNS_LIT, 1, FIRST_PART + 19),
            )
            .hotspot(
                8,
                shown,
                [277, 213, 341, 236],
                0,
                &move_button(TURNS_LIT, 2, FIRST_PART + 21),
            )
            .hotspot(8, shown, [152, 214, 176, 238], 0, &hint)
            .hotspot(8, DRAWS_IMAGES, [359, 219, 393, 230], 0, &compass),
        Some(init.build()),
    );
    let door_button = SwitchPayload::new(0xFFFF)
        .sub(
            5,
            &script(&[
                (DOOR_HANDLER, 0, &[AT_EXIT, AT_ENTRY, 0]),
                (SET_VARIABLE, DOOR_OPEN, &[1]),
            ]),
        )
        .images(DOOR_PICTURE)
        .image(CARD_IMAGE, None)
        .image(FIRST_PART + 28, Some([0, 0, 20, 10]))
        .words();
    card(
        DOOR,
        HotspotListBuilder::new()
            .hotspot(8, ENABLED, [129, 136, 161, 168], 0, &door_button)
            .go_to(1, left, INSIDE),
        None,
    );
    card(
        AT_ENTRY,
        HotspotListBuilder::new()
            .go_to(0, ahead, STATION)
            .go_to(1, left, INSIDE),
        None,
    );
    card(
        AT_EXIT,
        HotspotListBuilder::new()
            .go_to(0, ahead, BEYOND)
            .go_to(1, left, INSIDE),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, STATION).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

fn variable(number: u16) -> u32 {
    AGE | u32::from(number)
}

impl Player {
    fn position(&self) -> u16 {
        self.value(variable(POSITION))
    }

    /// Makes a move in the cockpit, if it shows the move's button; where it leads.
    fn try_move(&mut self, hotspot: u32) -> Option<u16> {
        assert_eq!(self.scene(), scene(COCKPIT));
        self.try_use(hotspot).then(|| {
            assert_eq!(self.scene(), scene(COCKPIT));
            self.position()
        })
    }
}

/// Every position the cockpit's buttons reach from the entry: the state play is in
/// there, and where each move leads from it.
fn explore(p: &mut Player) -> BTreeMap<u16, (State, BTreeMap<u32, u16>)> {
    p.walk_to(scene(COCKPIT));
    assert_eq!(p.position(), ENTRY);
    let mut seen = BTreeMap::new();
    let mut queue = VecDeque::from([p.state]);
    while let Some(state) = queue.pop_front() {
        p.state = state;
        let at = p.position();
        if seen.contains_key(&at) {
            continue;
        }
        let mut moves = BTreeMap::new();
        for hotspot in [FORWARD, BACK, LEFT, RIGHT] {
            p.state = state;
            if let Some(to) = p.try_move(hotspot) {
                assert_ne!(to, at, "{at}: a move shown leads nowhere");
                moves.insert(hotspot, to);
                queue.push_back(p.state);
            }
        }
        seen.insert(at, (state, moves));
    }
    seen
}

#[test]
fn the_cockpit_s_buttons_move_the_car_through_the_maze() {
    let mut p = player();
    let maze = explore(&mut p);
    assert_eq!(maze.len(), POSITIONS);
    for (&at, (_, moves)) in &maze {
        match at {
            // At the entry only forward, at the exit only back.
            ENTRY => assert_eq!(moves.keys().copied().collect::<Vec<_>>(), [FORWARD]),
            EXIT => assert_eq!(moves.keys().copied().collect::<Vec<_>>(), [BACK]),
            _ => {
                // Turning stays at the place, and left undoes right.
                let (left, right) = (moves[&LEFT], moves[&RIGHT]);
                assert_eq!((left / 8, right / 8), (at / 8, at / 8), "{at}");
                assert_eq!(maze[&left].1[&RIGHT], at);
                // Back always leads somewhere; forward does where the track goes.
                assert!(moves.contains_key(&BACK), "{at}");
            }
        }
    }
    // Eight turns right go round the place's headings.
    let mut at = 0;
    for _ in 0..8 {
        at = maze[&at].1[&RIGHT];
    }
    assert_eq!(at, 0);
    // Some places have no way forward at some headings.
    assert!(maze.values().any(|(_, m)| !m.contains_key(&FORWARD)));
    // The car's position is the age's: entering it again starts at the entry.
    let life = &p
        .disc
        .variable(VariableId(variable(POSITION)))
        .unwrap()
        .life;
    assert!(
        matches!(life, Life::Local(scenes) if scenes.len() > 5),
        "{life:?}"
    );
}

#[test]
fn the_exit_is_reached_from_the_entry_only_by_the_maze_s_route() {
    let mut p = player();
    // Walking alone never leaves the car at the other station.
    assert!(!p.try_walk_keeping(scene(BEYOND), &[variable(POSITION)]));
    let maze = explore(&mut p);
    // The fewest moves from the entry to the exit.
    let mut way: BTreeMap<u16, Option<(u16, u32)>> = BTreeMap::from([(ENTRY, None)]);
    let mut queue = VecDeque::from([ENTRY]);
    while let Some(at) = queue.pop_front() {
        for (&hotspot, &to) in &maze[&at].1 {
            if let Entry::Vacant(e) = way.entry(to) {
                e.insert(Some((at, hotspot)));
                queue.push_back(to);
            }
        }
    }
    let mut route = Vec::new();
    let mut at = EXIT;
    while let Some((from, hotspot)) = way[&at] {
        route.push(hotspot);
        at = from;
    }
    route.reverse();
    assert!(route.len() > 20, "{route:?}");
    // Played from the start, the route ends at the exit, where the door opens onto the
    // station beyond.
    let mut p = player();
    p.walk_to(scene(COCKPIT));
    for hotspot in route {
        assert!(p.try_move(hotspot).is_some());
    }
    assert_eq!(p.position(), EXIT);
    p.walk_to(scene(DOOR));
    p.use_hotspot(DOOR_BUTTON);
    assert_eq!(p.scene(), scene(AT_EXIT));
    assert_eq!(p.value(variable(DOOR_OPEN)), 1);
    p.walk_to(scene(BEYOND));
    p.replays();
}

#[test]
fn the_door_opens_only_at_the_entry_and_the_exit() {
    let mut p = player();
    let maze = explore(&mut p);
    let positions: BTreeSet<u16> = maze.keys().copied().collect();
    for at in positions {
        p.state = maze[&at].0;
        p.walk_to(scene(DOOR));
        assert_eq!(p.position(), at);
        let shown = p.try_use(DOOR_BUTTON);
        match at {
            ENTRY => assert_eq!(p.scene(), scene(AT_ENTRY)),
            EXIT => assert_eq!(p.scene(), scene(AT_EXIT)),
            // Elsewhere the button sets the door's variable, as the game's script
            // does, but the door stays shut.
            _ => assert!(!shown || p.scene() == scene(DOOR), "{at}"),
        }
    }
}

#[test]
fn the_cockpit_has_a_look_for_each_position() {
    let p = player();
    // The cockpit is split, unseen, into four copies by the position, each with a
    // quarter of the looks.
    let menus = |of: SceneId| {
        p.program
            .menus()
            .filter(|(_, m)| m.scene == of && m.still.is_some())
            .count()
    };
    let copies = p.copies_of(scene(COCKPIT));
    assert_eq!(copies.len(), 4);
    assert_eq!(copies.iter().map(|c| menus(c.id)).sum::<usize>(), POSITIONS);
    assert!(copies.iter().all(|c| menus(c.id) < 98));
    // The forward, back and turning buttons of every position, the most a look shows
    // being a few.
    let buttons: usize = copies.iter().map(|c| c.buttons.len()).sum();
    assert!(buttons > 36);
    let most = p
        .program
        .menus()
        .filter(|(_, m)| copies.iter().any(|c| c.id == m.scene))
        .map(|(_, m)| m.buttons.len())
        .max()
        .unwrap();
    assert!(most <= 8, "{most}");
    let _ = HINT_BUTTON;
}

#[test]
fn every_move_plays_its_passage_s_movies_each_written_once() {
    let p = player();
    let copies = p.copies_of(scene(COCKPIT));
    let moves: Vec<&ld_ir::Button> = copies
        .iter()
        .flat_map(|c| &c.buttons)
        .filter(|b| [FORWARD, BACK, LEFT, RIGHT].contains(&(b.id.0 % ld_myst::BUTTON_ID_STEP)))
        // Those shown at some position: splitting the cockpit leaves some parts shown
        // at none.
        .filter(|b| {
            (0..POSITIONS as u16).any(|at| {
                b.when
                    .as_ref()
                    .is_none_or(|c| c.holds(&|v| if v.0 == variable(POSITION) { at } else { 0 }))
            })
        })
        .collect();
    assert!(moves.len() > POSITIONS);
    // Every move plays its movies in the window: a turn one, a move forward or back
    // the passage's, after turning round for some moves back.
    for b in &moves {
        let hotspot = b.id.0 % ld_myst::BUTTON_ID_STEP;
        let n = b.action.clips.len();
        match hotspot {
            LEFT | RIGHT => assert_eq!(n, 1, "{b:?}"),
            _ => assert!((1..=5).contains(&n), "{b:?}"),
        }
    }
    // The engine plays 33 of its 36 movies; each is one clip, however many moves play
    // it.
    let movies: BTreeSet<_> = moves
        .iter()
        .flat_map(|b| &b.action.clips)
        .map(|c| c.media.hash)
        .collect();
    assert_eq!(movies.len(), 33);
}
