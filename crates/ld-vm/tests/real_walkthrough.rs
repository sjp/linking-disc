//! The whole game played through to each of its endings by key scripts, from the
//! archives extracted from the real source disc: every age lowered with its state into
//! one disc, compiled and played by `ld-vm` as the build compiles it.
//!
//! The way to the good ending goes from the dock through every age. A page from each
//! age, and the library's, fill the blue book, which is then complete; on arriving in
//! each age, and in D'ni, and in the library once the book is complete, the code the
//! pause menu shows is typed on the title menu's keypad after starting again, and play
//! carries on from where the code puts it with the progress as it was. With every
//! marker switch on, the dock's vault gives the white page, the fireplace opens at its
//! pattern onto the green book, and in D'ni Atrus takes the page, comes back, and his
//! book links home. The other endings are short ways from the dock: D'ni without the
//! white page, and each fireplace page given to its brother's book.
//!
//! The keys are found by goals (walking to cards, using their hotspots, setting each
//! puzzle to its answer), not written down. Each ending's keys are written as a script
//! under `work/walkthrough/` (derived from the game data, so never committed) and
//! replayed from the file on the disc compiled for each standard. The archives are not
//! in the repository, so the test is ignored by default; run it with
//! `cargo test --release -p ld-vm --test real_walkthrough -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;
use std::time::Instant;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::{AdjacencyOverrides, Limits, allocate, compile};
use ld_ir::{Button, Disc, Effect, Life, SceneId, VariableId, VideoStandard};
use ld_mohawk::Archive;
use ld_myst::{Age, BUTTON_ID_STEP, NavGraph, Stack, lower_game_with_movies, start_card};
use ld_vm::Vm;

/// The ages in the order the build lowers them, Myst Island first.
const AGES: [&str; 6] = ["myst", "stone", "mechan", "selen", "channel", "dunny"];

/// An archive from the first extract stage output under `work/` that has it.
fn archive(name: &str) -> Option<PathBuf> {
    sorted_dir_entries(&work().join("extract"))
        .ok()?
        .iter()
        .map(|k| k.path().join(format!("files/{name}.dat")))
        .find(|p| p.is_file())
}

/// The repository's `work/` directory.
fn work() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work")
}

// State shared by every age: the ending, the page held and the books.
const ENDING: u32 = 106;
const HELD: u32 = 1000;
const RED_BOOK: u32 = 1001;
const BLUE_BOOK: u32 = 1002;
/// The pages held: the blue ones from the library, then Selenitic, Mechanical,
/// Stoneship, Channelwood and the fireplace; the red ones the same, from 7; the white
/// page.
const BLUE_PAGES: [u16; 5] = [1, 2, 3, 4, 5];
const BLUE_FIREPLACE_PAGE: u16 = 6;
const RED_FIREPLACE_PAGE: u16 = 12;
const WHITE_PAGE: u16 = 13;
/// A book's five age pages, and the "complete" bit leaving it with five sets.
const FIVE_PAGES: u16 = 0b1_1111;
const COMPLETE: u16 = 1 << 6;
/// The endings: Atrus away, without the page, and the good ending.
const WITHOUT_PAGE: u16 = 3;
const GOOD: u16 = 4;

/// Myst Island's library, where links to the island arrive; its red and blue books and
/// the hotspot that puts the page held in; the cards a fireplace page put in a
/// brother's book ends the game on.
const LIBRARY: SceneId = SceneId(4329 << 16 | 4396);
const RED_BOOK_CARD: SceneId = SceneId(4361);
const BLUE_BOOK_CARD: SceneId = SceneId(4368);
const PUT_PAGE: u32 = 1;
const BLUE_BOOK_OPEN: SceneId = SceneId(4371);
const RED_TRAPPED: SceneId = SceneId(4739);
const BLUE_TRAPPED: SceneId = SceneId(4741);

/// The arrivals of the ages.
const STONESHIP: SceneId = SceneId(2029);
const MECHANICAL: SceneId = SceneId(6122);
const SELENITIC: SceneId = SceneId(1282);
const CHANNELWOOD: SceneId = SceneId(3137);
const D_NI: SceneId = SceneId(5038);

/// Myst Island's courtyard boxes: the bitmask of those open, the ship afloat, the boxes
/// of the answer by catalogue number, each box's card and hotspot; the dock's way onto
/// the ship and the ship's cabin.
const SHIP_AFLOAT: u32 = 10;
const BOXES_OPEN: u32 = 1107;
const ANSWER_BOXES: [u16; 3] = [27, 30, 31];
const BOX_CARDS: [u16; 8] = [4275, 4272, 4269, 4266, 4263, 4260, 4257, 4278];
const BOX_HOTSPOTS: [u32; 8] = [1, 1, 1, 3, 1, 1, 1, 3];
const SHIP_DOCK: SceneId = SceneId(4149);
const ONTO_SHIP: u32 = 2;
const SHIP_CABIN: SceneId = SceneId(4034);

/// Myst Island's generator: the buttons down, the power kept, the weight of each
/// button and the voltage the rocket needs; the generator's card and the first of its
/// buttons' close-ups; the rocket's door and the rocket.
const DOWN: u32 = 1119;
const POWERED: u32 = 1132;
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
const RIGHT_VOLTAGE: u16 = 59;
const GENERATOR: SceneId = SceneId(4297);
const FIRST_GENERATOR_CLOSE_UP: u32 = 42970;
const ROCKET_DOOR: SceneId = SceneId(4537);
const OPEN_ROCKET_DOOR: u32 = 1;
const INTO_ROCKET: u32 = 0;
const ROCKET: SceneId = SceneId(4528);
/// The rocket's sliders, the engine's notes, the panel and its sliders' close-ups,
/// their hotspots: the lever, the book and the way back to the panel.
const SLIDERS: [u32; 5] = [1121, 1122, 1123, 1124, 1125];
const NOTES: [u16; 5] = [28, 16, 13, 23, 30];
const PANEL: SceneId = SceneId(4530);
const FIRST_SLIDER_CLOSE_UP: u32 = 45300;
const PULL: u32 = 6;
const ROCKET_BOOK: u32 = 5;
const PANEL_OUT: u32 = 7;

