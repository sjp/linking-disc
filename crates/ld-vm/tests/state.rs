//! The synthetic disc with state, compiled and played by `ld-vm`: every state the
//! machine reaches shows what the IR's own semantics say, the checks pass apart from
//! the menus the compiler makes for states no play gives, and a scripted key sequence
//! reaches the dial room, which only the lever opens.

use std::collections::{BTreeSet, VecDeque};

use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, allocate, compile};
use ld_ir::{ButtonId, Disc, Life, SceneId, VideoStandard};
use ld_testkit::state::{LEVER, Model, stateful_disc, still};
use ld_vm::{Finding, FindingKind, Key, Options, State, Vm, check};

fn program(disc: &Disc, limits: &Limits) -> CompiledDisc {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The limits the program is compiled under: both backends', and program chains so
/// small that every list of commands is split over several.
fn all_limits() -> Vec<Limits> {
    let mut all = vec![Limits::NATIVE, Limits::DVDAUTHOR];
    for commands_per_pgc in [3, 4, 6] {
        all.push(Limits {
            commands_per_pgc,
            ..Limits::NATIVE
        });
    }
    all
}

/// Checks that `state` shows what `model` says, with the registers holding the
/// variables' values (each local one only in its own scenes).
fn shows(disc: &Disc, program: &CompiledDisc, limits: &Limits, state: &State, model: &Model) {
    let menu = program.menu(state.menu).unwrap();
    assert_eq!(menu.scene, model.scene, "{model:?}");
    assert_eq!(menu.still, Some(model.still(disc)), "{model:?}");
    let shown: Vec<ButtonId> = model.buttons(disc).iter().map(|b| b.id).collect();
    let buttons: Vec<ButtonId> = menu.buttons.iter().map(|b| b.source).collect();
    assert_eq!(buttons, shown, "{model:?}");
    let a = allocate(disc, limits).unwrap();
    for v in &disc.variables {
        if let Life::Local(list) = &v.life
            && !list.contains(&model.scene)
        {
            continue;
        }
        assert_eq!(
            a.fields[&v.id].value(&state.registers.gprms),
            model.value(v.id),
            "{} in {model:?}",
            v.id
        );
    }
}

#[test]
fn every_state_the_machine_reaches_plays_as_the_ir_says() {
    let disc = stateful_disc();
    let mut counts = Vec::new();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let vm = Vm::new(&program);
        let start = vm.start().unwrap();
        let model = Model::start(&disc);
        shows(&disc, &program, &limits, &start, &model);
        let mut seen = BTreeSet::from([model.clone()]);
        let mut queue = VecDeque::from([(start, model)]);
        while let Some((state, model)) = queue.pop_front() {
            let menu = program.menu(state.menu).unwrap();
            for b in &menu.buttons {
                let selected = State {
                    button: b.number,
                    ..state
                };
                let next = vm.press(selected, Key::Enter).unwrap();
                let source = model.buttons(&disc);
                let button = source.iter().find(|x| x.id == b.source).unwrap();
                let mut next_model = model.clone();
                next_model.press(&disc, button);
                shows(&disc, &program, &limits, &next, &next_model);
                if seen.insert(next_model.clone()) {
                    queue.push_back((next, next_model));
                }
            }
            // The remote's Title and Menu keys start the entry scene over.
            for key in [Key::Title, Key::Menu] {
                let next = vm.press(state, key).unwrap();
                let mut next_model = model.clone();
                let here = next_model.scene;
                next_model.enter(&disc, disc.entry, Some(here));
                shows(&disc, &program, &limits, &next, &next_model);
                if seen.insert(next_model.clone()) {
                    queue.push_back((next, next_model));
                }
            }
        }
        counts.push(seen.len());
    }
    assert!(counts[0] > 50, "{counts:?}");
    assert!(counts.iter().all(|&n| n == counts[0]), "{counts:?}");
}

#[test]
fn the_checks_pass_but_for_menus_no_play_uses() {
    let disc = stateful_disc();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let report = check(&program, &Options::default());
        // The dial at 5 with the room's button 2 shows only with the lever down,
        // which the door to the room needs up. (With small program chains, the
        // chains of that look's buttons, and of tests that never pass, are unused
        // too.)
        let unused: Vec<_> = report
            .findings
            .iter()
            .map(|f| match *f {
                Finding::UnusedMenu { menu, .. } => menu,
                _ => panic!("{f}"),
            })
            .collect();
        let looks: Vec<_> = unused
            .iter()
            .map(|&at| program.menu(at).unwrap())
            .filter(|m| m.still.is_some())
            .collect();
        assert_eq!(looks.len(), 1, "{:?}", report.findings);
        assert_eq!(looks[0].scene, SceneId(20));
        assert_eq!(looks[0].still, Some(still(21)));
        assert_eq!(looks[0].buttons.len(), 3);
        if limits.commands_per_pgc >= 128 {
            assert_eq!(unused.len(), 1);
        }

        let options = Options {
            allow: [FindingKind::UnusedMenu].into(),
            ..Options::default()
        };
        let report = check(&program, &options);
        assert!(report.passed());
        // Every look but that one has a path, which names it.
        let looks = program.menus().filter(|(_, m)| m.still.is_some()).count();
        assert_eq!(report.paths.len(), looks - 1);
        assert!(report.paths.iter().all(|p| p.look.is_some()));
        assert!(report.paths.iter().all(|p| p.gprms.is_some()));
        let text = report.paths_text();
        assert!(
            text.starts_with(
                "titleset 1 menu 1 (scene 10, still 0a0a0a0a0a0a, buttons 0 2): (first play)\n"
            ),
            "{text}"
        );
    }
}

#[test]
fn a_scripted_flip_of_the_lever_opens_the_dial_room() {
    let disc = stateful_disc();
    let program = program(&disc, &Limits::NATIVE);
    let vm = Vm::new(&program);
    let scene = |state: &State| program.menu(state.menu).unwrap().scene;

    // Before the flip, the hall shows no door; the dial room is only reachable after.
    let trace = vm
        .run("# the lever\nLeft Enter\n# the door\nEnter\n")
        .unwrap();
    let scenes: Vec<SceneId> = trace.steps.iter().map(|s| s.scene).collect();
    assert_eq!(
        scenes,
        [SceneId(10), SceneId(10), SceneId(10), SceneId(20)],
        "{}",
        trace.to_text()
    );
    let hall = program.menu(trace.steps[0].state.menu).unwrap();
    assert_eq!(hall.still, Some(still(10)));
    assert!(hall.buttons.iter().all(|b| b.source != ButtonId(1)));
    let flipped = program.menu(trace.steps[2].state.menu).unwrap();
    assert_eq!(flipped.still, Some(still(11)));
    let a = allocate(&disc, &Limits::NATIVE).unwrap();
    assert_eq!(
        a.fields[&LEVER].value(&trace.steps[2].state.registers.gprms),
        1
    );

    // No sequence of keys that leaves the lever alone reaches the dial room: explore
    // without ever pressing Enter on it.
    let lever = |state: &State| {
        let menu = program.menu(state.menu).unwrap();
        scene(state) == SceneId(10) && menu.button(state.button).unwrap().source == ButtonId(0)
    };
    let start = vm.start().unwrap();
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        assert_ne!(scene(&state), SceneId(20));
        for key in Key::ALL {
            if key == Key::Enter && lever(&state) {
                continue;
            }
            let next = vm.press(state, key).unwrap();
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    assert!(seen.iter().any(|s| scene(s) == SceneId(30)));
}
