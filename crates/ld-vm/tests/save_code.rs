//! The save code shown from the pause menu, on the synthetic disc with state given
//! checkpoints: in every state play reaches, *Get save code* and *Next* step through
//! screens that spell the codec's code for the state, one symbol each, and the screens
//! lead back to the pause menu and to play as it was.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_compile::remote::GET_SAVE_CODE;
use ld_compile::savecode::{EncodeError, SaveCodes};
use ld_compile::show_code::{NEXT, PAUSE, RESUME, symbol_screen};
use ld_compile::{
    AdjacencyOverrides, Allocation, CompiledDisc, Limits, Menu, ProgramRegister, allocate, compile,
};
use ld_ir::{
    AtEnd, Checkpoints, Condition, Disc, Effect, Kept, Life, MediaRef, Region, Restore, SceneId,
    VariableId, VideoStandard,
};
use ld_testkit::state::{DIAL, FLAGS, LEVER, stateful_disc};
use ld_vm::{FindingKind, Key, Options, State, Vm, check};

/// The synthetic disc with the lever, the dial and the flags kept by save codes (the
/// flags' upper two bits only, the lowest given back when both are set), and two
/// checkpoints: the hall, which a code shown in the hall or the dial room names, and
/// the stair.
fn disc() -> Disc {
    let mut disc = stateful_disc();
    for v in &mut disc.variables {
        if [LEVER, DIAL, FLAGS].contains(&v.id) {
            v.life = Life::Progress;
        }
    }
    disc.checkpoints = Some(Checkpoints {
        scenes: vec![SceneId(10), SceneId(30)],
        kept: vec![Kept {
            variable: FLAGS,
            low: 1,
            width: 2,
        }],
        restore: vec![Restore {
            when: Condition::equals(FLAGS, 6),
            effect: Effect::Add {
                variable: FLAGS,
                amount: 1,
                at_end: AtEnd::Clamp,
            },
        }],
        regions: vec![Region {
            checkpoint: SceneId(10),
            scenes: vec![SceneId(10), SceneId(20)],
        }],
    });
    disc.validate().unwrap();
    disc
}