/// Myst Island's clock tower: the bridge, the clock's wheels and the time that raises
/// the bridge, the wheels' card and hotspots; the gears open, their card and levers,
/// and the stairs inside them.
const BRIDGE: u32 = 12;
const HOUR: u32 = 1111;
const MINUTE: u32 = 1112;
const BRIDGE_TIME: (u16, u16) = (2, 8);
const WHEELS: SceneId = SceneId(4006);
const CLOCK_BUTTON: u32 = 0;
const MINUTE_WHEEL: u32 = 1;
const HOUR_WHEEL: u32 = 2;
/// On a hand's close-up, the button over the face that steps the hand.
const FACE_BUTTON: u32 = 10;
const GEARS_OPEN: u32 = 40;
const MIDDLE_GEAR: u32 = 1114;
const GEARS_CARD: SceneId = SceneId(4113);
const LEFT_LEVER: u32 = 4;
const GEARS_STAIRS: SceneId = SceneId(4286);

/// Myst Island's cabin: the safe's dials and combination, its card and its dials'
/// hotspots and handle; the matches, the boiler's pilot and gas valve, the tree, and
/// their cards and hotspots.
const DIALS: [u32; 3] = [67, 68, 69];
const COMBINATION: [u16; 3] = [7, 2, 4];
const SAFE: SceneId = SceneId(4100);
const DIAL_HOTSPOTS: [u32; 3] = [3, 2, 1];
const SAFE_HANDLE: u32 = 0;
const MATCHES: SceneId = SceneId(4103);
const TAKE_MATCH: u32 = 4;
const STRIKE: u32 = 2;
const PILOT: u32 = 98;
const BOILER: SceneId = SceneId(4098);
const PILOT_HOTSPOT: u32 = 2;
const GAS_VALVE: u32 = 1118;
const SHUT_WHEEL: u32 = 3;
const OPEN_WHEEL: u32 = 4;
const VALVE_OPEN: u16 = 25;
const BALANCED: u16 = 12;
const TREE: u32 = 72;
const TREE_AT_ISLAND: u16 = 4;
const TREE_OUTSIDE: SceneId = SceneId(4601);
const TREE_PICTURE: u32 = 4;
const INTO_ALCOVE: u32 = 0;
const ALCOVE_TREE: u32 = 3;
const ALCOVE_WAY_OUT: u32 = 2;
const TREE_CHAMBER: SceneId = SceneId(4641);
const CHANNELWOOD_BOOK: SceneId = SceneId(4649);

/// Myst Island's marker switches, as (variable, card, hotspot), the clock tower's
/// last; the dock's switch and vault.
const SWITCHES: [(u32, u32, u32); 7] = [
    (2, 4184, 1),
    (5, 4218, 3),
    (6, 4292, 1),
    (7, 4178, 1),
    (8, 4730, 3),
    (9, 4550, 0),
    (3, 4018, 3),
];
const DOCK_SWITCH: u32 = 4;
const VAULT_DOCK: SceneId = SceneId(4143);
const DOCK_SWITCH_HOTSPOT: u32 = 4;
const VAULT_PAGE: u32 = 2;

/// Myst Island's fireplace: the grid's rows and the pattern it turns round at, the
/// grid, its halves and the first close-up of its buttons, their hotspots; the hidden
/// room and its pages, the green book and its link.
const ROWS: [u32; 6] = [1101, 1102, 1103, 1104, 1105, 1106];
const PATTERN: [u16; 6] = [195, 107, 163, 147, 204, 250];
const GRID: SceneId = SceneId(4162);
const HALVES: [SceneId; 2] = [SceneId(41680), SceneId(41681)];
const FIRST_GRID_CLOSE_UP: u32 = 41620;
const GRID_BUTTONS: u32 = 48;
const TURN_ROUND: u32 = 48;
const HALF_HOTSPOTS: [u32; 2] = [49, 50];
const HIDDEN_ROOM: SceneId = SceneId(4166);
const BLUE_FIREPLACE_HOTSPOT: u32 = 1;
const RED_FIREPLACE_HOTSPOT: u32 = 2;
const GREEN_BOOK: SceneId = SceneId(4168);
const LINK: u32 = 0;

/// D'ni: Atrus's room and a view across it, his hand and the book on his desk, the
/// book's card and open.
const ATRUS_ROOM: SceneId = SceneId(5014);
const ACROSS_ROOM: SceneId = SceneId(5024);
const HAND: u32 = 1;
const DESK_BOOK: u32 = 0;
const DESK_BOOK_CARD: SceneId = SceneId(5013);
const OPEN_DESK_BOOK: SceneId = SceneId(5017);

