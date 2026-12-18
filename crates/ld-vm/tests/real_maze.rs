//! Selenitic's maze runner, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: from the age's arrival, through
//! the sound lock, to the cockpit, whose buttons reach every one of the car's 290
//! positions, turning at a place and going forward and back where the track goes, with
//! a menu for each position; the fewest moves from the entry to the exit, played out,
//! end at the exit, whose door opens onto the station beyond, the only way there; and
//! the door does nothing elsewhere. The archive is not in the repository, so the test
//! is ignored by default; run it with
//! `cargo test -p ld-vm --test real_maze -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{Button, SceneId};
use ld_mohawk::Archive;
use ld_myst::{
    BUTTON_ID_STEP, NavGraph, Stack, lower_stack_with_state, original_scene, start_card,
};
use ld_vm::State;

/// `selen.dat` from the first extract stage output under `work/` that has one.
fn selen_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/selen.dat"))
        .find(|p| p.is_file())
}

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

/// The car's position, the entry and the exit, and the positions in all.
const POSITION: u32 = AGE | 1100;
const ENTRY: u16 = 288;
const EXIT: u16 = 289;
const POSITIONS: usize = 290;

/// The cockpit, the door inside the car, the door open at the entry and at the exit,
/// and the station at the exit.
const COCKPIT: SceneId = SceneId(1191);
const DOOR: SceneId = SceneId(1177);
const AT_ENTRY: SceneId = SceneId(1179);
const AT_EXIT: SceneId = SceneId(1180);
const BEYOND: SceneId = SceneId(1061);

/// The sound lock, which opens the way down to the entry station, its sliders and its
/// button, the notes the engine opens it at, the close-ups of its sliders, and the
/// door open.
const LOCK: SceneId = SceneId(1147);
const SLIDERS: [u16; 5] = [20, 21, 22, 23, 24];
const LOCK_BUTTON: u32 = 5;
const ANSWER: [u16; 5] = [5, 9, 0, 6, 7];
const CLOSE_UPS: [SceneId; 5] = [
    SceneId(11471),
    SceneId(11472),
    SceneId(11473),
    SceneId(11474),
    SceneId(11475),
];
const LOCK_OPEN: SceneId = SceneId(1140);
/// The door's picture inside the car, which stepping in sets.
const DOOR_PICTURE: u32 = AGE | 30;

/// The cockpit's move buttons, and the door's button.
const FORWARD: u32 = 4;
const BACK: u32 = 5;
const LEFT: u32 = 6;
const RIGHT: u32 = 7;
const DOOR_BUTTON: u32 = 0;

/// Selenitic lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = selen_archive() else {
        eprintln!("skipped: no extracted selen.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("selen").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
}

impl Player {
    fn position(&self) -> u16 {
        self.value(POSITION)
    }

    /// Opens the sound lock at the engine's notes, which leads on to the maze.
    fn open_lock(&mut self) {
        self.walk_to(LOCK);
        for (place, &note) in ANSWER.iter().enumerate() {
            let hotspot = u32::try_from(place).unwrap();
            while self.value(AGE | u32::from(SLIDERS[place])) != note {
                let up = self.value(AGE | u32::from(SLIDERS[place])) > note;
                if self.scene() != CLOSE_UPS[place] {
                    self.use_hotspot(hotspot);
                }
                let half = |b: &Button| (b.rect.bottom <= 144) == up;
                assert!(self.try_use_where(|b| b.id.0 % BUTTON_ID_STEP == hotspot && half(b)));
            }
        }
        self.use_hotspot(LOCK_BUTTON);
        assert_eq!(self.scene(), LOCK_OPEN);
    }

    /// Walks to `scene` changing no state but the door's picture inside the car, so
    /// that the walk does not try every setting of the age's switches and dials.
    fn go(&mut self, scene: SceneId) {
        let keep: Vec<u32> = self
            .disc
            .variables
            .iter()
            .map(|v| v.id.0)
            .filter(|&v| v != DOOR_PICTURE)
            .collect();
        assert!(
            self.try_walk_keeping(scene, &keep),
            "{} cannot walk to {scene}",
            self.scene()
        );
    }

