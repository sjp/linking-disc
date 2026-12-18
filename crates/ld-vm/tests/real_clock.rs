//! The clock tower of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: the wheels set the clock,
//! each showing its hand's close-up, which alone shows the time, the tower's views
//! showing the face at twelve; the button raises the bridge only at the engine's time;
//! across it, the levers
//! open the gears only at the engine's positions, opening the way to the stairs inside
//! them, and the reset lever puts the gears and the weight back where they start; and
//! every press of a lever in every state reachable on the gears' card opens them
//! exactly at the engine's positions. The keys are found by walking and by the buttons' effects, not written down. The archive
//! is not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_clock -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{Button, Effect, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};
use ld_vm::Key;

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The bridge raised, the gears open, the clock's hour and minute, and the gears and
/// the weight.
const BRIDGE: u32 = 12;
const GEARS_OPEN: u32 = 40;
const HOUR: u32 = 1111;
const MINUTE: u32 = 1112;
const GEARS: [u32; 3] = [1113, 1114, 1115];
const MIDDLE_GEAR: u32 = 1114;
const WEIGHT: u32 = 1116;

/// The engine's answers: the time, in hours and five-minute steps, and the gears'
/// positions, top to bottom, 0 being where they start; and the weight's steps to the
/// floor.
const ANSWER_TIME: (u16, u16) = (2, 8);
const ANSWER_GEARS: [u16; 3] = [2, 2, 1];
const WEIGHT_BOTTOM: u16 = 9;

/// The cards: the wheels, the clock tower's marker switch across the bridge, the
/// gears, and the stairs inside them, which lead to the link to Mechanical.
const WHEELS: SceneId = SceneId(4006);
const SWITCH_CARD: SceneId = SceneId(4018);
const GEARS_CARD: SceneId = SceneId(4113);
const STAIRS: SceneId = SceneId(4286);
/// The cards that show the clock tower's face, the shore before it first; and the
/// hands' close-ups the lowering adds, the hour's and the minute's.
const VIEWS: [u32; 8] = [4003, 4010, 4014, 4172, 4176, 4193, 4197, 4206];
const HOUR_CLOSE_UP: SceneId = SceneId(40030);
const MINUTE_CLOSE_UP: SceneId = SceneId(40031);
/// On a hand's close-up, the button the lowering adds over the face, after the
/// shore's own hotspots.
const FACE_BUTTON: u32 = 10;

/// The wheels' and the button's hotspots, and the gears' levers.
const BUTTON: u32 = 0;
const MINUTE_WHEEL: u32 = 1;
const HOUR_WHEEL: u32 = 2;
const RESET_LEVER: u32 = 2;
const RIGHT_LEVER: u32 = 3;
const LEFT_LEVER: u32 = 4;

/// Myst Island lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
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
    Some(Player::new(lowering.disc, &limits))
}

/// Whether `button` is a gear lever's, `hotspot`, held (turning the middle gear twice)
/// or not, and not one that opens the gears.
fn lever(button: &Button, hotspot: u32, held: bool) -> bool {
    button.id.0 % ld_myst::BUTTON_ID_STEP == hotspot
        && button.action.effects.iter().any(|e| {
            matches!(e, Effect::Add { variable, amount, .. }
                if *variable == VariableId(MIDDLE_GEAR) && *amount == if held { 2 } else { 1 })
        })
}

/// Whether `button` opens the gears.
fn opens(button: &Button) -> bool {
    button.action.effects.contains(&Effect::Set {
        variable: VariableId(GEARS_OPEN),
        value: 1,
    })
}

impl Player {
    fn gears(&self) -> ([u16; 3], u16) {
        (GEARS.map(|n| self.value(n)), self.value(WEIGHT))
    }