/// Stoneship's own variables, and the cards and hotspots of its way home: the pump,
/// the lighthouse's chest and trapdoor, the generator, the side door, the compass rose,
/// the cabin and its book.
const STONE: u32 = 1 << 16;
const STONE_POWER: u32 = STONE | 14;
const STONE_LIGHT: u32 = STONE | 16;
const STONE_KEY: u32 = STONE | 8;
const STONE_TRAPDOOR: u32 = STONE | 5;
const STONE_PUMP: u32 = STONE | 1100;
const PUMP_CARD: SceneId = SceneId(2185);
const CHEST_VALVE: SceneId = SceneId(2132);
const CHEST: SceneId = SceneId(2138);
const TRAPDOOR_CARD: SceneId = SceneId(2143);
const STONE_GENERATOR: SceneId = SceneId(2161);
const SIDE_DOOR_CARD: SceneId = SceneId(2289);
const ROSE: SceneId = SceneId(2314 << 16 | 2111);
const STONE_CABIN_DOOR: SceneId = SceneId(2226);
const STONE_CABIN: SceneId = SceneId(2081);
const STONE_BOOK: SceneId = SceneId(2080);
const STONE_LINKING_BOOK: SceneId = SceneId(2056);
const LIGHTHOUSE_BUTTON: u32 = 0;
const TUNNELS_BUTTON: u32 = 1;
const CABIN_TUNNEL_BUTTON: u32 = 2;
const VALVE_HANDLE: u32 = 0;
const LID: u32 = 0;
const KEY_IN_CHEST: u32 = 5;
const TRAPDOOR_LOCK: u32 = 0;
const TRAPDOOR_HOTSPOT: u32 = 2;
const STONE_HANDLE: u32 = 0;
const SIDE_DOOR_BUTTON: u32 = 1;
const OPEN_CABIN_DOOR: u32 = 4;
const TO_BOOK: u32 = 0;
const RAISE_BOOK: u32 = 1;
const STONE_BOOK_HOTSPOT: u32 = 0;

/// Mechanical's own variables: the code lock's wheels and the answer, the lock and its
/// wheels' close-ups, its button.
const MECHAN: u32 = 2 << 16;
const LOCK_WHEELS: [u32; 4] = [MECHAN | 16, MECHAN | 17, MECHAN | 18, MECHAN | 19];
const LOCK_STAIRCASE: u32 = MECHAN | 4;
const LOCK_ANSWER: [u16; 4] = [2, 8, 5, 1];
const CODE_LOCK: SceneId = SceneId(6267);
const LOCK_BUTTON: u32 = 4;
const LOCK_STAIRS: SceneId = SceneId(6264);

/// Selenitic's own variables: the sound lock's sliders and the engine's notes, the
/// lock and its close-ups, its button; the maze runner's position, its ends, the
/// cockpit, the door and the station beyond the exit, and the moves.
const SELEN: u32 = 3 << 16;
const SOUND_SLIDERS: [u32; 5] = [SELEN | 20, SELEN | 21, SELEN | 22, SELEN | 23, SELEN | 24];
const SOUND_ANSWER: [u16; 5] = [5, 9, 0, 6, 7];
const SOUND_LOCK: SceneId = SceneId(1147);
const FIRST_SOUND_CLOSE_UP: u32 = 11471;
const SOUND_LOCK_BUTTON: u32 = 5;
const SOUND_LOCK_OPEN: SceneId = SceneId(1140);
const MAZE_POSITION: u32 = SELEN | 1100;
const MAZE_DOOR_PICTURE: u32 = SELEN | 30;
const MAZE_EXIT: u16 = 289;
const COCKPIT: SceneId = SceneId(1191);
const MAZE_DOOR: SceneId = SceneId(1177);
const MAZE_DOOR_BUTTON: u32 = 0;
const AT_MAZE_EXIT: SceneId = SceneId(1180);
const MAZE_MOVES: [u32; 4] = [4, 5, 6, 7];

/// Channelwood's own variables: the tank valve, the pipe valves, the pipe bridge and
/// the stairs' lower door; their cards and hotspots; the elevators, as (bottom card,
/// lever, top card).
const CHANNEL: u32 = 4 << 16;
const TANK: u32 = CHANNEL | 8;
const PIPE_VALVES: [u32; 6] = [
    CHANNEL | 9,
    CHANNEL | 10,
    CHANNEL | 11,
    CHANNEL | 12,
    CHANNEL | 13,
    CHANNEL | 14,
];
const PIPE_BRIDGE: u32 = CHANNEL | 6;
const LOWER_DOOR: u32 = CHANNEL | 5;
const TANK_CARD: u16 = 3280;
const TANK_HOTSPOT: u32 = 0;
const VALVE_CARDS: [u16; 6] = [3326, 3690, 3729, 3768, 3807, 3846];
const VALVE_HANDLE_HOTSPOT: u32 = 0;
const CRANK_CARD: u16 = 3225;
const CRANK: u32 = 0;
const STAIR_DOOR: u16 = 3552;
const OPEN_STAIR_DOOR: u32 = 1;
const ELEVATORS: [(u16, u32, u16); 3] = [(3247, 0, 3246), (3252, 0, 3256), (3259, 0, 3262)];
/// The pump, and its lever, which raises the pump bridge with the water at it.
const PUMP: u16 = 3161;
const PUMP_LEVER: u32 = 1;
const PUMP_BRIDGE: u32 = CHANNEL | 1;
/// The water's routes to the pump, to the first two elevators, and to the third with the pipe
/// bridge out.
const TO_PUMP: [u16; 6] = [0, 1, 0, 0, 0, 0];
const TO_FIRST_ELEVATOR: [u16; 6] = [0, 1, 1, 1, 0, 0];
const TO_SECOND_ELEVATOR: [u16; 6] = [1, 0, 0, 0, 0, 0];
const TO_THIRD_ELEVATOR: [u16; 6] = [0, 1, 1, 0, 0, 0];

/// The whole game lowered into one disc that starts on Myst Island's dock; `None`
/// without the archives.
fn game() -> Option<Disc> {
    let mut paths = Vec::new();
    for name in AGES {
        let Some(path) = archive(name) else {
            eprintln!("skipped: no extracted {name}.dat under work/extract");
            return None;
        };
        paths.push(path);
    }
    let mut archives: Vec<_> = paths
        .iter()
        .map(|p| Archive::open(BufReader::new(File::open(p).unwrap())).unwrap())
        .collect();
    let stacks: Vec<Stack> = AGES
        .iter()
        .zip(&mut archives)
        .map(|(name, a)| Stack::read(name, a).unwrap())
        .collect();
    let graphs: Vec<NavGraph> = stacks
        .iter()
        .map(|s| NavGraph::build(s, start_card(&s.name).unwrap()).unwrap())
        .collect();
    let mut ages: Vec<_> = stacks
        .iter()
        .zip(&graphs)
        .zip(&mut archives)
        .map(|((stack, graph), archive)| Age {
            stack,
            graph,
            archive,
        })
        .collect();
    // The movies the engine plays itself (the opening, the fly-bys), from the movies
    // extracted beside the archives.
    let qtw = paths[0].parent().unwrap().join("qtw");
    let has_movie = |movie: &str| qtw.join(format!("{movie}.mov")).is_file();
    Some(lower_game_with_movies(&mut ages, &has_movie).unwrap().disc)
}

