//! The two authoring backends play a disc alike, as `ld-vm` plays its program.
//!
//! The disc is built for each standard natively and with dvdauthor, each under its own
//! limits, both with stills only (`--stills-only`): dvdauthor authors no clips. For each build, `ld-vm` explores the compiled program from first play; then,
//! from every state it reaches (a menu, its selected button and the registers), every
//! key of the
//! remote is pressed on the disc image in libdvdnav, through a small C program
//! (`tests/dvdnav/replay.c`) that replays the key sequences from first play. At every
//! step the image must show the menu and button `ld-vm` shows, and the NAV pack's
//! highlight information must give the program's buttons their rectangles and
//! neighbours. libdvdread must not complain of anything in either image.
//!
//! Between the backends, each look of each scene (its still and the buttons shown, one
//! menu each) must show the same: the same highlight information, and the same
//! subpicture, colours included, resolved through each program chain's palette (the
//! backends order the palette differently). spumux numbers the pixel indices of an
//! overlay in its own way (not always as the overlay's pictures do), so each image's
//! subpicture is read from its menu VOB and its indices are relabelled in the order
//! they first appear; the bitmaps of labels must be the same, and each label must have
//! the same colours. Only the pixels spumux keeps are compared: it clears the last
//! column and line of every button, which the native muxer keeps (`docs/authoring.md`,
//! the native subpicture encoder). An index no kept pixel has never shows, and its
//! colours are left out.
//!
//! A look in motion shows no still: its cell plays again and again. The replay takes a
//! cell played again with no other program chain in between as the menu shown, and ends
//! its line with `looping`. A second test builds the synthetic disc natively with its
//! clips, in PAL, and replays the check's path to each menu and then every key: the
//! replay plays on through chains and cues, so each step is checked against the state
//! `ld-vm` reaches once it has waited through them, marked `looping` where waiting comes
//! back to the same menu.
//!
//! The synthetic disc is checked by default. The real game needs the real source disc
//! in `source/`, so its tests are ignored by default; run them with
//! `cargo test -p linking-disc --release --test parity -- --ignored`. Two build the
//! whole game, one in each standard, taking turns ([`WHOLE_GAME`]); the other one age
//! alone, Channelwood ([`CUT`]), in both standards, a quicker check. Their states are
//! far too many to visit each, so they play the check's path to each menu (the shortest
//! key sequence, as in `….paths.txt`) and then every key from where each path leads.
//! The replay's output is read a sequence at a time, as the whole game's takes
//! gigabytes.
//!
//! The builds need the pinned external tools, and the replay a C compiler, `pkg-config`
//! and libdvdnav's development files; the tests are skipped, with a message, where one
//! is missing.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, PoisonError};

use ld_cache::Digest;
use ld_cache::fs::sorted_dir_entries;
use ld_cache::tools::find_in_path;
use ld_compile::enter_code::DELETE;
use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, MenuRef};
use ld_dvd::ifo;
use ld_ir::{ButtonId, MediaRef, SceneId, VideoStandard};
use ld_media::{DecodedSpu, decode_spu};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game, lower_stack_with_state, start_card};
use ld_testkit::ScratchDir;
use ld_vm::{FindingKind, Key, MenuPath, Options, State, Vm, checkpoint_codes, compile_pruned};
use serde_json::Value;

/// The ages `build` builds the game from, in its order.
const AGES: [&str; 6] = ["myst", "stone", "mechan", "selen", "channel", "dunny"];

/// The age of the real game one of its tests builds alone (`build --stack`), in both
/// standards: Channelwood, 911 menus in 11 titlesets under dvdauthor's limits, none of
/// its scenes more than 33. It is a quicker check than the whole game.
const CUT: &str = "channel";

/// What the test plays: from first play, each sequence of keys and then every key.
#[derive(Clone, Copy)]
enum Explore {
    /// The sequence to every state `ld-vm` reaches ([`states`]).
    EveryState,
    /// The check's path to each menu it reaches.
    CheckPaths,
}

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

/// What [`program`] gives: the program, the checkpoints' codes and the check's paths.
type Program = (CompiledDisc, Vec<Vec<u8>>, Vec<MenuPath>);

