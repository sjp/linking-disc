//! The two authoring backends play a disc alike, as `ld-vm` plays its program.
//!
//! The disc is built for each standard natively and with dvdauthor, each under its own
//! limits. For each build, `ld-vm` explores the compiled program from first play; then,
//! from every state it reaches (a menu, its selected button and the registers), every
//! key of the
//! remote is pressed on the disc image in libdvdnav, through a small C program
//! (`tests/dvdnav/replay.c`) that replays the key sequences from first play. At every
//! step the image must show the menu and button `ld-vm` shows, and the NAV pack's
//! highlight information must give the program's buttons their rectangles and
//! neighbours. libdvdread must not complain of anything in either image.
//!
//! Between the backends, each look of each scene (its still and the buttons shown, one
//! menu each) must have the same highlight information,
//! colours included, resolved through each program chain's palette (the backends order
//! the palette differently). The colours of a pixel index the menu's overlay does not
//! use are left out: they never show, and spumux, which reads the colours from the
//! overlay's pictures, makes them black and transparent where the native muxer writes
//! the same colours on every menu.
//!
//! The synthetic disc is checked by default. Myst Island needs the real source disc in
//! `source/`, so its test is ignored by default; run it with
//! `cargo test -p linking-disc --test parity -- --ignored`.
//!
//! The builds need the pinned external tools, and the replay a C compiler, `pkg-config`
//! and libdvdnav's development files; the tests are skipped, with a message, where one
//! is missing.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_cache::Digest;
use ld_cache::fs::sorted_dir_entries;
use ld_cache::tools::find_in_path;
use ld_compile::enter_code::DELETE;
use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, MenuRef};
use ld_dvd::{DiscMedia, menu_overlay};
use ld_ir::{ButtonId, MediaRef, SceneId, VideoStandard};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game, start_card};
use ld_testkit::ScratchDir;
use ld_vm::{FindingKind, Key, Options, State, Vm, checkpoint_codes, compile_pruned};
use serde_json::Value;

/// The ages `build` builds the game from, in its order.
const AGES: [&str; 6] = ["myst", "stone", "mechan", "selen", "channel", "dunny"];

/// The backends, as `build --backend` names them, and the limits each compiles under.
const BACKENDS: [(&str, Limits); 2] =
    [("native", Limits::NATIVE), ("dvdauthor", Limits::DVDAUTHOR)];

/// Whether every tool the builds and the replay need is installed; prints which is not.
fn tools_installed() -> bool {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    for tool in [
        "ffmpeg",
        "spumux",
        "dvdauthor",
        "genisoimage",
        "cc",
        "pkg-config",
    ] {
        if find_in_path(tool, &path).is_none() {
            eprintln!("skipped: {tool} is not installed");
            return false;
        }
    }
    let found = Command::new("pkg-config")
        .args(["--exists", "dvdnav", "dvdread"])
        .status()
        .expect("failed to run pkg-config");
    if !found.success() {
        eprintln!("skipped: the libdvdnav and libdvdread development files are not installed");
        return false;
    }
    true
}