fn hotspot(button: &Button) -> u32 {
    button.id.0 % BUTTON_ID_STEP
}

fn sets(button: &Button, variable: u32, value: u16) -> bool {
    button.action.effects.iter().any(|e| {
        matches!(e, Effect::Set { variable: v, value: k }
            if *v == VariableId(variable) && *k == value)
    })
}

fn voltage(down: u16) -> u16 {
    (0..10)
        .filter(|i| down & (1 << i) != 0)
        .map(|i| WEIGHTS[i])
        .sum()
}

/// The ending a script plays to: where it ends, and the values it ends with.
struct Ending {
    name: &'static str,
    script: String,
    scene: SceneId,
    values: Vec<(u32, u16)>,
}

impl Player {
    /// Back to first play, with no keys pressed.
    fn restart(&mut self) {
        self.state = self.vm().start().unwrap();
        self.keys.clear();
    }

    /// The game's progress and Myst Island's own state: what a walk on the island or a
    /// ride elsewhere must not change.
    fn kept(&self) -> Vec<u32> {
        self.disc
            .variables
            .iter()
            .filter(|v| matches!(v.life, Life::Progress | Life::Game))
            .map(|v| v.id.0)
            .collect()
    }

    /// Goes to `scene`, riding elevators and the like on the way, but changing neither
    /// the game's progress nor Myst Island's state, nor any of `keep`.
    fn go(&mut self, scene: SceneId, keep: &[u32]) {
        let mut all = self.kept();
        all.extend_from_slice(keep);
        assert!(
            self.try_ride_keeping(scene, &all),
            "{} cannot go to {scene}",
            self.scene()
        );
    }

    /// Goes to `scene` changing no variable at all on the way.
    fn walk_still(&mut self, scene: SceneId) {
        let all: Vec<u32> = self.disc.variables.iter().map(|v| v.id.0).collect();
        assert!(
            self.try_walk_keeping(scene, &all),
            "{} cannot walk to {scene} changing nothing",
            self.scene()
        );
    }

    /// Takes the page `page` from the first card that has a button for it that play
    /// reaches, keeping `keep` on the way.
    fn take_page(&mut self, page: u16, keep: &[u32]) {
        let cards: BTreeSet<SceneId> = self
            .disc
            .scenes
            .iter()
            .filter(|s| s.buttons.iter().any(|b| sets(b, HELD, page)))
            .map(|s| s.id)
            .collect();
        let mut all = self.kept();
        all.extend_from_slice(keep);
        let card = cards
            .iter()
            .find(|&&c| self.try_ride_keeping(c, &all))
            .unwrap_or_else(|| panic!("{}: no way to page {page} on {cards:?}", self.scene()));
        assert!(
            self.try_use_where(|b| sets(b, HELD, page)),
            "{card}: page {page} not shown"
        );
        assert_eq!(self.value(HELD), page);
    }

    /// Puts the page held in the blue book, in the library, and opens the book, whose
    /// brother speaks; leaving it open with its five pages in makes it complete.
    fn put_in_blue_book(&mut self) {
        let before = self.value(BLUE_BOOK);
        self.go(BLUE_BOOK_CARD, &[]);
        self.use_hotspot(PUT_PAGE);
        assert_eq!(self.value(HELD), 0);
        assert_eq!(self.value(BLUE_BOOK).count_ones(), before.count_ones() + 1);
        self.walk_to(BLUE_BOOK_OPEN);
        let keep: Vec<u32> = self
            .kept()
            .into_iter()
            .filter(|&v| v != BLUE_BOOK)
            .collect();
        assert!(self.try_ride_keeping(LIBRARY, &keep));
    }

    /// Opens the courtyard boxes of the answer, which raises the ship, and links to
    /// Stoneship from its cabin.
    fn link_to_stoneship(&mut self) {
        for number in ANSWER_BOXES {
            let place = usize::from(number - 26);
            self.walk_to(SceneId(BOX_CARDS[place].into()));
            self.use_hotspot(BOX_HOTSPOTS[place]);
            assert_ne!(self.value(BOXES_OPEN) & 1 << place, 0);
        }
        assert_eq!(self.value(SHIP_AFLOAT), 1);
        self.walk_to(SHIP_DOCK);
        self.use_hotspot(ONTO_SHIP);
        self.walk_to(SHIP_CABIN);
        self.go(STONESHIP, &[]);
    }