/// The program `build` compiled in the work cache under `dir` for `standard` under
/// `limits`, of the age `alone` or of the whole game, with its clips or with stills
/// only, and what goes with it.
fn program(
    dir: &Path,
    standard: VideoStandard,
    limits: &Limits,
    alone: Option<&str>,
    clips: bool,
) -> Program {
    // The ages as `build` lowers them: the one asked for, or each whose archive was
    // extracted, with cards.
    let files = sorted_dir_entries(&dir.join("work/extract"))
        .unwrap()
        .iter()
        .map(|e| e.path().join("files"))
        .find(|p| p.join("myst.dat").is_file())
        .expect("the build extracted myst.dat");
    let mut archives = Vec::new();
    let mut stacks = Vec::new();
    for name in alone.map_or(AGES.to_vec(), |name| vec![name]) {
        let path = files.join(format!("{name}.dat"));
        if alone.is_none() && !path.is_file() {
            continue;
        }
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(name, &mut archive).unwrap();
        if alone.is_some() || !stack.cards.is_empty() {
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
    let lowered = match alone {
        Some(_) => {
            lower_stack_with_state(ages[0].stack, ages[0].graph, ages[0].archive)
                .unwrap()
                .disc
        }
        None => lower_game(&mut ages).unwrap().disc,
    };
    let game = if clips {
        lowered
    } else {
        lowered.without_clips()
    };
    let options = Options {
        allow: [FindingKind::StateBound].into(),
        ..Options::default()
    };
    let pruned = compile_pruned(
        &game,
        &AdjacencyOverrides::default(),
        standard,
        limits,
        &options,
    )
    .unwrap();
    let codes = checkpoint_codes(&pruned.disc);
    (pruned.program, codes, pruned.report.paths)
}

/// The subpicture unit of each menu of the `VIDEO_TS` in `video_ts`, read from the
/// menu's cell in its titleset's menu VOB: the payloads of private stream 1's
/// sub-stream `0x20` in order. Menu `m` of a titleset is its menu chain `m` with
/// both backends.
fn subpictures(video_ts: &Path) -> BTreeMap<MenuRef, DecodedSpu> {
    let read = |name: &str| fs::read(video_ts.join(name)).unwrap();
    let vmg = read("VIDEO_TS.IFO");
    let mut titlesets = Vec::new();
    while video_ts
        .join(format!("VTS_{:02}_0.IFO", titlesets.len() + 1))
        .is_file()
    {
        titlesets.push(read(&format!("VTS_{:02}_0.IFO", titlesets.len() + 1)));
    }
    let layout = ifo::read(&vmg, &titlesets).unwrap();
    let mut units = BTreeMap::new();
    for (t, titleset) in (1..).zip(&layout.titlesets) {
        let vob = read(&format!("VTS_{t:02}_0.VOB"));
        for (m, pgc) in (1..).zip(&titleset.menus.pgcs) {
            let Some(cell) = pgc.cells.first() else {
                continue;
            };
            let sectors = (cell.first_sector as usize)..=(cell.last_sector as usize);
            let mut unit = Vec::new();
            for sector in vob[sectors.start() * 2048..(sectors.end() + 1) * 2048].chunks(2048) {
                assert_eq!(sector[..4], [0, 0, 1, 0xba], "a pack");
                let mut at = 14 + usize::from(sector[13] & 7);
                while at + 6 <= sector.len() && sector[at..at + 3] == [0, 0, 1] {
                    let id = sector[at + 3];
                    let length = usize::from(u16::from_be_bytes([sector[at + 4], sector[at + 5]]));
                    let packet = &sector[at + 6..at + 6 + length];
                    if id == 0xbd {
                        let payload = &packet[3 + usize::from(packet[2])..];
                        if payload[0] == 0x20 {
                            unit.extend_from_slice(&payload[1..]);
                        }
                    }
                    at += 6 + length;
                }
            }
            if unit.len() >= 2 {
                unit.truncate(usize::from(u16::from_be_bytes([unit[0], unit[1]])));
                let at = MenuRef {
                    titleset: t,
                    menu: m,
                };
                units.insert(at, decode_spu(&unit).unwrap());
            }
        }
    }
    units
}

/// A menu's subpicture as it shows: the backend's index of each label, labels counted
/// in the order the indices first appear over the pixels spumux keeps (inside some
/// button's rectangle less its last column and line), and the digest of the bitmap of
/// labels over those pixels.
fn labels(program: &CompiledDisc, at: MenuRef, spu: Option<&DecodedSpu>) -> (Vec<u8>, Digest) {
    let menu = program.menu(at).unwrap();
    let frame = program.standard.frame_size();
    let (width, height) = (frame.width as usize, frame.height as usize);
    let mut kept = vec![false; width * height];
    for b in &menu.buttons {
        let r = b.rect;
        for y in r.top..r.bottom - 1 {
            for x in r.left..r.right - 1 {
                kept[y as usize * width + x as usize] = true;
            }
        }
    }
    let index = |x: usize, y: usize| -> u8 {
        let Some(spu) = spu else { return 0 };
        let a = spu.area;
        let (left, top) = (a.left as usize, a.top as usize);
        let inside = (left..a.right as usize).contains(&x) && (top..a.bottom as usize).contains(&y);
        if inside {
            spu.pixels[(y - top) * a.width() as usize + x - left]
        } else {
            0
        }
    };
    let mut order = Vec::new();
    let mut bitmap = Vec::new();
    for y in 0..height {
        for x in 0..width {
            if kept[y * width + x] {
                let i = index(x, y);
                let label = order.iter().position(|&o| o == i).unwrap_or_else(|| {
                    order.push(i);
                    order.len() - 1
                });
                bitmap.push(u8::try_from(label).unwrap());
            }
        }
    }
    (order, Digest::of_bytes(&bitmap))
}

/// Every state `ld-vm` reaches from first play, with the shortest key sequence to it,
/// breadth first with the keys in [`Key::REMOTE`] order; on the keypads, the symbols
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
        for key in Key::REMOTE {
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
/// play), its movie `looping` or not: the state line, then the lines of the buttons up
/// to their colours.
fn expected(program: &CompiledDisc, key: &str, state: State, looping: bool) -> String {
    let menu = program.menu(state.menu).unwrap();
    let mut buttons: Vec<_> = menu.buttons.iter().collect();
    buttons.sort_by_key(|b| b.number);
    let mut lines = vec![format!(
        "{key}: titleset {} menu {} button {} of {}{}",
        state.menu.titleset,
        state.menu.menu,
        state.button,
        buttons.len(),
        if looping { " looping" } else { "" }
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

/// A button line of the replay with the colours of each state given for the labels of
/// [`labels`], in label order: the colours of the index `order` gives each. The replay
/// gives the four colours of each state from pixel index 3 down to 0.
fn relabel(line: &str, order: &[u8]) -> String {
    let (head, colours) = line.split_once(" highlight ").unwrap();
    let (highlight, select) = colours.split_once(" select ").unwrap();
    let keep = |states: &str| -> String {
        let by_index: Vec<&str> = states.split(' ').rev().collect();
        let kept: Vec<&str> = order.iter().map(|&i| by_index[usize::from(i)]).collect();
        kept.join(" ")
    };
    format!(
        "{head} highlight {} select {}",
        keep(highlight),
        keep(select)
    )
}

/// The replay's output, read sequence by sequence: for each, its `= ` line and then
/// each step, a state line with the lines of its buttons. The output of a whole game
/// is far larger than the memory the test should take, so it is never read whole.
struct Sequences<R> {
    lines: std::io::Lines<R>,
    next: Option<String>,
}

impl<R: BufRead> Sequences<R> {
    fn new(reader: R) -> Self {
        let mut lines = reader.lines();
        let next = lines.next().map(Result::unwrap);
        Sequences { lines, next }
    }
}

impl<R: BufRead> Iterator for Sequences<R> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        let first = self.next.take()?;
        assert!(first.starts_with("= "), "a sequence starts with its keys");
        let mut sequence = vec![first];
        for line in self.lines.by_ref() {
            let line = line.unwrap();
            if line.starts_with("= ") {
                self.next = Some(line);
                break;
            } else if line.starts_with("  ") {
                let step = sequence.last_mut().unwrap();
                step.push('\n');
                step.push_str(&line);
            } else {
                sequence.push(line);
            }
        }
        Some(sequence)
    }
}

/// A look of a scene: the scene, its still and the IR buttons shown.
type Look = (SceneId, Option<MediaRef>, Vec<ButtonId>);

/// The look menu `at` of `program` shows.
fn look(program: &CompiledDisc, at: MenuRef) -> Look {
    let menu = program.menu(at).unwrap();
    let buttons = menu.buttons.iter().map(|b| b.source).collect();
    (menu.scene, menu.still, buttons)
}

/// The last line of the file at `path`, or nothing if it cannot be read.
fn last_line(path: &Path) -> String {
    let Ok(file) = File::open(path) else {
        return String::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .last()
        .unwrap_or_default()
}

/// Builds `source` (a path relative to `dir`), or its age `alone`, for `standard` with
/// `backend` under `limits`, plays it in libdvdnav with `replay` as `ld-vm` plays its
/// program, as `explore` says, and returns the highlight information of the menu of
/// each look shown, with its subpicture's bitmap, as [`labels`] gives them.
fn play(
    dir: &Path,
    replay: &Path,
    (source, alone, explore): (&str, Option<&str>, Explore),
    standard: VideoStandard,
    (backend, limits): (&str, Limits),
) -> BTreeMap<Look, Vec<String>> {
    let out = format!("out-{standard}-{backend}");
    let mut build = Command::new(env!("CARGO_BIN_EXE_linking-disc"));
    build
        .current_dir(dir)
        .args(["--source", source, "build", "--standard"])
        .arg(standard.name())
        .args(["--backend", backend, "--out", &out, "--stills-only"]);
    if let Some(name) = alone {
        build.args(["--stack", name]);
    }
    let built = run(&mut build);
    let stdout = String::from_utf8(built.stdout).unwrap();
    let iso = dir.join(stdout.lines().next().unwrap());
    let manifest = stdout.lines().nth(1).unwrap();
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join(manifest)).unwrap()).unwrap();

    let (program, codes, paths) = program(dir, standard, &limits, alone, false);
    // The subpictures of the menus, from the authoring stage's entry in the work cache.
    let stage = manifest["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| ["author", "dvdauthor"].contains(&s["stage"].as_str().unwrap()))
        .unwrap();
    let video_ts = dir
        .join("work")
        .join(stage["stage"].as_str().unwrap())
        .join(stage["cache_key"].as_str().unwrap())
        .join("files/VIDEO_TS");
    let units = subpictures(&video_ts);
    for (at, menu) in program.menus() {
        assert!(
            menu.buttons.is_empty() || units.contains_key(&at),
            "{standard} {backend}: menu {at} has a subpicture"
        );
    }
    let shown: BTreeMap<MenuRef, (Vec<u8>, Digest)> = program
        .menus()
        .map(|(at, _)| (at, labels(&program, at, units.get(&at))))
        .collect();
    assert_eq!(
        manifest["stages"][2]["output_sha256"],
        Digest::of_bytes(program.to_json().as_bytes()).to_string(),
        "{standard} {backend}: the build compiles the program the test plays"
    );

    // From the end of each walk, every key.
    let vm = Vm::new(&program);
    let walks: Vec<Vec<Key>> = match explore {
        Explore::EveryState => states(&vm, &codes).into_iter().map(|(_, k)| k).collect(),
        Explore::CheckPaths => paths.into_iter().map(|p| p.keys).collect(),
    };
    assert!(walks.len() > 1, "{standard}: the disc goes somewhere");
    let sequences: Vec<(&[Key], Key)> = walks
        .iter()
        .flat_map(|keys| Key::REMOTE.map(|key| (keys.as_slice(), key)))
        .collect();
    let names = |(keys, key): (&[Key], Key)| -> String {
        let names: Vec<&str> = keys.iter().chain([&key]).map(|k| k.name()).collect();
        names.join(" ")
    };
    let mut script = String::new();
    for &sequence in &sequences {
        script.push_str(&names(sequence));
        script.push('\n');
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
    assert!(
        ran.status.success(),
        "{standard} {backend}: the replay failed: {}",
        last_line(&output)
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

    // Each sequence as played, against the steps `ld-vm` takes along it.
    let mut played = Sequences::new(BufReader::new(File::open(&output).unwrap()));
    let mut looks: BTreeMap<Look, Vec<String>> = BTreeMap::new();
    for &(keys, key) in &sequences {
        let sequence = format!("= {}", names((keys, key)));
        let got = played
            .next()
            .unwrap_or_else(|| panic!("{standard} {backend}: {sequence} was not played"));
        let mut state = vm.start().unwrap();
        let mut want = vec![(expected(&program, "start", state, false), state.menu)];
        for &k in keys.iter().chain([&key]) {
            state = vm.press(state, k).unwrap();
            want.push((expected(&program, k.name(), state, false), state.menu));
        }
        assert_eq!(
            got.len(),
            want.len() + 1,
            "{standard} {backend}: {sequence}"
        );
        assert_eq!(got[0], sequence, "{standard} {backend}");
        for (g, (w, menu)) in got.iter().skip(1).zip(&want) {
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
            let (order, bitmap) = &shown[menu];
            let mut buttons = vec![format!("subpicture {bitmap}")];
            buttons.extend(g.lines().skip(1).map(|l| relabel(l, order)));
            let look = look(&program, *menu);
            let scene = look.0;
            let seen = looks.entry(look).or_insert_with(|| buttons.clone());
            assert_eq!(
                *seen, buttons,
                "{standard} {backend}: a look of {scene} changes its highlights"
            );
        }
    }
    assert!(
        played.next().is_none(),
        "{standard} {backend}: more sequences played than asked"
    );
    // The output of a whole game takes gigabytes.
    fs::remove_file(&output).unwrap();
    eprintln!(
        "{standard} {backend}: {} sequences played, {} looks of {} menus shown",
        sequences.len(),
        looks.len(),
        program.menus().count()
    );
    looks
}

/// Builds `source` (a path relative to `dir`), or its age `alone`, with both backends
/// in each of `standards` and checks that both play as `ld-vm` does, as `explore` says,
/// with the same highlights.
fn both_backends_play_alike(
    dir: &Path,
    disc: (&str, Option<&str>, Explore),
    standards: &[VideoStandard],
) {
    let replay = compile_replay(dir);
    for &standard in standards {
        let [native, dvdauthor] = BACKENDS.map(|b| play(dir, &replay, disc, standard, b));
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
    both_backends_play_alike(
        scratch.path(),
        ("synthetic.iso", None, Explore::EveryState),
        &VideoStandard::ALL,
    );
}

/// What the replay shows once `state` is reached, and whether its movie loops: the
/// replay plays on after a key until a still or a loop, so it passes a chain of clips
/// and a cue (a menu whose clips end in another), where `ld-vm` waits for a key.
fn settled(vm: &Vm<'_>, mut state: State) -> (State, bool) {
    for _ in 0..1000 {
        if vm.disc().menu(state.menu).unwrap().clips.is_empty() {
            return (state, false);
        }
        let next = vm.press(state, Key::Wait).unwrap();
        if next.menu == state.menu {
            return (state, true);
        }
        state = next;
    }
    panic!("the clips from {} never end on a menu", state.menu);
}

#[test]
fn the_replay_plays_the_synthetic_disc_with_its_movies_as_ld_vm_does() {
    if !tools_installed() {
        return;
    }
    let scratch = ScratchDir::new("linking-disc-parity-movies");
    let dir = scratch.path();
    fs::write(dir.join("synthetic.iso"), ld_testkit::game::game_iso()).unwrap();
    let built = run(Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(["--source", "synthetic.iso", "build", "--standard", "pal"])
        .args(["--out", "out"]));
    let stdout = String::from_utf8(built.stdout).unwrap();
    let iso = dir.join(stdout.lines().next().unwrap());
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(dir.join(stdout.lines().nth(1).unwrap())).unwrap(),
    )
    .unwrap();
    let (program, _, paths) = program(dir, VideoStandard::Pal, &Limits::NATIVE, None, true);
    assert_eq!(
        manifest["stages"][2]["output_sha256"],
        Digest::of_bytes(program.to_json().as_bytes()).to_string(),
        "the build compiles the program the test plays"
    );

    // The check's path to each menu, then every key. The replay waits by itself.
    let sequences: Vec<Vec<Key>> = paths
        .iter()
        .flat_map(|p| {
            Key::REMOTE.map(|key| {
                let mut keys: Vec<Key> =
                    p.keys.iter().copied().filter(|&k| k != Key::Wait).collect();
                keys.push(key);
                keys
            })
        })
        .collect();
    let names = |keys: &[Key]| -> String {
        let names: Vec<&str> = keys.iter().map(|k| k.name()).collect();
        names.join(" ")
    };
    let script: String = sequences.iter().map(|s| names(s) + "\n").collect();
    let script_path = dir.join("movies.keys");
    fs::write(&script_path, script).unwrap();
    let output = dir.join("movies.played");
    let replay = compile_replay(dir);
    let ran = Command::new(replay)
        .arg(&iso)
        .arg(&script_path)
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "the replay failed: {}",
        last_line(&output)
    );

    let vm = Vm::new(&program);
    let mut played = Sequences::new(BufReader::new(File::open(&output).unwrap()));
    let mut loops = BTreeSet::new();
    for keys in &sequences {
        let sequence = format!("= {}", names(keys));
        let got = played
            .next()
            .unwrap_or_else(|| panic!("{sequence} was not played"));
        let (mut state, looping) = settled(&vm, vm.start().unwrap());
        let mut want = vec![expected(&program, "start", state, looping)];
        for &key in keys {
            let looping;
            (state, looping) = settled(&vm, vm.press(state, key).unwrap());
            if looping {
                loops.insert(state.menu);
            }
            want.push(expected(&program, key.name(), state, looping));
        }
        let got: Vec<String> = got
            .iter()
            .map(|g| {
                let lines: Vec<&str> = g
                    .lines()
                    .map(|l| l.split(" highlight ").next().unwrap())
                    .collect();
                lines.join("\n")
            })
            .collect();
        assert_eq!(got[0], sequence);
        assert_eq!(got[1..], want, "{sequence}");
    }
    assert!(played.next().is_none(), "more sequences played than asked");
    assert!(!loops.is_empty(), "the disc has a menu whose movie loops");
}

/// The real source disc, if it is in `source/` and every tool is installed.
fn real_source() -> Option<PathBuf> {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../source/Myst Masterpiece Edition.iso");
    if !source.is_file() {
        eprintln!("skipped: no {}", source.display());
        return None;
    }
    tools_installed().then_some(source)
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn both_backends_play_an_age_of_the_real_game_as_ld_vm_does() {
    let Some(source) = real_source() else {
        return;
    };
    let scratch = ScratchDir::new("linking-disc-parity-myst");
    let source = source.to_str().unwrap();
    both_backends_play_alike(
        scratch.path(),
        (source, Some(CUT), Explore::CheckPaths),
        &VideoStandard::ALL,
    );
}

/// Held while the whole real game is played in one standard: each standard peaks at
/// about 5 GB, so the two take turns rather than run side by side.
static WHOLE_GAME: Mutex<()> = Mutex::new(());

/// Builds the whole real game in `standard` with both backends and checks that both
/// play as `ld-vm` does, along the check's paths.
fn whole_real_game(standard: VideoStandard) {
    let Some(source) = real_source() else {
        return;
    };
    let _turn = WHOLE_GAME.lock().unwrap_or_else(PoisonError::into_inner);
    let scratch = ScratchDir::new(&format!("linking-disc-parity-whole-{standard}"));
    let source = source.to_str().unwrap();
    both_backends_play_alike(
        scratch.path(),
        (source, None, Explore::CheckPaths),
        &[standard],
    );
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn both_backends_play_the_whole_real_game_in_pal_as_ld_vm_does() {
    whole_real_game(VideoStandard::Pal);
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn both_backends_play_the_whole_real_game_in_ntsc_as_ld_vm_does() {
    whole_real_game(VideoStandard::Ntsc);
}