fn program(disc: &Disc, limits: &Limits) -> CompiledDisc {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The limits of the state tests: both backends', titlesets small enough that the
/// scenes are spread over several (a symbol's 32 screens and its chain stay together),
/// and program chains so small that every chain is split.
fn all_limits() -> Vec<Limits> {
    let mut all = vec![Limits::NATIVE, Limits::DVDAUTHOR];
    for base in [Limits::NATIVE, Limits::DVDAUTHOR] {
        all.push(Limits {
            menus_per_titleset: 40,
            ..base
        });
    }
    for commands_per_pgc in [3, 4, 6] {
        all.push(Limits {
            commands_per_pgc,
            ..Limits::NATIVE
        });
    }
    all
}

/// Every state the machine reaches from first play with any keys.
fn reachable(vm: &Vm<'_>) -> BTreeSet<State> {
    let start = vm.start().unwrap();
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen
}

/// The symbol and value each still of a code of `length` symbols shows.
fn screens(length: usize) -> BTreeMap<MediaRef, (usize, u8)> {
    (0..length)
        .flat_map(|p| (0..32).map(move |v| (symbol_screen(p, length, v).still(), (p, v))))
        .collect()
}

/// The symbol and value of the save code a menu shows, if it shows one.
fn symbol_of(menu: &Menu, screens: &BTreeMap<MediaRef, (usize, u8)>) -> Option<(usize, u8)> {
    let found = screens.get(&menu.still?).copied()?;
    (SceneId::save_code(found.0) == menu.scene).then_some(found)
}

/// Every progress variable's value in `state`.
fn progress(disc: &Disc, allocation: &Allocation, state: &State) -> BTreeMap<VariableId, u16> {
    disc.variables
        .iter()
        .filter(|v| v.life == Life::Progress)
        .map(|v| (v.id, allocation.fields[&v.id].value(&state.registers.gprms)))
        .collect()
}

/// `state` with the button that came from `source` selected.
fn select(program: &CompiledDisc, state: State, source: ld_ir::ButtonId) -> State {
    let menu = program.menu(state.menu).unwrap();
    let button = menu.buttons.iter().find(|b| b.source == source).unwrap();
    State {
        button: button.number,
        ..state
    }
}

#[test]
fn every_reachable_state_shows_the_codec_s_code() {
    let disc = disc();
    let checkpoints = disc.checkpoints.as_ref().unwrap();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let length = codes.len();
    let table = screens(length);
    let scratch = usize::from(ProgramRegister::Scratch.gprm());
    let save = usize::from(ProgramRegister::SaveCode.gprm());
    let mut counts = Vec::new();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let allocation = allocate(&disc, &limits).unwrap();
        let vm = Vm::new(&program);
        let scene = |state: &State| program.menu(state.menu).unwrap().scene;
        let mut states = 0;
        let mut named = BTreeSet::new();
        let mut not_given_back = 0;
        for state in reachable(&vm) {
            let here = scene(&state);
            if here.is_screen() {
                continue;
            }
            states += 1;
            let values = progress(&disc, &allocation, &state);
            let checkpoint = checkpoints.named_in(here);
            named.insert(checkpoint);
            let expected = codes.spell(checkpoint, &values).unwrap();
            match codes.encode(checkpoint, &values) {
                Ok(code) => assert_eq!(code, expected),
                Err(EncodeError::NotRestored { .. }) => not_given_back += 1,
                Err(e) => panic!("{e}"),
            }

            // Menu, Get save code, then Next on each screen.
            let paused = vm.press(state, Key::Menu).unwrap();
            let mut shown = vm
                .press(select(&program, paused, GET_SAVE_CODE), Key::Enter)
                .unwrap();
            let mut spelt = Vec::new();
            for position in 0..length {
                let menu = program.menu(shown.menu).unwrap();
                let (p, value) = symbol_of(menu, &table)
                    .unwrap_or_else(|| panic!("{limits:?}: {} is not a symbol", menu.scene));
                assert_eq!(p, position, "{limits:?}");
                spelt.push(value);
                assert_eq!(shown.registers.gprms[scratch], 0);
                assert_eq!(shown.registers.gprms[save], 0);
                let first = menu.button(shown.button).unwrap().source;
                if position + 1 < length {
                    assert_eq!(first, NEXT);
                    shown = vm.press(shown, Key::Enter).unwrap();
                }
            }
            assert_eq!(spelt, expected.0, "{limits:?}: {here} with {values:?}");

            // From the last screen, back to the pause menu, and on to play.
            let pause = vm
                .press(select(&program, shown, PAUSE), Key::Enter)
                .unwrap();
            assert_eq!(scene(&pause), SceneId::PAUSE_MENU);
            let resumed = vm.press(pause, Key::Enter).unwrap();
            assert_eq!(resumed.menu, state.menu, "{limits:?}");
            let resumed = vm
                .press(select(&program, shown, RESUME), Key::Enter)
                .unwrap();
            assert_eq!(resumed.menu, state.menu, "{limits:?}");
            for g in 0..resumed.registers.gprms.len() {
                if g != scratch && g != save {
                    assert_eq!(resumed.registers.gprms[g], state.registers.gprms[g]);
                }
            }
        }
        assert_eq!(named.len(), 2, "{limits:?}");
        assert!(not_given_back > 0, "{limits:?}");
        counts.push(states);
    }
    assert!(counts[0] > 50, "{counts:?}");
    assert!(counts.iter().all(|&n| n == counts[0]), "{counts:?}");
}

#[test]
fn the_checks_pass_with_the_save_code_s_screens() {
    let disc = disc();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let table = screens(codes.len());
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let options = Options {
            allow: [FindingKind::UnusedMenu].into(),
            ..Options::default()
        };
        let report = check(&program, &options);
        assert!(report.passed(), "{limits:?}: {:?}", report.findings);
        if limits.menus_per_titleset == 40 {
            assert!(program.titlesets.len() > 1, "{limits:?}");
        }
        // Every symbol's screens and chain are there, and the stills of the screens.
        for position in 0..codes.len() {
            assert!(
                program
                    .menus()
                    .any(|(_, m)| m.scene == SceneId::save_code(position))
            );
        }
        let screens = program
            .menus()
            .filter(|(_, m)| symbol_of(m, &table).is_some())
            .count();
        assert_eq!(screens + 2, program.screens.len(), "{limits:?}");
        for (at, n) in program.command_counts(limits.authoring) {
            assert!(n <= limits.commands_per_pgc, "{at}: {n}");
        }
    }
}
