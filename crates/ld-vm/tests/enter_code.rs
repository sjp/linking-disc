//! Entering a save code from the title menu, on the synthetic disc with state given
//! checkpoints: every code of its layout typed on the keypad loads what the codec
//! decodes it to, or shows the "code not recognised" screen without touching the game
//! state, also when a code's restore rules put game state back; *Delete* takes off the last symbol at every position; the arrow keys move
//! through the keypad as a grid.

use std::collections::BTreeSet;

use ld_compile::enter_code::{DELETE, OK, TITLE_MENU, TRY_AGAIN, symbol_button};
use ld_compile::remote::ENTER_CODE;
use ld_compile::savecode::{Code, DecodeError, SaveCodes};
use ld_compile::{
    AdjacencyOverrides, Allocation, CompiledDisc, Limits, ProgramRegister, allocate, compile,
};
use ld_ir::{ButtonId, Condition, Disc, Effect, Life, Restore, SceneId, VideoStandard};
use ld_testkit::state::{DIAL, LEVER, Model, checkpointed_disc};
use ld_vm::{FindingKind, Key, Options, Report, State, Vm, check, checkpoint_codes};

fn disc() -> Disc {
    let disc = checkpointed_disc();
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

/// Both backends' limits, titlesets small enough to spread the scenes over several,
/// and program chains so small that every chain is split.
fn all_limits() -> Vec<Limits> {
    let mut all = vec![Limits::NATIVE, Limits::DVDAUTHOR];
    all.push(Limits {
        menus_per_titleset: 40,
        ..Limits::NATIVE
    });
    for commands_per_pgc in [3, 6] {
        all.push(Limits {
            commands_per_pgc,
            ..Limits::NATIVE
        });
    }
    all
}

/// `state` with the button that came from `source` selected, and Enter pressed.
fn press(vm: &Vm<'_>, state: State, source: ButtonId) -> State {
    let menu = vm.disc().menu(state.menu).unwrap();
    let button = menu
        .buttons
        .iter()
        .find(|b| b.source == source)
        .unwrap_or_else(|| panic!("{} has no {source}", menu.scene));
    vm.press(
        State {
            button: button.number,
            ..state
        },
        Key::Enter,
    )
    .unwrap()
}

fn scene(vm: &Vm<'_>, state: &State) -> SceneId {
    vm.disc().menu(state.menu).unwrap().scene
}

/// A state of play away from the start (the lever up, in the dial room), and the
/// empty keypad the title menu's *Enter code* shows from there.
fn keypad(vm: &Vm<'_>) -> (State, State) {
    let start = vm.start().unwrap();
    let lever = press(vm, start, ButtonId(0));
    let playing = press(vm, lever, ButtonId(1));
    assert_eq!(scene(vm, &playing), SceneId(20));
    let title = vm.press(playing, Key::Title).unwrap();
    let keypad = press(vm, title, ENTER_CODE);
    assert_eq!(scene(vm, &keypad), SceneId::keypad(0));
    (playing, keypad)
}

/// The state `code` typed on the keypad `keypad` leads to, once *OK* is pressed.
fn enter(vm: &Vm<'_>, keypad: State, code: &[u8]) -> State {
    let mut state = keypad;
    let from = (0..=3)
        .find(|&t| SceneId::keypad(t) == scene(vm, &keypad))
        .expect("a keypad");
    for (typed, &symbol) in (from + 1..).zip(code) {
        state = press(vm, state, symbol_button(symbol));
        assert_eq!(scene(vm, &state), SceneId::keypad(typed));
    }
    press(vm, state, OK)
}

/// Checks that `loaded` is play as loading `code` puts it, or the "code not
/// recognised" screen with the game as it was in `playing`. Returns the codec's
/// refusal, if any.
fn loads(
    disc: &Disc,
    codes: &SaveCodes,
    allocation: &Allocation,
    vm: &Vm<'_>,
    playing: &State,
    loaded: &State,
    code: &Code,
) -> Option<DecodeError> {
    let gprms = &loaded.registers.gprms;
    let accumulators = [ProgramRegister::SaveCode, ProgramRegister::SaveCodeRest];
    match codes.decode(code) {
        Ok(checkpoint) => {
            let mut model = Model {
                scene: checkpoint.scene,
                values: checkpoint.values,
            };
            model.enter(disc, checkpoint.scene, None);
            let menu = vm.disc().menu(loaded.menu).unwrap();
            assert_eq!(menu.scene, model.scene, "{code}");
            assert_eq!(menu.still, Some(model.still(disc)), "{code}");
            for v in &disc.variables {
                if let Life::Local(list) = &v.life
                    && !list.contains(&model.scene)
                {
                    continue;
                }
                let value = allocation.fields[&v.id].value(gprms);
                assert_eq!(value, model.value(v.id), "{code}: {}", v.id);
            }
            for r in accumulators {
                assert_eq!(gprms[usize::from(r.gprm())], 0, "{code}");
            }
            None
        }
        Err(e) => {
            assert_eq!(scene(vm, loaded), SceneId::CODE_NOT_RECOGNISED, "{code}");
            // Nothing of the game changed: the scene and the state registers.
            assert_eq!(gprms[0], playing.registers.gprms[0], "{code}");
            for g in allocation.state_gprms().iter() {
                let g = usize::from(g);
                assert_eq!(gprms[g], playing.registers.gprms[g], "{code}");
            }
            Some(e)
        }
    }
}

/// Types every code of `disc`'s layout on the keypad, typing each prefix once, and
/// checks what each loads: the number of codes accepted, and the kinds of the codec's
/// refusals.
fn type_every_code(disc: &Disc, limits: &Limits) -> (usize, BTreeSet<String>) {
    let codes = SaveCodes::new(disc).unwrap().unwrap();
    let length = codes.len();
    let program = program(disc, limits);
    let allocation = allocate(disc, limits).unwrap();
    let vm = Vm::new(&program);
    let (playing, empty) = keypad(&vm);
    let mut accepted = 0;
    let mut refused = BTreeSet::new();
    let mut prefixes = vec![(Vec::new(), empty)];
    while let Some((typed, state)) = prefixes.pop() {
        if typed.len() == length {
            let loaded = press(&vm, state, OK);
            let code = Code(typed);
            match loads(disc, &codes, &allocation, &vm, &playing, &loaded, &code) {
                None => accepted += 1,
                Some(e) => {
                    let kind = format!("{e:?}");
                    refused.insert(kind.split([' ', '(']).next().unwrap().to_owned());
                }
            }
            continue;
        }
        for symbol in 0..32u8 {
            let next = press(&vm, state, symbol_button(symbol));
            let mut code = typed.clone();
            code.push(symbol);
            prefixes.push((code, next));
        }
    }
    (accepted, refused)
}

#[test]
fn every_code_loads_what_the_codec_decodes() {
    let disc = disc();
    assert_eq!(SaveCodes::new(&disc).unwrap().unwrap().len(), 3);
    for limits in all_limits() {
        let (accepted, refused) = type_every_code(&disc, &limits);
        // Every state of progress at each checkpoint has a code, and the check
        // symbol, the unused bits and the ranges all refuse some.
        let progress: usize = 2 * 6 * 4;
        assert_eq!(accepted, 2 * progress, "{limits:?}");
        assert_eq!(refused.len(), 3, "{limits:?}");
    }
}

#[test]
fn a_code_s_restore_rules_put_game_state_back() {
    // The dial is game state rather than progress, and a code with the lever up puts
    // it at 5, as if the lever stood for it.
    let mut disc = disc();
    for v in &mut disc.variables {
        if v.id == DIAL {
            v.life = Life::Game;
        }
    }
    disc.checkpoints.as_mut().unwrap().restore.push(Restore {
        when: Condition::equals(LEVER, 1),
        effect: Effect::Set {
            variable: DIAL,
            value: 5,
        },
    });
    disc.validate().unwrap();
    for limits in [Limits::NATIVE, Limits::DVDAUTHOR] {
        let (accepted, refused) = type_every_code(&disc, &limits);
        // The lever and the flags fill their bits, so no value is out of range.
        assert_eq!(accepted, 2 * 2 * 4, "{limits:?}");
        assert_eq!(refused.len(), 2, "{limits:?}");
    }
}

#[test]
fn a_wrong_check_symbol_or_a_short_code_shows_the_error_screen() {
    let disc = disc();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let mut values = disc
        .variables
        .iter()
        .map(|v| (v.id, 1))
        .collect::<std::collections::BTreeMap<_, _>>();
    values.insert(ld_testkit::state::FLAGS, 7);
    let code = codes.encode(SceneId(30), &values).unwrap();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let vm = Vm::new(&program);
        let (playing, empty) = keypad(&vm);
        let loaded = enter(&vm, empty, &code.0);
        assert_eq!(scene(&vm, &loaded), SceneId(30));
        for wrong in 0..32 {
            let mut typed = code.0.clone();
            if typed[2] == wrong {
                continue;
            }
            typed[2] = wrong;
            let refused = enter(&vm, empty, &typed);
            assert_eq!(scene(&vm, &refused), SceneId::CODE_NOT_RECOGNISED);
        }
        // OK before the code is whole.
        for typed in 0..codes.len() {
            let short = enter(&vm, empty, &code.0[..typed]);
            assert_eq!(scene(&vm, &short), SceneId::CODE_NOT_RECOGNISED);
        }
        // From the error screen: the keypad again, empty, or the title menu, from
        // which the pause menu's Resume goes back to play as it was.
        let refused = enter(&vm, empty, &[0, 0, 1]);
        let again = press(&vm, refused, TRY_AGAIN);
        assert_eq!(scene(&vm, &again), SceneId::keypad(0));
        assert_eq!(scene(&vm, &enter(&vm, again, &code.0)), SceneId(30));
        let title = press(&vm, refused, TITLE_MENU);
        assert_eq!(scene(&vm, &title), SceneId::TITLE_MENU);
        let paused = vm.press(title, Key::Menu).unwrap();
        let resumed = vm.press(paused, Key::Enter).unwrap();
        assert_eq!(resumed.menu, playing.menu);
    }
}

