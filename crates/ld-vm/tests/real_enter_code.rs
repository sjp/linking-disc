//! Myst Island's lowering with state, from the archive extracted from the real source
//! disc: for states of progress spread over every value of each progress variable, the
//! code the pause menu shows, typed on the title menu's keypad, loads the checkpoint
//! the codec decodes it to, and gives back the progress whenever the codec says a code
//! can. The archive is not in the repository, so the test is ignored by default; run
//! it with
//! `cargo test --release -p ld-vm --test real_enter_code -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::enter_code::{OK, symbol_button};
use ld_compile::remote::{ENTER_CODE, GET_SAVE_CODE};
use ld_compile::savecode::SaveCodes;
use ld_compile::show_code::{NEXT, symbol_screen};
use ld_compile::{AdjacencyOverrides, Limits, allocate, compile};
use ld_ir::{ButtonId, Life, MediaRef, SceneId, VariableId, VideoStandard};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};
use ld_vm::{Key, State, Vm};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// `state` with the button that came from `source` selected, and Enter pressed.
fn press(vm: &Vm<'_>, state: State, source: ButtonId) -> State {
    let menu = vm.disc().menu(state.menu).unwrap();
    let button = menu.buttons.iter().find(|b| b.source == source).unwrap();
    vm.press(
        State {
            button: button.number,
            ..state
        },
        Key::Enter,
    )
    .unwrap()
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_code_shown_loads_the_checkpoint_back() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack_with_state(&stack, &graph, &mut archive)
        .unwrap()
        .disc;
    let checkpoints = disc.checkpoints.clone().unwrap();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    // Some scenes have more menus than a titleset holds, and the clock tower's gears
    // clips that could take more bytes than its menus hold, until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &limits,
    )
    .unwrap();
    let allocation = allocate(&disc, &limits).unwrap();
    // What entering a code costs: the keypads, the error screen and the loader.
    let counts: Vec<(SceneId, usize)> = program
        .command_counts(limits.authoring)
        .map(|(at, n)| (program.menu(at).unwrap().scene, n))
        .collect();
    let keypads = counts
        .iter()
        .filter(|(s, _)| (0..=codes.len()).any(|t| SceneId::keypad(t) == *s))
        .count();
    let loader: Vec<usize> = counts
        .iter()
        .filter(|(s, _)| *s == SceneId::LOAD_CODE)
        .map(|&(_, n)| n)
        .collect();
    println!(
        "{keypads} keypads; the loader: {} chains of {:?} commands",
        loader.len(),
        loader
    );
    let vm = Vm::new(&program);
    let start = vm.start().unwrap();
    let here = program.menu(start.menu).unwrap().scene;
    let length = codes.len();
    let screens: BTreeMap<MediaRef, u8> = (0..length)
        .flat_map(|p| (0..32).map(move |v| (symbol_screen(p, length, v).still(), v)))
        .collect();

    // Every value of each progress variable, the others stepping along with it.
    let progress: Vec<(VariableId, u16)> = disc
        .variables
        .iter()
        .filter(|v| v.life == Life::Progress)
        .map(|v| (v.id, v.values))
        .collect();
    let most = progress.iter().map(|&(_, n)| n).max().unwrap();
    let (mut given_back, mut not) = (0, 0);
    for step in 0..most {
        for (k, &(moved, _)) in progress.iter().enumerate() {
            let values: BTreeMap<VariableId, u16> = progress
                .iter()
                .zip(0u16..)
                .map(|(&(id, n), i)| {
                    let v = if id == moved {
                        step
                    } else {
                        step * 7 + i * 3 + k as u16
                    };
                    (id, v % n)
                })
                .collect();
            let mut state = start;
            for (&id, &v) in &values {
                let f = allocation.fields[&id];
                let g = &mut state.registers.gprms[usize::from(f.gprm)];
                *g = (*g & !f.mask()) | v << f.offset;
            }
            // The code the pause menu shows.
            let paused = vm.press(state, Key::Menu).unwrap();
            let mut shown = press(&vm, paused, GET_SAVE_CODE);
            let mut code = Vec::new();
            for position in 0..codes.len() {
                let menu = program.menu(shown.menu).unwrap();
                code.push(screens[&menu.still.unwrap()]);
                if position + 1 < codes.len() {
                    shown = press(&vm, shown, NEXT);
                }
            }
            let named = checkpoints.named_in(here);
            let spelt = codes.spell(named, &values).unwrap();
            assert_eq!(code, spelt.0, "{values:?}");

            // Typed on the keypad.
            let title = vm.press(state, Key::Title).unwrap();
            let mut typed = press(&vm, title, ENTER_CODE);
            for &symbol in &code {
                typed = press(&vm, typed, symbol_button(symbol));
            }
            let loaded = press(&vm, typed, OK);
            let checkpoint = codes.decode(&spelt).unwrap();
            assert_eq!(program.menu(loaded.menu).unwrap().scene, checkpoint.scene);
            let restored: BTreeMap<VariableId, u16> = values
                .keys()
                .map(|&id| (id, allocation.fields[&id].value(&loaded.registers.gprms)))
                .collect();
            for (id, v) in &restored {
                assert_eq!(*v, checkpoint.values[id], "{values:?}");
            }
            if codes.encode(named, &values).is_ok() {
                assert_eq!(restored, values);
                given_back += 1;
            } else {
                not += 1;
            }
        }
    }
    println!(
        "{} codes of {} symbols typed: {given_back} give the progress back, {not} are \
         states no code stands for",
        given_back + not,
        codes.len()
    );
    assert!(given_back > 0);
}