    /// Makes a move in the cockpit, if it shows the move's button; where it leads. A
    /// button that only sounds is no move.
    fn try_move(&mut self, hotspot: u32) -> Option<u16> {
        assert_eq!(self.scene(), COCKPIT);
        self.try_work(hotspot).then(|| {
            assert_eq!(self.scene(), COCKPIT);
            self.position()
        })
    }
}

/// Every position the cockpit's buttons reach from where play is: the state play is in
/// there, and where each move leads from it.
fn explore(p: &mut Player) -> BTreeMap<u16, (State, BTreeMap<u32, u16>)> {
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

/// The fewest moves from the entry to the exit.
fn route(maze: &BTreeMap<u16, (State, BTreeMap<u32, u16>)>) -> Vec<u32> {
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
    route
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_cockpit_s_buttons_reach_every_position() {
    let Some(mut p) = player() else { return };
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| original_scene(m.scene) == COCKPIT && m.still.is_some())
        .count();
    println!("{menus} menus for the cockpit");
    assert_eq!(menus, POSITIONS);
    // Split, unseen, into four copies by the position.
    assert_eq!(p.copies_of(COCKPIT).len(), 4);
    p.open_lock();
    p.go(COCKPIT);
    assert_eq!(p.position(), ENTRY);
    let maze = explore(&mut p);
    assert_eq!(maze.len(), POSITIONS);
    for (&at, (_, moves)) in &maze {
        match at {
            ENTRY => assert_eq!(moves.keys().copied().collect::<Vec<_>>(), [FORWARD]),
            EXIT => assert_eq!(moves.keys().copied().collect::<Vec<_>>(), [BACK]),
            _ => {
                let (left, right) = (moves[&LEFT], moves[&RIGHT]);
                assert_eq!((left / 8, right / 8), (at / 8, at / 8), "{at}");
                assert_eq!(maze[&left].1[&RIGHT], at);
                assert!(moves.contains_key(&BACK), "{at}");
            }
        }
    }
    let ways_forward = maze
        .values()
        .filter(|(_, m)| m.contains_key(&FORWARD))
        .count();
    println!("{ways_forward} positions with a way forward");
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_maze_s_route_leads_to_the_station_beyond_and_nothing_else_does() {
    let Some(mut p) = player() else { return };
    // Only the door's button leads to the door open at the exit.
    for scene in &p.disc.scenes {
        for b in &scene.buttons {
            if b.action.go_to == Some(AT_EXIT) {
                assert_eq!((scene.id, b.id.0 % BUTTON_ID_STEP), (DOOR, DOOR_BUTTON));
                assert!(b.when.is_some());
            }
        }
    }
    p.open_lock();
    p.go(COCKPIT);
    let start = p.state;
    let maze = explore(&mut p);
    let route = route(&maze);
    println!("{} moves from the entry to the exit", route.len());
    assert!(route.len() > 20);
    // Elsewhere the door stays shut.
    for (&at, (state, _)) in &maze {
        if at == ENTRY || at == EXIT {
            continue;
        }
        p.state = *state;
        p.go(DOOR);
        assert!(!p.try_use(DOOR_BUTTON) || p.scene() == DOOR, "{at}");
    }
    // At the entry it opens onto the entry's station.
    p.state = start;
    p.go(DOOR);
    p.use_hotspot(DOOR_BUTTON);
    assert_eq!(p.scene(), AT_ENTRY);
    // Played from the start, the route ends at the exit, whose door opens onto the
    // station beyond.
    let mut p = player().unwrap();
    p.open_lock();
    p.go(COCKPIT);
    for hotspot in route {
        assert!(p.try_move(hotspot).is_some());
    }
    assert_eq!(p.position(), EXIT);
    p.go(DOOR);
    p.use_hotspot(DOOR_BUTTON);
    assert_eq!(p.scene(), AT_EXIT);
    p.go(BEYOND);
    println!("to the station beyond: {} keys", p.keys.len());
    p.replays();
}