fn run(command: &mut Command) -> Output {
    let output = command.output().expect("failed to run a tool");
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

/// Compiles the replay program into `dir`.
fn compile_replay(dir: &Path) -> PathBuf {
    let flags = run(Command::new("pkg-config").args(["--cflags", "--libs", "dvdnav", "dvdread"]));
    let flags = String::from_utf8(flags.stdout).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dvdnav/replay.c");
    let binary = dir.join("replay");
    run(Command::new("cc")
        .args(["-Wall", "-O1", "-o"])
        .arg(&binary)
        .arg(&source)
        .args(flags.split_whitespace()));
    binary
}

/// The program `build` compiled in the work cache under `dir` for `standard` under
/// `limits`, and for each of its menus which pixel indices its highlight overlay uses.
fn program(
    dir: &Path,
    standard: VideoStandard,
    limits: &Limits,
) -> (CompiledDisc, BTreeMap<MenuRef, [bool; 4]>, Vec<Vec<u8>>) {
    // The ages as `build` lowers them: each whose archive was extracted, with cards.
    let files = sorted_dir_entries(&dir.join("work/extract"))
        .unwrap()
        .iter()
        .map(|e| e.path().join("files"))
        .find(|p| p.join("myst.dat").is_file())
        .expect("the build extracted myst.dat");
    let mut archives = Vec::new();
    let mut stacks = Vec::new();
    for name in AGES {
        let path = files.join(format!("{name}.dat"));
        if !path.is_file() {
            continue;
        }
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(name, &mut archive).unwrap();
        if !stack.cards.is_empty() {
            stacks.push(stack);
            archives.push(archive);
        }
    }
    let graphs: Vec<NavGraph> = stacks
        .iter()
        .map(|s| NavGraph::build(s, start_card(&s.name).unwrap()).unwrap())
        .collect();
    let mut ages: Vec<Age<'_, _>> = stacks
        .iter()
        .zip(&graphs)
        .zip(archives.iter_mut())
        .map(|((stack, graph), archive)| Age {
            stack,
            graph,
            archive,
        })
        .collect();
    let game = lower_game(&mut ages).unwrap();
    let options = Options {
        allow: [FindingKind::StateBound].into(),
        ..Options::default()
    };
    let pruned = compile_pruned(
        &game.disc,
        &AdjacencyOverrides::default(),
        standard,
        limits,
        &options,
    )
    .unwrap();
    let program = pruned.program;
    let media = DiscMedia::new(&pruned.disc, BTreeMap::new());
    let inks = program
        .menus()
        .map(|(at, _)| {
            let mut used = [false; 4];
            for ink in menu_overlay(&program, &media, at).unwrap().pixels() {
                used[usize::from(ink.index())] = true;
            }
            (at, used)
        })
        .collect();
    let codes = checkpoint_codes(&pruned.disc);
    (program, inks, codes)
}

/// Every state `ld-vm` reaches from first play, with the shortest key sequence to it,
/// breadth first with the keys in [`Key::ALL`] order; on the keypads, the symbols
/// typed are only those of a prefix of one of `codes` (the code of each checkpoint),
/// as every code typed in full would be far too many states.
fn states(vm: &Vm<'_>, codes: &[Vec<u8>]) -> Vec<(State, Vec<Key>)> {
    let program = vm.disc();
    let typed_on = |state: &State| {
        let scene = program.menu(state.menu).unwrap().scene;
        codes
            .first()
            .and_then(|c| (0..=c.len()).find(|&t| SceneId::keypad(t) == scene))
    };
    let start = vm.start().unwrap();
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([(start, Vec::new(), Vec::<u8>::new())]);
    let mut states = Vec::new();
    while let Some((state, keys, typed)) = queue.pop_front() {
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            let mut more = typed.clone();
            if key == Key::Enter && typed_on(&state).is_some() {
                let menu = program.menu(state.menu).unwrap();
                let source = menu.button(state.button).unwrap().source;
                if source == DELETE {
                    more.pop();
                } else if source.0 < 32 {
                    more.push(u8::try_from(source.0).unwrap());
                    if !codes.iter().any(|c| c.starts_with(&more)) {
                        continue;
                    }
                }
            }
            if typed_on(&next).is_none() {
                more.clear();
            }
            if seen.insert(next) {
                let mut to = keys.clone();
                to.push(key);
                queue.push_back((next, to, more));
            }
        }
        states.push((state, keys));
    }
    states
}