    /// Stoneship's way home, with its blue page: the lighthouse drained, its chest
    /// floated for the key and the trapdoor opened, the generator charged, the
    /// brothers' tunnels drained for the page and the side door, the compass rose's
    /// right button, the cabin's tunnel drained and the cabin's book.
    fn through_stoneship(&mut self) {
        self.pump(LIGHTHOUSE_BUTTON);
        self.walk_still(CHEST_VALVE);
        self.use_hotspot(VALVE_HANDLE);
        self.use_hotspot(VALVE_HANDLE);
        self.pump(LIGHTHOUSE_BUTTON);
        self.walk_still(CHEST);
        self.use_hotspot(LID);
        self.use_hotspot(KEY_IN_CHEST);
        assert_eq!(self.value(STONE_KEY), 1);
        self.walk_still(TRAPDOOR_CARD);
        self.use_hotspot(TRAPDOOR_LOCK);
        self.use_hotspot(TRAPDOOR_HOTSPOT);
        assert_eq!(self.value(STONE_TRAPDOOR), 1);
        self.walk_still(STONE_GENERATOR);
        self.use_hotspot(STONE_HANDLE);
        assert_eq!(self.value(STONE_POWER), 1);
        self.pump(TUNNELS_BUTTON);
        self.take_page(BLUE_PAGES[3], &[STONE_POWER, STONE_LIGHT, STONE_PUMP]);
        self.walk_still(SIDE_DOOR_CARD);
        self.use_hotspot(SIDE_DOOR_BUTTON);
        self.walk_still(ROSE);
        assert!(self.try_use_where(|b| sets(b, STONE_LIGHT, 1)));
        assert_eq!(self.value(STONE_POWER), 1);
        self.pump(CABIN_TUNNEL_BUTTON);
        self.walk_still(STONE_CABIN_DOOR);
        self.use_hotspot(OPEN_CABIN_DOOR);
        self.walk_still(STONE_CABIN);
        self.use_hotspot(TO_BOOK);
        assert_eq!(self.scene(), STONE_BOOK);
        self.use_hotspot(RAISE_BOOK);
        self.use_hotspot(STONE_BOOK_HOTSPOT);
        self.walk_still(STONE_LINKING_BOOK);
        self.go(LIBRARY, &[]);
    }

    fn pump(&mut self, button: u32) {
        self.walk_still(PUMP_CARD);
        self.use_hotspot(button);
    }

    /// The variables of the age whose own variables are numbered from `age`.
    fn age_variables(&self, age: u32) -> Vec<u32> {
        self.disc
            .variables
            .iter()
            .map(|v| v.id.0)
            .filter(|&v| v >> 16 == age >> 16)
            .collect()
    }

    /// Powers the rocket from the generator, sets its sliders to the engine's notes,
    /// and links to Selenitic from the book the lever shows.
    fn link_to_selenitic(&mut self) {
        let down = (0..1024u16).find(|&d| voltage(d) == RIGHT_VOLTAGE).unwrap();
        self.walk_to(GENERATOR);
        for place in 0..10u32 {
            if (self.value(DOWN) ^ down) & (1 << place) != 0 {
                if self.scene() != SceneId(FIRST_GENERATOR_CLOSE_UP + place) {
                    self.use_hotspot(place);
                }
                self.use_hotspot(place);
            }
        }
        assert_eq!(self.value(POWERED), 1);
        self.walk_to(ROCKET_DOOR);
        self.use_hotspot(OPEN_ROCKET_DOOR);
        self.use_hotspot(INTO_ROCKET);
        assert_eq!(self.scene(), ROCKET);
        self.walk_to(PANEL);
        for (place, &note) in NOTES.iter().enumerate() {
            let place32 = u32::try_from(place).unwrap();
            while self.value(SLIDERS[place]) != note {
                let up = self.value(SLIDERS[place]) > note;
                if self.scene() != SceneId(FIRST_SLIDER_CLOSE_UP + place32) {
                    self.use_hotspot(place32);
                }
                let half = |b: &Button| (b.rect.bottom <= 247) == up;
                assert!(self.try_use_where(|b| hotspot(b) == place32 && half(b)));
            }
        }
        if self.scene() != PANEL {
            self.use_hotspot(PANEL_OUT);
        }
        self.use_hotspot(PULL);
        self.use_hotspot(ROCKET_BOOK);
        self.go(SELENITIC, &[]);
    }

    /// Selenitic's way home, with its blue page: the sound lock at the engine's notes,
    /// the maze runner by the fewest moves to the exit, and the book beyond.
    fn through_selenitic(&mut self) {
        let age = self.age_variables(SELEN);
        self.take_page(BLUE_PAGES[1], &age);
        self.go(SOUND_LOCK, &age);
        for (place, &note) in SOUND_ANSWER.iter().enumerate() {
            let place32 = u32::try_from(place).unwrap();
            while self.value(SOUND_SLIDERS[place]) != note {
                let up = self.value(SOUND_SLIDERS[place]) > note;
                if self.scene() != SceneId(FIRST_SOUND_CLOSE_UP + place32) {
                    self.use_hotspot(place32);
                }
                let half = |b: &Button| (b.rect.bottom <= 144) == up;
                assert!(self.try_use_where(|b| hotspot(b) == place32 && half(b)));
            }
        }
        self.use_hotspot(SOUND_LOCK_BUTTON);
        assert_eq!(self.scene(), SOUND_LOCK_OPEN);
        let keep: Vec<u32> = age
            .iter()
            .copied()
            .filter(|&v| v != MAZE_DOOR_PICTURE)
            .collect();
        self.go(COCKPIT, &keep);
        self.drive_to(MAZE_EXIT);
        self.go(MAZE_DOOR, &keep);
        self.use_hotspot(MAZE_DOOR_BUTTON);
        assert_eq!(self.scene(), AT_MAZE_EXIT);
        self.go(LIBRARY, &[]);
    }

    /// Drives the maze runner to `position` by the fewest moves.
    fn drive_to(&mut self, position: u16) {
        use std::collections::VecDeque;
        use std::collections::btree_map::{BTreeMap, Entry};
        let start = (self.state, self.keys.len());
        let mut way: BTreeMap<u16, Option<(u16, u32)>> =
            BTreeMap::from([(self.value(MAZE_POSITION), None)]);
        let mut states = BTreeMap::from([(self.value(MAZE_POSITION), self.state)]);
        let mut queue = VecDeque::from([self.value(MAZE_POSITION)]);
        while let Some(at) = queue.pop_front() {
            for &hotspot in &MAZE_MOVES {
                self.state = states[&at];
                if !self.try_use(hotspot) {
                    continue;
                }
                assert_eq!(self.scene(), COCKPIT);
                let to = self.value(MAZE_POSITION);
                if let Entry::Vacant(e) = way.entry(to) {
                    e.insert(Some((at, hotspot)));
                    states.insert(to, self.state);
                    queue.push_back(to);
                }
            }
        }
        let mut route = Vec::new();
        let mut at = position;
        while let Some((from, hotspot)) = way[&at] {
            route.push(hotspot);
            at = from;
        }
        route.reverse();
        self.state = start.0;
        self.keys.truncate(start.1);
        for hotspot in route {
            self.use_hotspot(hotspot);
        }
        assert_eq!(self.value(MAZE_POSITION), position);
    }

