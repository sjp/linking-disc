//! The clock tower's gears of Myst Island, from the archive extracted from the real
//! source disc, lowered with state, compiled and played by `ld-vm`: across the bridge,
//! the levers open the gears only at the engine's positions, opening the way to the
//! stairs inside them, and the reset lever puts the gears and the weight back where
//! they start. The clock's wheels are not lowered yet, so the clock's button is made to
//! raise the bridge before lowering. The keys are found by walking and by the buttons'
//! effects, not written down. The archive is not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-vm --test real_gears -- --ignored --nocapture`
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
use ld_mohawk::{Action, Archive, Opcode, Script, ScriptEntry};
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

/// The bridge raised, the gears open, and the gears and the weight.
const BRIDGE: u16 = 12;
const GEARS_OPEN: u32 = 40;
const GEARS: [u32; 3] = [1113, 1114, 1115];
const MIDDLE_GEAR: u32 = 1114;
const WEIGHT: u32 = 1116;

/// The positions, top to bottom, the engine opens the gears at, 0 being where they
/// start; and the weight's steps to the floor.
const ANSWER_GEARS: [u16; 3] = [2, 2, 1];
const WEIGHT_BOTTOM: u16 = 9;

/// The cards: the wheels, the clock tower's marker switch across the bridge, the
/// gears, and the stairs inside them, which lead to the link to Mechanical.
const WHEELS: SceneId = SceneId(4006);
const SWITCH_CARD: SceneId = SceneId(4018);
const GEARS_CARD: SceneId = SceneId(4113);
const STAIRS: SceneId = SceneId(4286);

/// The clock's button, and the gears' levers.
const BUTTON: u16 = 0;
const RESET_LEVER: u32 = 2;
const RIGHT_LEVER: u32 = 3;
const LEFT_LEVER: u32 = 4;

/// Myst Island, with the clock's button made to raise the bridge, lowered with state,
/// compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let mut stack = Stack::read("myst", &mut archive).unwrap();
    let wheels = stack.cards.get_mut(&4006).unwrap();
    wheels.hotspots[usize::from(BUTTON)].action = Ok(Action::Script(Script {
        entries: vec![ScriptEntry {
            target: None,
            opcode: Opcode::SetVariable,
            var: BRIDGE,
            args: vec![1],
            tail: None,
        }],
        trailing: Vec::new(),
    }));
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    // Some scenes have more menus than a titleset holds until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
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
fn the_gears_open_the_way_to_the_stairs_and_the_reset_lever_shuts_them() {
    let Some(mut p) = player() else {
        return;
    };
    p.walk_to(WHEELS);
    p.use_hotspot(BUTTON.into());
    assert_eq!(p.value(BRIDGE.into()), 1);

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
fn the_gears_open_only_at_the_engine_s_positions() {
    let Some(mut p) = player() else {
        return;
    };
    p.walk_to(WHEELS);
    p.use_hotspot(BUTTON.into());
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
        for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) != GEARS_CARD {
                continue;
            }
            if key == Key::Enter && open == 0 {
                let menu = p.program.menu(state.menu).unwrap();
                let source = menu.button(state.button).unwrap().source;
                let button = scene.buttons.iter().find(|b| b.id == source).unwrap();
                if let Some((own, held)) = lever_of(button) {
                    let mut to = gears;
                    to[own] = (to[own] + 1) % 3;
                    to[1] = (to[1] + if held { 2 } else { 1 }) % 3;
                    let steps = if held { 2 } else { 1 };
                    assert!(weight + steps <= WEIGHT_BOTTOM);
                    let opens = to == ANSWER_GEARS;
                    assert_eq!(p.value_in(&next, GEARS_OPEN), u16::from(opens));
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