    /// Steps the hand of the wheel `hotspot` once: on its close-up by the button over
    /// the face, else by the wheel, which shows the close-up.
    fn press_wheel(&mut self, hotspot: u32) {
        let close_up = if hotspot == HOUR_WHEEL {
            HOUR_CLOSE_UP
        } else {
            MINUTE_CLOSE_UP
        };
        if self.scene() == close_up {
            self.use_hotspot(FACE_BUTTON);
        } else {
            self.walk_to(WHEELS);
            self.use_hotspot(hotspot);
        }
        assert_eq!(self.scene(), close_up);
    }

    /// Steps the wheel of `hotspot` until `number` shows `value`.
    fn set_wheel(&mut self, hotspot: u32, number: u32, value: u16) {
        for _ in 0..12 {
            if self.value(number) == value {
                return;
            }
            self.press_wheel(hotspot);
        }
        panic!("the wheel never shows {value}");
    }

    /// Raises the bridge from the wheels: sets the clock to the engine's time and
    /// presses the button.
    fn raise_bridge(&mut self) {
        self.set_wheel(HOUR_WHEEL, HOUR, ANSWER_TIME.0);
        self.set_wheel(MINUTE_WHEEL, MINUTE, ANSWER_TIME.1);
        self.walk_to(WHEELS);
        self.use_hotspot(BUTTON);
        assert_eq!(self.value(BRIDGE), 1);
    }