    /// Raises the clock tower's bridge by setting the clock to the engine's time.
    fn raise_bridge(&mut self) {
        for (wheel, variable, value) in [
            (HOUR_WHEEL, HOUR, BRIDGE_TIME.0),
            (MINUTE_WHEEL, MINUTE, BRIDGE_TIME.1),
        ] {
            // A wheel steps its hand and shows the hand's close-up, where the button
            // over the face steps it again.
            self.walk_to(WHEELS);
            let mut hotspot = wheel;
            for _ in 0..12 {
                if self.value(variable) == value {
                    break;
                }
                self.use_hotspot(hotspot);
                hotspot = FACE_BUTTON;
            }
        }
        self.walk_to(WHEELS);
        self.use_hotspot(CLOCK_BUTTON);
        assert_eq!(self.value(BRIDGE), 1);
    }

    /// Raises the bridge, opens the gears and links to Mechanical from the book on
    /// the stairs inside them.
    fn link_to_mechanical(&mut self) {
        self.raise_bridge();
        self.walk_to(GEARS_CARD);
        let held_left = |b: &Button| {
            hotspot(b) == LEFT_LEVER
                && b.action.effects.iter().any(|e| {
                    matches!(e, Effect::Add { variable, amount: 2, .. }
                        if *variable == VariableId(MIDDLE_GEAR))
                })
        };
        assert!(self.try_use_where(held_left));
        assert!(self.try_use_where(held_left));
        assert!(self.try_use_where(|b| sets(b, GEARS_OPEN, 1)));
        assert_eq!(self.value(GEARS_OPEN), 1);
        self.walk_to(GEARS_STAIRS);
        self.go(MECHANICAL, &[]);
    }

    /// Mechanical's way home, with its blue page: the code lock at the answer, and down
    /// the staircase to the book.
    fn through_mechanical(&mut self) {
        let lock: Vec<u32> = LOCK_WHEELS.into_iter().chain([LOCK_STAIRCASE]).collect();
        self.take_page(BLUE_PAGES[2], &lock);
        self.go(CODE_LOCK, &lock);
        for (place, &symbol) in LOCK_ANSWER.iter().enumerate() {
            while self.value(LOCK_WHEELS[place]) != symbol {
                self.use_hotspot(u32::try_from(place).unwrap());
            }
        }
        self.use_hotspot(LOCK_BUTTON);
        assert_eq!(self.scene(), LOCK_STAIRS);
        self.go(LIBRARY, &[LOCK_STAIRCASE]);
    }

    /// Opens the cabin's safe, lights the boiler's pilot with a match from it, raises
    /// the tree and rides it down to the book room, and links to Channelwood.
    fn link_to_channelwood(&mut self) {
        self.walk_to(SAFE);
        for (place, digit) in COMBINATION.into_iter().enumerate() {
            while self.value(DIALS[place]) != digit {
                self.use_hotspot(DIAL_HOTSPOTS[place]);
            }
        }
        self.use_hotspot(SAFE_HANDLE);
        assert_eq!(self.scene(), MATCHES);
        self.use_hotspot(TAKE_MATCH);
        self.use_hotspot(STRIKE);
        self.walk_to(BOILER);
        self.use_hotspot(PILOT_HOTSPOT);
        assert_eq!(self.value(PILOT), 1);
        self.set_gas(VALVE_OPEN);
        self.walk_to(TREE_OUTSIDE);
        for _ in 0..=12 {
            if self.value(TREE) == TREE_AT_ISLAND {
                break;
            }
            self.use_hotspot(TREE_PICTURE);
        }
        assert_eq!(self.value(TREE), TREE_AT_ISLAND);
        self.walk_to(BOILER);
        self.set_gas(BALANCED - 1);
        self.walk_to(TREE_OUTSIDE);
        self.use_hotspot(INTO_ALCOVE);
        for _ in 0..=12 {
            if self.value(TREE) == 0 {
                break;
            }
            self.use_hotspot(ALCOVE_TREE);
        }
        self.use_hotspot(ALCOVE_WAY_OUT);
        assert_eq!(self.scene(), TREE_CHAMBER);
        self.walk_to(CHANNELWOOD_BOOK);
        self.go(CHANNELWOOD, &[]);
    }

    fn set_gas(&mut self, value: u16) {
        while self.value(GAS_VALVE) < value {
            self.use_hotspot(OPEN_WHEEL);
        }
        while self.value(GAS_VALVE) > value {
            self.use_hotspot(SHUT_WHEEL);
        }
    }

    /// Channelwood's way home, with its blue page: the water to the pump, which raises
    /// its bridge, then to the first elevator, up it and through the stairs' lower door, to the second, up to the page, and to
    /// the third with the pipe bridge out, up to the book.
    fn through_channelwood(&mut self) {
        self.send_water(TO_PUMP, 0);
        self.walk_dry(PUMP);
        self.use_hotspot(PUMP_LEVER);
        assert_eq!(self.value(PUMP_BRIDGE), 1);
        self.send_water(TO_FIRST_ELEVATOR, 0);
        self.ride_elevator(0);
        self.walk_dry(STAIR_DOOR);
        self.use_hotspot(OPEN_STAIR_DOOR);
        assert_eq!(self.value(LOWER_DOOR), 1);
        self.send_water(TO_SECOND_ELEVATOR, 0);
        self.ride_elevator(1);
        let water = self.water();
        self.take_page(BLUE_PAGES[4], &water);
        // Down again while the water is at the second elevator.
        self.walk_dry(ELEVATORS[1].0);
        self.send_water(TO_THIRD_ELEVATOR, 1);
        self.ride_elevator(2);
        let water = self.water();
        self.go(LIBRARY, &water);
    }