#[test]
fn delete_takes_off_the_last_symbol_at_every_position() {
    let disc = disc();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let mut values: std::collections::BTreeMap<_, _> =
        disc.variables.iter().map(|v| (v.id, 1)).collect();
    values.insert(ld_testkit::state::FLAGS, 2);
    let code = codes.encode(SceneId(30), &values).unwrap();
    let length = codes.len();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let vm = Vm::new(&program);
        let (_, empty) = keypad(&vm);
        // Delete on the empty keypad leaves it as it is.
        let deleted = press(&vm, empty, DELETE);
        assert_eq!(deleted.menu, empty.menu);
        let mut states = vec![empty];
        for &symbol in &code.0 {
            let last = *states.last().unwrap();
            states.push(press(&vm, last, symbol_button(symbol)));
        }
        for typed in 1..=length {
            // Type a wrong symbol, delete it, and finish the code.
            let wrong = (code.0[typed - 1] + 1) % 32;
            let mistyped = press(&vm, states[typed - 1], symbol_button(wrong));
            let deleted = press(&vm, mistyped, DELETE);
            assert_eq!(deleted.menu, states[typed - 1].menu, "{limits:?}");
            if typed > 1 {
                assert_eq!(deleted.registers, states[typed - 1].registers);
            }
            let loaded = enter(&vm, deleted, &code.0[typed - 1..]);
            assert_eq!(scene(&vm, &loaded), SceneId(30), "{limits:?}: {typed}");
        }
        // A symbol on the full keypad does nothing.
        let full = states[length];
        let pressed = press(&vm, full, symbol_button(0));
        assert_eq!(
            (pressed.menu, pressed.registers),
            (full.menu, full.registers)
        );
    }
}

