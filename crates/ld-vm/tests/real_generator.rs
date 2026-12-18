//! The generator and the circuit breakers of Myst Island, from the archive extracted
//! from the real source disc, lowered with state, compiled and played by `ld-vm`: each
//! button goes down and up on its close-up, adding and taking off its weight; past the
//! limit the breaker of the button's column trips, and its lever resets it once the
//! voltage is back within the limit, at each breaker; and the rocket opens with the
//! right power. In every state play reaches in the generator room, every combination
//! of the buttons is set, with the voltage it gives, and from the way into the
//! rocket's door, with every combination and breaker, the rocket is entered exactly
//! at the right voltage with no breaker tripped. The keys are found by walking and by
//! the buttons' hotspots, not written down. The archive is not in the repository, so
//! the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_generator -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};
use ld_vm::{Key, State};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The buttons down, the voltage and the tripped breaker.
const DOWN: u32 = 1119;
const VOLTAGE: u32 = 1131;
const TRIPPED: u32 = 1120;

/// The weight of each button, by hotspot, and the voltage the rocket needs, which is
/// also the most the breakers take.
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
const RIGHT: u16 = 59;

/// The cards: the generator, the close-ups of its buttons that the lowering adds, the
/// breakers nearest the generator room and nearest the rocket, the rocket's door and
/// the rocket.
const GENERATOR: SceneId = SceneId(4297);
const CLOSE_UPS: [u32; 10] = [
    42970, 42971, 42972, 42973, 42974, 42975, 42976, 42977, 42978, 42979,
];
const BREAKERS: [SceneId; 2] = [SceneId(4417), SceneId(4424)];
const DOOR: SceneId = SceneId(4537);
const ROCKET: SceneId = SceneId(4528);

/// The hotspots: a breaker's lever; the rocket's door, and the way in it opens.
const LEVER: u32 = 0;
const OPEN_DOOR: u32 = 1;
const GO_IN: u32 = 0;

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

/// The voltage of the buttons down.
fn voltage(down: u16) -> u16 {
    (0..10)
        .filter(|i| down & (1 << i) != 0)
        .map(|i| WEIGHTS[i])
        .sum()
}

/// The generator's card and the close-ups of its buttons.
fn generator_scenes() -> BTreeSet<SceneId> {
    CLOSE_UPS
        .iter()
        .map(|&c| SceneId(c))
        .chain([GENERATOR])
        .collect()
}

impl Player {
    /// Presses button `place` on its close-up, showing it first from the generator's
    /// card or another close-up.
    fn press_button(&mut self, place: usize) {
        let close_up = SceneId(CLOSE_UPS[place]);
        let hotspot = u32::try_from(place).unwrap();
        if self.scene() != close_up {
            self.use_hotspot(hotspot);
            assert_eq!(self.scene(), close_up);
        }
        let down = self.value(DOWN);
        self.use_hotspot(hotspot);
        assert_eq!(self.value(DOWN), down ^ (1 << place));
        assert_eq!(self.value(VOLTAGE), voltage(self.value(DOWN)));
    }

    /// Opens the rocket's door and goes in, if the power lets it.
    fn try_rocket(&mut self) -> bool {
        self.walk_to(DOOR);
        self.try_use(OPEN_DOOR) && self.try_use(GO_IN) && self.scene() == ROCKET
    }