    /// Channelwood's water: the tank, the pipe valves, the pipe bridge and the lower
    /// door once it is open.
    fn water(&self) -> Vec<u32> {
        let door = (self.value(LOWER_DOOR) == 1).then_some(LOWER_DOOR);
        [TANK, PIPE_BRIDGE]
            .into_iter()
            .chain(PIPE_VALVES)
            .chain(door)
            .collect()
    }

    fn walk_dry(&mut self, card: u16) {
        let water = self.water();
        self.go(SceneId(card.into()), &water);
    }

    fn set_on(&mut self, card: u16, hotspot: u32, variable: u32, value: u16) {
        if self.value(variable) != value {
            self.walk_dry(card);
            self.use_hotspot(hotspot);
        }
        assert_eq!(self.value(variable), value, "{variable} on {card}");
    }

    fn send_water(&mut self, pipes: [u16; 6], bridge: u16) {
        self.set_on(TANK_CARD, TANK_HOTSPOT, TANK, 1);
        for ((card, valve), value) in VALVE_CARDS.into_iter().zip(PIPE_VALVES).zip(pipes) {
            self.set_on(card, VALVE_HANDLE_HOTSPOT, valve, value);
        }
        self.set_on(CRANK_CARD, CRANK, PIPE_BRIDGE, bridge);
        assert_eq!(PIPE_VALVES.map(|v| self.value(v)), pipes);
    }

    fn ride_elevator(&mut self, n: usize) {
        let (bottom, lever, top) = ELEVATORS[n];
        self.walk_dry(bottom);
        self.use_hotspot(lever);
        assert_eq!(self.scene(), SceneId(top.into()));
    }

    /// Turns every marker switch on, raising the bridge for the clock tower's, and the
    /// dock's on and off, which opens the vault; takes the white page from it.
    fn take_white_page(&mut self) {
        self.raise_bridge();
        for (variable, card, hotspot) in SWITCHES {
            self.walk_to(SceneId(card));
            self.use_hotspot(hotspot);
            assert_eq!(self.value(variable), 1, "switch {variable}");
        }
        for value in [1, 0] {
            self.walk_to(VAULT_DOCK);
            self.use_hotspot(DOCK_SWITCH_HOTSPOT);
            assert_eq!(self.value(DOCK_SWITCH), value);
        }
        self.use_hotspot(VAULT_PAGE);
        assert_eq!(self.value(HELD), WHITE_PAGE);
    }

    /// Sets the fireplace's grid to its pattern and turns it round into the hidden
    /// room.
    fn open_hidden_room(&mut self) {
        // Leaving the dock shuts its vault and turns its switch back on.
        let mut keep: Vec<u32> = self
            .disc
            .variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| v.id.0)
            .collect();
        keep.extend(ROWS);
        assert!(self.try_ride_keeping(GRID, &keep), "no way to the grid");
        for place in 0..GRID_BUTTONS {
            let (row, bit) = ((place / 8) as usize, 128 >> (place % 8));
            if (self.value(ROWS[row]) ^ PATTERN[row]) & bit != 0 {
                // The close-up of a button of the row shows, where the button presses.
                let first = place / 8 * 8;
                let close_ups = first..first + 8;
                if !close_ups
                    .clone()
                    .any(|p| self.scene() == SceneId(FIRST_GRID_CLOSE_UP + p))
                {
                    let half = usize::from(place >= GRID_BUTTONS / 2);
                    if !self.shows(place) {
                        self.use_hotspot(HALF_HOTSPOTS[half]);
                        assert_eq!(self.scene(), HALVES[half]);
                    }
                    self.use_hotspot(place);
                }
                self.use_hotspot(place);
                assert_eq!(self.scene(), SceneId(FIRST_GRID_CLOSE_UP + place));
            }
        }
        assert_eq!(ROWS.map(|r| self.value(r)), PATTERN);
        self.use_hotspot(TURN_ROUND);
        assert_eq!(self.scene(), HIDDEN_ROOM);
    }

    /// From the hidden room, through the green book to D'ni.
    fn link_to_d_ni(&mut self) {
        self.go(GREEN_BOOK, &[]);
        self.use_hotspot(LINK);
        assert_eq!(self.scene(), D_NI);
    }

    /// Walks into Atrus's room, which decides the ending by the page held.
    fn enter_atrus_room(&mut self) {
        let keep: Vec<u32> = self.kept().into_iter().filter(|&v| v != ENDING).collect();
        assert!(self.try_ride_keeping(ATRUS_ROOM, &keep));
    }

    /// Shows the save code, starts again and types it in, at a checkpoint `expected`.
    fn round_trip(&mut self, expected: SceneId) {
        let checkpoint = self.save_code_round_trip();
        assert_eq!(checkpoint, expected);
        println!("  save code at {expected}: {} keys so far", self.keys.len());
    }

    fn ending(&self, name: &'static str, values: &[u32]) -> Ending {
        Ending {
            name,
            script: self.replays(),
            scene: self.scene(),
            values: values.iter().map(|&v| (v, self.value(v))).collect(),
        }
    }
}