/// What the replay must print for `state`, reached by pressing `key` (`start` for first
/// play): the state line, then the lines of the buttons up to their colours.
fn expected(program: &CompiledDisc, key: &str, state: State) -> String {
    let menu = program.menu(state.menu).unwrap();
    let mut buttons: Vec<_> = menu.buttons.iter().collect();
    buttons.sort_by_key(|b| b.number);
    let mut lines = vec![format!(
        "{key}: titleset {} menu {} button {} of {}",
        state.menu.titleset,
        state.menu.menu,
        state.button,
        buttons.len()
    )];
    for b in buttons {
        let r = b.rect;
        lines.push(format!(
            "  {}: {},{}-{},{} up {} down {} left {} right {}",
            b.number,
            r.left,
            r.top,
            r.right - 1,
            r.bottom - 1,
            b.up,
            b.down,
            b.left,
            b.right
        ));
    }
    lines.join("\n")
}

/// A button line of the replay with the colours of the pixel indices that `used` says
/// are not used replaced by `-`. The replay gives the four colours of each state from
/// pixel index 3 down to 0.
fn mask(line: &str, used: [bool; 4]) -> String {
    let (head, colours) = line.split_once(" highlight ").unwrap();
    let (highlight, select) = colours.split_once(" select ").unwrap();
    let keep = |states: &str| -> String {
        let kept: Vec<&str> = states
            .split(' ')
            .zip([3, 2, 1, 0])
            .map(|(c, index)| if used[index] { c } else { "-" })
            .collect();
        kept.join(" ")
    };
    format!(
        "{head} highlight {} select {}",
        keep(highlight),
        keep(select)
    )
}

/// The replay's output: for each sequence, its `= ` line and then each step, a state
/// line with the lines of its buttons.
fn sequences(text: &str) -> Vec<Vec<String>> {
    let mut sequences: Vec<Vec<String>> = Vec::new();
    for line in text.lines() {
        if line.starts_with("= ") {
            sequences.push(vec![line.to_owned()]);
        } else if line.starts_with("  ") {
            let step = sequences.last_mut().unwrap().last_mut().unwrap();
            step.push('\n');
            step.push_str(line);
        } else {
            sequences.last_mut().unwrap().push(line.to_owned());
        }
    }
    sequences
}

/// A look of a scene: the scene, its still and the IR buttons shown.
type Look = (SceneId, Option<MediaRef>, Vec<ButtonId>);

/// The look menu `at` of `program` shows.
fn look(program: &CompiledDisc, at: MenuRef) -> Look {
    let menu = program.menu(at).unwrap();
    let buttons = menu.buttons.iter().map(|b| b.source).collect();
    (menu.scene, menu.still, buttons)
}