    /// `state` with `variable` set to `value`.
    fn with(&self, mut state: State, variable: u32, value: u16) -> State {
        let field = self.allocation.fields[&VariableId(variable)];
        let g = &mut state.registers.gprms[usize::from(field.gprm)];
        *g = (*g & !field.mask()) | (value << field.offset);
        state
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_breakers_trip_and_reset_and_the_rocket_opens_with_the_right_power() {
    let Some(mut p) = player() else {
        return;
    };
    let generator = p.disc.scene(GENERATOR).unwrap();
    println!(
        "{} looks on the generator's card",
        generator.variants.len() + 1
    );
    let scenes = generator_scenes();
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| scenes.contains(&m.scene))
        .count();
    println!("{menus} menus for the generator and its close-ups");
    assert!(!p.try_rocket());
    // For each breaker: the other column's buttons, within the limit, and a button of
    // the breaker's column that takes the voltage past it.
    let cases = [
        (1u16, [5usize, 6, 7, 8, 9], 0usize),
        (2, [4, 0, 1, 2, 3], 7),
    ];
    for (breaker, others, over) in cases {
        let lever_card = BREAKERS[usize::from(breaker - 1)];
        let other_card = BREAKERS[usize::from(2 - breaker)];
        p.walk_to(GENERATOR);
        for place in others {
            p.press_button(place);
        }
        assert_eq!(p.value(TRIPPED), 0);
        p.press_button(over);
        assert!(p.value(VOLTAGE) > RIGHT);
        assert_eq!(p.value(TRIPPED), breaker);
        // Past the limit neither lever does anything.
        for card in [lever_card, other_card] {
            p.walk_to(card);
            assert!(!p.try_use(LEVER));
        }
        // Within it again, the breaker stays tripped until its own lever resets it.
        p.walk_to(GENERATOR);
        p.press_button(over);
        assert_eq!(p.value(TRIPPED), breaker);
        assert!(!p.try_rocket());
        p.walk_to(other_card);
        assert!(!p.try_use(LEVER));
        p.walk_to(lever_card);
        p.use_hotspot(LEVER);
        assert_eq!(p.value(TRIPPED), 0);
        p.walk_to(GENERATOR);
        for place in others {
            p.press_button(place);
        }
        assert_eq!(p.value(DOWN), 0);
    }
    // The wrong power does not open the rocket; the right one, from buttons found by
    // trying every combination, does.
    p.walk_to(GENERATOR);
    p.press_button(0);
    assert!(!p.try_rocket());
    let down = (0..1024u16).find(|&d| voltage(d) == RIGHT).unwrap();
    p.walk_to(GENERATOR);
    for place in 0..10 {
        if (down ^ p.value(DOWN)) & (1 << place) != 0 {
            p.press_button(place);
        }
    }
    assert_eq!(p.value(VOLTAGE), RIGHT);
    assert!(p.try_rocket());
    println!("{} keys", p.keys.len());
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_combination_is_set_and_the_rocket_is_entered_only_at_the_right_voltage() {
    let Some(mut p) = player() else {
        return;
    };
    // The state just before play enters the rocket's door.
    p.walk_to(DOOR);
    let trace = p.vm().run(&p.replays()).unwrap();
    let into_door = trace
        .steps
        .iter()
        .rev()
        .map(|s| s.state)
        .find(|s| p.scene_in(s) != DOOR)
        .unwrap();
    // Every state play reaches in the generator room, entered with no button down.
    p.walk_to(GENERATOR);
    let vm = p.vm();
    let scenes = generator_scenes();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut reached = BTreeSet::new();
    while let Some(state) = queue.pop_front() {
        let down = p.value_in(&state, DOWN);
        assert_eq!(p.value_in(&state, VOLTAGE), voltage(down));
        reached.insert((down, p.value_in(&state, TRIPPED)));
        for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
            let next = vm.press(state, key).unwrap();
            if scenes.contains(&p.scene_in(&next)) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    println!("{} states in the generator room", seen.len());
    let combinations: BTreeSet<u16> = reached.iter().map(|&(d, _)| d).collect();
    assert_eq!(combinations.len(), 1024);
    for &(down, tripped) in &reached {
        let over = voltage(down) > RIGHT;
        assert!(tripped != 0 || !over, "{down}");
    }
    // From the way into the rocket's door, with each combination and breaker: the
    // rocket is entered only at the right voltage with no breaker tripped.
    let mut entered = BTreeSet::new();
    for down in 0..1024u16 {
        for tripped in 0..3 {
            let state = p.with(into_door, DOWN, down);
            let state = p.with(state, VOLTAGE, voltage(down));
            let start = p.with(state, TRIPPED, tripped);
            let mut seen = BTreeSet::from([start]);
            let mut queue = VecDeque::from([start]);
            while let Some(state) = queue.pop_front() {
                for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
                    let next = vm.press(state, key).unwrap();
                    let there = p.scene_in(&next);
                    if there == ROCKET {
                        entered.insert((down, tripped));
                    } else if (there == DOOR || state == start) && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
    }
    let right: BTreeSet<(u16, u16)> = (0..1024u16)
        .filter(|&d| voltage(d) == RIGHT)
        .map(|d| (d, 0))
        .collect();
    println!("{} combinations give the right power", right.len());
    assert_eq!(entered, right);
}