/// Plays the game to the good ending through every age.
fn good_ending(p: &mut Player) -> Ending {
    #[allow(
        clippy::disallowed_methods,
        reason = "timing for the test's output only"
    )]
    let t = Instant::now();
    p.restart();
    // The library's blue page into the blue book.
    p.take_page(BLUE_PAGES[0], &[]);
    p.put_in_blue_book();
    println!("library page: {} keys", p.keys.len());
    // Stoneship.
    p.link_to_stoneship();
    p.round_trip(STONESHIP);
    p.through_stoneship();
    p.put_in_blue_book();
    println!("Stoneship: {} keys", p.keys.len());
    // Selenitic.
    p.link_to_selenitic();
    p.round_trip(SELENITIC);
    p.through_selenitic();
    p.put_in_blue_book();
    println!("Selenitic: {} keys", p.keys.len());
    // Mechanical.
    p.link_to_mechanical();
    p.round_trip(MECHANICAL);
    p.through_mechanical();
    p.put_in_blue_book();
    println!("Mechanical: {} keys", p.keys.len());
    // Channelwood.
    p.link_to_channelwood();
    p.round_trip(CHANNELWOOD);
    p.through_channelwood();
    p.put_in_blue_book();
    assert_eq!(
        p.value(BLUE_BOOK),
        FIVE_PAGES | COMPLETE,
        "the blue book complete"
    );
    println!("Channelwood: {} keys", p.keys.len());
    // A code made with the book complete gives it back complete.
    p.round_trip(LIBRARY);
    assert_eq!(p.value(BLUE_BOOK), FIVE_PAGES | COMPLETE);
    // The white page, the fireplace and D'ni.
    p.take_white_page();
    p.open_hidden_room();
    p.link_to_d_ni();
    p.round_trip(D_NI);
    assert_eq!(p.value(HELD), WHITE_PAGE);
    p.enter_atrus_room();
    p.use_hotspot(HAND);
    p.go(ACROSS_ROOM, &[]);
    p.enter_atrus_room();
    p.use_hotspot(HAND);
    assert_eq!(p.value(ENDING), GOOD);
    p.use_hotspot(DESK_BOOK);
    assert_eq!(p.scene(), DESK_BOOK_CARD);
    p.go(OPEN_DESK_BOOK, &[]);
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), LIBRARY);
    println!(
        "good ending: {} keys, found in {:.0} s",
        p.keys.len(),
        t.elapsed().as_secs_f64()
    );
    p.ending("good", &[ENDING, HELD, RED_BOOK, BLUE_BOOK])
}

/// Goes to D'ni without the white page.
fn d_ni_without_the_page(p: &mut Player) -> Ending {
    p.restart();
    p.open_hidden_room();
    p.link_to_d_ni();
    p.enter_atrus_room();
    assert_eq!(p.value(ENDING), WITHOUT_PAGE);
    assert!(!p.shows(HAND));
    println!("D'ni without the page: {} keys", p.keys.len());
    p.ending("without-the-page", &[ENDING, HELD])
}

/// Gives a fireplace page to its brother's book.
fn trapped(p: &mut Player, red: bool) -> Ending {
    p.restart();
    p.open_hidden_room();
    let (hotspot, page, book, trapped) = if red {
        (
            RED_FIREPLACE_HOTSPOT,
            RED_FIREPLACE_PAGE,
            RED_BOOK_CARD,
            RED_TRAPPED,
        )
    } else {
        (
            BLUE_FIREPLACE_HOTSPOT,
            BLUE_FIREPLACE_PAGE,
            BLUE_BOOK_CARD,
            BLUE_TRAPPED,
        )
    };
    p.use_hotspot(hotspot);
    assert_eq!(p.value(HELD), page);
    p.go(book, &[]);
    p.use_hotspot(PUT_PAGE);
    assert_eq!(p.scene(), trapped);
    let name = if red { "red-book" } else { "blue-book" };
    println!("{name}: {} keys", p.keys.len());
    p.ending(name, &[ENDING, HELD])
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn every_ending_is_reached_by_a_key_script_on_both_standards() {
    #[allow(
        clippy::disallowed_methods,
        reason = "timing for the test's output only"
    )]
    let t = Instant::now();
    let Some(disc) = game() else {
        return;
    };
    println!(
        "lowered: {} scenes, {} variables, in {:.0} s",
        disc.scenes.len(),
        disc.variables.len(),
        t.elapsed().as_secs_f64()
    );
    // The clock tower's gears have more looks than a titleset holds, and clips that
    // could take more bytes than its menus hold, until the menus no play reaches are
    // pruned; the native writer takes up to 32,767 program chains in a titleset's menu
    // domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    let mut p = Player::new(disc.clone(), &limits);
    println!(
        "compiled: {} menus, in {:.0} s",
        p.program.menus().count(),
        t.elapsed().as_secs_f64()
    );
    let endings = [
        good_ending(&mut p),
        d_ni_without_the_page(&mut p),
        trapped(&mut p, true),
        trapped(&mut p, false),
    ];
    drop(p);

    // Written out, and played from the files on each standard.
    let dir = work().join("walkthrough");
    fs::create_dir_all(&dir).unwrap();
    for ending in &endings {
        let text = format!(
            "# {} ending: {} keys\n{}\n",
            ending.name,
            ending.script.split_whitespace().count(),
            ending.script
        );
        fs::write(dir.join(format!("{}.keys", ending.name)), text).unwrap();
    }
    for standard in VideoStandard::ALL {
        let program = compile(&disc, &AdjacencyOverrides::default(), standard, &limits)
            .unwrap_or_else(|e| panic!("{e}"));
        let allocation = allocate(&disc, &limits).unwrap();
        let vm = Vm::new(&program);
        for ending in &endings {
            let path = dir.join(format!("{}.keys", ending.name));
            let last = *vm.run_file(&path).unwrap().last();
            assert_eq!(last.scene, ending.scene, "{standard} {}", ending.name);
            for &(variable, value) in &ending.values {
                let field = allocation.fields[&VariableId(variable)];
                assert_eq!(
                    field.value(&last.state.registers.gprms),
                    value,
                    "{standard} {}: variable {variable}",
                    ending.name
                );
            }
            println!(
                "{standard}: {} ending reached at {} by {}",
                ending.name,
                ending.scene,
                path.display()
            );
        }
    }
}