#[test]
fn the_arrow_keys_move_through_the_keypad_as_a_grid() {
    let disc = disc();
    let program = program(&disc, &Limits::NATIVE);
    let vm = Vm::new(&program);
    let (_, empty) = keypad(&vm);
    let menu = program.menu(empty.menu).unwrap();
    let number = |id: ButtonId| menu.buttons.iter().find(|b| b.source == id).unwrap();
    assert_eq!(menu.button(empty.button).unwrap().source, symbol_button(0));
    for value in 0..32u8 {
        let b = number(symbol_button(value));
        let source = |n: u32| menu.button(n).unwrap().source;
        let (row, column) = (value / 8, value % 8);
        if column < 7 {
            assert_eq!(source(b.right), symbol_button(value + 1));
        }
        if column > 0 {
            assert_eq!(source(b.left), symbol_button(value - 1));
        }
        if row < 3 {
            assert_eq!(source(b.down), symbol_button(value + 8));
        } else {
            assert!([DELETE, OK].contains(&source(b.down)));
        }
        if row > 0 {
            assert_eq!(source(b.up), symbol_button(value - 8));
        }
    }
    let delete = number(DELETE);
    assert_eq!(menu.button(delete.right).unwrap().source, OK);
}

#[test]
fn the_checks_pass_and_the_loader_s_cost_is_small() {
    let disc = disc();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let options = Options {
            allow: [FindingKind::UnusedMenu].into(),
            ..Options::default()
        };
        let report = check(&program, &options);
        assert!(report.passed(), "{limits:?}: {:?}", report.findings);
        for (at, n) in program.command_counts(limits.authoring) {
            assert!(n <= limits.commands_per_pgc, "{at}: {n}");
        }
        // Every keypad and the error screen are shown.
        for scene in (0..=3)
            .map(SceneId::keypad)
            .chain([SceneId::CODE_NOT_RECOGNISED])
        {
            assert!(report.paths.iter().any(|p| p.scene == scene), "{scene}");
        }
        if limits == Limits::NATIVE {
            let loader: Vec<usize> = program
                .command_counts(limits.authoring)
                .filter(|&(at, _)| program.menu(at).unwrap().scene == SceneId::LOAD_CODE)
                .map(|(_, n)| n)
                .collect();
            println!(
                "loader: {} chains, {} commands; {} states explored",
                loader.len(),
                loader.iter().sum::<usize>(),
                report.states
            );
        }
    }
}

#[test]
fn the_codes_given_reach_checkpoints_play_does_not() {
    let mut disc = disc();
    // The stair only by a code: the hall's button to it goes.
    let hall = disc
        .scenes
        .iter_mut()
        .find(|s| s.id == SceneId(10))
        .unwrap();
    hall.buttons.retain(|b| b.action.go_to != Some(SceneId(30)));
    disc.validate().unwrap();
    let program = program(&disc, &Limits::NATIVE);
    let stair = |r: &Report| r.paths.iter().any(|p| p.scene == SceneId(30));
    let sampled = check(&program, &Options::default());
    assert!(!stair(&sampled));
    let codes = checkpoint_codes(&disc);
    assert_eq!(codes.len(), 2);
    let report = check(
        &program,
        &Options {
            codes,
            ..Options::default()
        },
    );
    assert!(stair(&report));
    // The keypads explored once rather than for every state Title is pressed in.
    let every = check(
        &program,
        &Options {
            keypad_once: false,
            ..Options::default()
        },
    );
    assert!(
        sampled.states * 4 < every.states,
        "{} {}",
        sampled.states,
        every.states
    );
    assert_eq!(sampled.paths.len(), every.paths.len());
}