    fn pull(&mut self, hotspot: u32, held: bool) {
        assert!(
            self.try_use_where(|b| lever(b, hotspot, held)),
            "no lever {hotspot} at {:?}",
            self.gears()
        );
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_clock_raises_the_bridge_and_the_gears_open_the_way_to_the_stairs() {
    let Some(mut p) = player() else {
        return;
    };
    p.walk_to(WHEELS);
    println!("to the wheels: {} keys", p.keys.len());
    // At twelve o'clock the button only clicks.
    let state = p.progress();
    p.use_hotspot(BUTTON);
    assert_eq!((p.scene(), p.progress()), (WHEELS, state));
    p.raise_bridge();
    // A step off the time and the button lowers it again; back, it raises it.
    p.press_wheel(MINUTE_WHEEL);
    p.walk_to(WHEELS);
    p.use_hotspot(BUTTON);
    assert_eq!(p.value(BRIDGE), 0);
    for _ in 0..11 {
        p.press_wheel(MINUTE_WHEEL);
    }
    p.walk_to(WHEELS);
    p.use_hotspot(BUTTON);
    assert_eq!(p.value(BRIDGE), 1);

    // Across the bridge: the clock tower's marker switch, and the gears.
    p.walk_to(SWITCH_CARD);
    p.walk_to(GEARS_CARD);
    assert_eq!((p.value(GEARS_OPEN), p.gears()), (0, ([0; 3], 0)));
    p.pull(LEFT_LEVER, false);
    assert_eq!(p.gears(), ([1, 1, 0], 1));
    p.use_hotspot(RESET_LEVER);
    assert_eq!(p.gears(), ([0; 3], 0));
    // Held twice on the left, and the right lever pulled: the engine's positions.
    p.pull(LEFT_LEVER, true);
    p.pull(LEFT_LEVER, true);
    assert_eq!(p.gears(), ([2, 1, 0], 4));
    assert!(!p.try_use_where(|b| opens(b) && b.id.0 % ld_myst::BUTTON_ID_STEP != RIGHT_LEVER));
    assert!(p.try_use_where(opens));
    assert_eq!(p.value(GEARS_OPEN), 1);
    p.walk_to(STAIRS);
    println!("to the stairs: {} keys", p.keys.len());

    // The reset lever shuts them again.
    p.walk_to(GEARS_CARD);
    p.use_hotspot(RESET_LEVER);
    assert_eq!((p.value(GEARS_OPEN), p.gears()), (0, ([0; 3], 0)));
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_face_shows_the_time_only_on_the_hands_close_ups() {
    let Some(p) = player() else {
        return;
    };
    // The still each scene shows at a time, the rest of the state as it starts.
    let still = |scene: SceneId, hour: u16, minute: u16| {
        let scene = p.disc.scene(scene).unwrap();
        scene.still_in(&|id: VariableId| match id.0 {
            HOUR => hour,
            MINUTE => minute,
            _ => p.disc.variable(id).map_or(0, |v| v.initial),
        })
    };
    let times = || (0..12).flat_map(|h| (0..12).map(move |m| (h, m)));
    // Every view of the tower shows the face at twelve, whatever the time: the shore
    // shows only the wheels' picture by it, each wheel's step modulo 3.
    for view in VIEWS {
        for (h, m) in times() {
            assert_eq!(
                still(SceneId(view), h, m),
                still(SceneId(view), h % 3, m % 3),
                "{view} at {h} {m}"
            );
        }
    }
    // The hour's close-up shows the hour alone, the minute's the minute alone, each
    // with a still for each of the hand's twelve places.
    for (close_up, hand) in [(HOUR_CLOSE_UP, 0), (MINUTE_CLOSE_UP, 1)] {
        let mut stills = BTreeSet::new();
        for (h, m) in times() {
            let shown = still(close_up, h, m);
            let only = if hand == 0 { (h, 0) } else { (0, m) };
            assert_eq!(
                shown,
                still(close_up, only.0, only.1),
                "{close_up} at {h} {m}"
            );
            stills.insert(shown);
        }
        assert_eq!(stills.len(), 12, "{close_up}");
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_gears_open_only_at_the_engine_s_positions() {
    let Some(mut p) = player() else {
        return;
    };
    p.raise_bridge();
    p.walk_to(GEARS_CARD);
    let scene = p.disc.scene(GEARS_CARD).unwrap().clone();
    // A lever's button: its own gear, and whether it is the held half, below the other.
    let lever_of = |button: &Button| -> Option<(usize, bool)> {
        let hotspot = button.id.0 % ld_myst::BUTTON_ID_STEP;
        let own = match hotspot {
            LEFT_LEVER => 0,
            RIGHT_LEVER => 2,
            _ => return None,
        };
        let top = scene
            .buttons
            .iter()
            .filter(|b| b.id.0 % ld_myst::BUTTON_ID_STEP == hotspot)
            .map(|b| b.rect.top)
            .min()?;
        Some((own, button.rect.top != top))
    };

    // Every state the keys reach without leaving the gears, from arriving.
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let (mut shut, mut opened) = (BTreeSet::new(), 0);
    while let Some(state) = queue.pop_front() {
        let gears = GEARS.map(|n| p.value_in(&state, n));
        let weight = p.value_in(&state, WEIGHT);
        let open = p.value_in(&state, GEARS_OPEN);
        if open == 0 {
            shut.insert((gears, weight));
        }
        // The levers play clips, which end on a wait.
        for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) != GEARS_CARD {
                continue;
            }
            if key == Key::Enter && open == 0 {
                let menu = p.program.menu(state.menu).unwrap();
                // A clip's menus have no buttons of the scene's.
                let button = menu
                    .button(state.button)
                    .and_then(|b| scene.buttons.iter().find(|s| s.id == b.source));
                if let Some((own, held)) = button.and_then(lever_of) {
                    let mut to = gears;
                    to[own] = (to[own] + 1) % 3;
                    to[1] = (to[1] + if held { 2 } else { 1 }) % 3;
                    let steps = if held { 2 } else { 1 };
                    assert!(weight + steps <= WEIGHT_BOTTOM);
                    let opens = to == ANSWER_GEARS;
                    // The lever's clip plays before the gears open.
                    let mut after = next;
                    while p.program.menu(after.menu).unwrap().plays_clips() {
                        after = vm.press(after, Key::Wait).unwrap();
                    }
                    assert_eq!(p.value_in(&after, GEARS_OPEN), u16::from(opens));
                    opened += usize::from(opens);
                }
            }
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    assert!(opened > 0);
    println!(
        "{} states in the gears, {} positions of the gears and the weight while shut",
        seen.len(),
        shut.len()
    );
}