/// Builds `source` (a path relative to `dir`) for `standard` with `backend` under
/// `limits`, plays it in libdvdnav with `replay` as `ld-vm` plays its program, and
/// returns the highlight information of the menu of each look shown, its unused
/// colours masked.
fn play(
    dir: &Path,
    replay: &Path,
    source: &str,
    standard: VideoStandard,
    (backend, limits): (&str, Limits),
) -> BTreeMap<Look, Vec<String>> {
    let out = format!("out-{standard}-{backend}");
    let built = run(Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(["--source", source, "build", "--standard"])
        .arg(standard.name())
        .args(["--backend", backend, "--out", &out]));
    let stdout = String::from_utf8(built.stdout).unwrap();
    let iso = dir.join(stdout.lines().next().unwrap());
    let manifest = dir
        .join(&out)
        .join(format!("linking-disc-{standard}.manifest.json"));
    let manifest: Value = serde_json::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();

    let (program, inks, codes) = program(dir, standard, &limits);
    assert_eq!(
        manifest["stages"][2]["output_sha256"],
        Digest::of_bytes(program.to_json().as_bytes()).to_string(),
        "{standard} {backend}: the build compiles the program the test plays"
    );

    // From every state, every key; and the steps `ld-vm` takes along each sequence.
    let vm = Vm::new(&program);
    let states = states(&vm, &codes);
    assert!(states.len() > 1, "{standard}: the disc goes somewhere");
    let mut script = String::new();
    let mut steps = Vec::new();
    for (_, keys) in &states {
        for key in Key::ALL {
            let mut sequence = keys.clone();
            sequence.push(key);
            let names: Vec<&str> = sequence.iter().map(|k| k.name()).collect();
            script.push_str(&names.join(" "));
            script.push('\n');
            let mut state = vm.start().unwrap();
            let mut lines = vec![(format!("= {}", names.join(" ")), state.menu)];
            lines.push((expected(&program, "start", state), state.menu));
            for key in sequence {
                state = vm.press(state, key).unwrap();
                lines.push((expected(&program, key.name(), state), state.menu));
            }
            steps.push(lines);
        }
    }
    let script_path = dir.join(format!("{standard}-{backend}.keys"));
    fs::write(&script_path, script).unwrap();

    let output = dir.join(format!("{standard}-{backend}.played"));
    let ran = Command::new(replay)
        .arg(&iso)
        .arg(&script_path)
        .arg(&output)
        .output()
        .unwrap();
    let text = fs::read_to_string(&output).unwrap_or_default();
    assert!(
        ran.status.success(),
        "{standard} {backend}: the replay failed: {}",
        text.lines().last().unwrap_or_default()
    );
    let messages = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        !messages.contains("CHECK_VALUE"),
        "{standard} {backend}: libdvdread complains:\n{messages}"
    );

    let played = sequences(&text);
    assert_eq!(played.len(), steps.len(), "{standard} {backend}");
    let mut looks: BTreeMap<Look, Vec<String>> = BTreeMap::new();
    for (got, want) in played.iter().zip(&steps) {
        let sequence = &want[0].0;
        assert_eq!(got.len(), want.len(), "{standard} {backend}: {sequence}");
        assert_eq!(&got[0], sequence, "{standard} {backend}");
        for (g, (w, menu)) in got.iter().zip(want).skip(1) {
            // The colours follow the neighbours on each button's line.
            let without_colours: Vec<&str> = g
                .lines()
                .map(|l| l.split(" highlight ").next().unwrap())
                .collect();
            assert_eq!(
                without_colours.join("\n"),
                *w,
                "{standard} {backend}: {sequence}"
            );
            let buttons: Vec<String> = g.lines().skip(1).map(|l| mask(l, inks[menu])).collect();
            let look = look(&program, *menu);
            let scene = look.0;
            let seen = looks.entry(look).or_insert_with(|| buttons.clone());
            assert_eq!(
                *seen, buttons,
                "{standard} {backend}: a look of {scene} changes its highlights"
            );
        }
    }
    looks
}

/// Builds `source` (a path relative to `dir`) with both backends in both standards and
/// checks that both play as `ld-vm` does, with the same highlights.
fn both_backends_play_alike(dir: &Path, source: &str) {
    let replay = compile_replay(dir);
    for standard in VideoStandard::ALL {
        let [native, dvdauthor] = BACKENDS.map(|b| play(dir, &replay, source, standard, b));
        assert_eq!(
            native.keys().collect::<Vec<_>>(),
            dvdauthor.keys().collect::<Vec<_>>(),
            "{standard}: the same looks are shown"
        );
        for (look, buttons) in &native {
            assert_eq!(
                buttons, &dvdauthor[look],
                "{standard}: the highlights of {} as {look:?}",
                look.0
            );
        }
    }
}

#[test]
fn both_backends_play_the_synthetic_disc_as_ld_vm_does() {
    if !tools_installed() {
        return;
    }
    let scratch = ScratchDir::new("linking-disc-parity");
    fs::write(
        scratch.path().join("synthetic.iso"),
        ld_testkit::game::game_iso(),
    )
    .unwrap();
    both_backends_play_alike(scratch.path(), "synthetic.iso");
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn both_backends_play_myst_island_as_ld_vm_does() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../source/Myst Masterpiece Edition.iso");
    if !source.is_file() {
        eprintln!("skipped: no {}", source.display());
        return;
    }
    if !tools_installed() {
        return;
    }
    let scratch = ScratchDir::new("linking-disc-parity-myst");
    both_backends_play_alike(scratch.path(), source.to_str().unwrap());
}
