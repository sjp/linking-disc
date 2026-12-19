//! The synthetic disc with state, compiled and played by `ld-vm`: every state the
//! machine reaches shows what the IR's own semantics say, the title menu's *New game*
//! starts play over, the pause menu's *Resume* goes back to where play was, the checks
//! pass apart from the menus the compiler makes for states no play gives, and a
//! scripted key sequence reaches the dial room, which only the lever opens.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_compile::{
    AdjacencyOverrides, CompileError, CompiledDisc, Limits, MenuRef, ProgramRegister, allocate,
    compile,
};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Condition, Disc, Effect, Life, Scene, SceneId,
    SourceRect, SourceSize, Split, Variable, Variant, VideoStandard,
};
use ld_testkit::state::{DIAL, LEVER, Model, stateful_disc, still};
use ld_vm::{Finding, FindingKind, Key, Options, Registers, State, Vm, check, compile_pruned};

fn program(disc: &Disc, limits: &Limits) -> CompiledDisc {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The limits the program is compiled under: both backends', titlesets so small that
/// the scenes are spread over several, and program chains so small that every list of
/// commands is split over several.
fn all_limits() -> Vec<Limits> {
    let mut all = vec![Limits::NATIVE, Limits::DVDAUTHOR];
    for base in [Limits::NATIVE, Limits::DVDAUTHOR] {
        all.push(Limits {
            menus_per_titleset: 10,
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
    let counts = plays_as_the_ir_says(&stateful_disc(), &all_limits());
    assert!(counts[0] > 50, "{counts:?}");
    assert!(counts.iter().all(|&n| n == counts[0]), "{counts:?}");
}

/// The disc with the hall's other still shown only with the lever up and the dial at
/// 3 or more: a test of two conditions, which goes on to the hall's own still when
/// either fails.
fn two_conditions_disc() -> Disc {
    let mut disc = stateful_disc();
    let hall = disc
        .scenes
        .iter_mut()
        .find(|s| s.id == SceneId(10))
        .unwrap();
    hall.variants[0].when = Condition::And(vec![
        Condition::equals(LEVER, 1),
        Condition::Compare {
            variable: DIAL,
            op: ld_ir::Comparison::Ge,
            value: 3,
        },
    ]);
    disc
}

#[test]
fn a_test_of_two_conditions_plays_as_the_ir_says_in_chains_of_every_length() {
    let counts = plays_as_the_ir_says(&two_conditions_disc(), &all_limits());
    assert!(counts.iter().all(|&n| n == counts[0]), "{counts:?}");
}

/// The disc with its dial room split, unseen, into two copies by the dial: 0 to 2 and
/// 3 to 5. The room's `on_enter` step moves onto the ways in, and the button that turns
/// the dial back by two goes to the other copy when it crosses.
fn split_disc() -> Disc {
    let mut disc = stateful_disc();
    disc.sort_by_id();
    disc.split_scene(&Split {
        scene: SceneId(20),
        variable: DIAL,
        starts: vec![3],
        copies: vec![SceneId(21)],
    })
    .unwrap();
    disc
}

#[test]
fn a_scene_split_into_copies_plays_as_the_ir_says_and_as_before() {
    // The hall's choice of the way in tests the lever and the dial together, which
    // program chains of a few commands split.
    let limits = all_limits();
    let whole = plays_as_the_ir_says(&stateful_disc(), &limits);
    let split = plays_as_the_ir_says(&split_disc(), &limits);
    // The same states of the variables are reached, each copy standing for the room
    // with the dial in its range.
    assert_eq!(split, whole);
    // Each copy has menus only for its range's looks: the room's still for the low
    // dial and its two others, which the flags and the high dial show.
    let disc = split_disc();
    let program = program(&disc, &Limits::NATIVE);
    let stills = |scene: u32| -> BTreeSet<ld_ir::MediaRef> {
        program
            .titlesets
            .iter()
            .flat_map(|t| &t.menus)
            .filter(|m| m.scene == SceneId(scene))
            .filter_map(|m| m.still)
            .collect()
    };
    assert_eq!(stills(20), BTreeSet::from([still(20), still(22)]));
    assert_eq!(
        stills(21),
        BTreeSet::from([still(20), still(21), still(22)])
    );
}

/// Plays `disc` compiled under each of `all` from every state the machine reaches,
/// checking that each shows what the IR's semantics say; gives the number of states
/// of the IR reached under each.
fn plays_as_the_ir_says(disc: &Disc, all: &[Limits]) -> Vec<usize> {
    let disc = disc.clone();
    let mut counts = Vec::new();
    for &limits in all {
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
            // The Title key shows the title menu, whose first item, New game, starts
            // play over; the Menu key shows the pause menu, whose first item, Resume,
            // goes back to the scene in the same state.
            for (key, screen) in [
                (Key::Title, SceneId::TITLE_MENU),
                (Key::Menu, SceneId::PAUSE_MENU),
            ] {
                let shown = vm.press(state, key).unwrap();
                let menu = program.menu(shown.menu).unwrap();
                assert_eq!(menu.scene, screen);
                assert_eq!(shown.registers, state.registers, "{key}");
                assert_eq!(shown.button, 1);
                let next = vm.press(shown, Key::Enter).unwrap();
                let next_model = match key {
                    Key::Title => Model::start(&disc),
                    _ => model.clone(),
                };
                shows(&disc, &program, &limits, &next, &next_model);
                if seen.insert(next_model.clone()) {
                    queue.push_back((next, next_model));
                }
            }
        }
        counts.push(seen.len());
    }
    counts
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
        // The scenes' paths name their look; the title and pause menus have one each.
        let (screens, scenes): (Vec<_>, Vec<_>) =
            report.paths.iter().partition(|p| p.scene.is_screen());
        assert!(scenes.iter().all(|p| p.look.is_some()));
        let screens: Vec<SceneId> = screens.iter().map(|p| p.scene).collect();
        assert_eq!(screens, [SceneId::TITLE_MENU, SceneId::PAUSE_MENU]);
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
fn pruning_leaves_out_the_look_no_play_shows() {
    let disc = stateful_disc();
    for limits in all_limits() {
        let full = program(&disc, &limits);
        let pruned = compile_pruned(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Pal,
            &limits,
            &Options::default(),
        )
        .unwrap();
        assert!(pruned.report.passed(), "{:?}", pruned.report.findings);
        assert!(pruned.scenes_pruned.is_empty());
        assert_eq!(pruned.disc, disc);
        let looks = |p: &CompiledDisc| p.menus().filter(|(_, m)| m.still.is_some()).count();
        assert_eq!(looks(&pruned.program), looks(&full) - 1, "{limits:?}");
        assert!(!pruned.program.menus().any(|(_, m)| m.scene == SceneId(20)
            && m.still == Some(still(21))
            && m.buttons.len() == 3));
        assert!(pruned.menus_pruned >= 1);
        assert_eq!(pruned.rounds, 2);
        // The pruned program plays as the IR says from every state play reaches, and
        // its check reaches every menu play shows, the disc's own screens' too.
        let vm = Vm::new(&pruned.program);
        let reported: BTreeSet<MenuRef> = pruned.report.paths.iter().map(|p| p.menu).collect();
        for state in reachable(&vm) {
            let menu = pruned.program.menu(state.menu).unwrap();
            assert!(menu.still.is_some());
            assert!(reported.contains(&state.menu), "{:?}", menu.scene);
        }
    }
}

#[test]
fn a_scene_over_a_titleset_even_pruned_is_an_error_of_the_limits() {
    // Explored under larger titlesets, the program is pruned, and its scene of the most
    // menus still does not fit: the error is the limits'.
    let disc = stateful_disc();
    let full = program(&disc, &Limits::DVDAUTHOR);
    let mut menus: BTreeMap<SceneId, usize> = BTreeMap::new();
    for (_, m) in full.menus() {
        *menus.entry(m.scene).or_default() += 1;
    }
    let most = *menus.values().max().unwrap();
    let compile_under = |menus_per_titleset| {
        compile_pruned(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Pal,
            &Limits {
                menus_per_titleset,
                ..Limits::DVDAUTHOR
            },
            &Options::default(),
        )
    };
    let pruned = compile_under(most).unwrap();
    assert!(pruned.report.passed(), "{:?}", pruned.report.findings);
    assert_eq!(pruned.rounds, 2);
    // Scene 20, pruned, still has more menus than a titleset has room for.
    assert!(matches!(
        compile_under(most - 1),
        Err(CompileError::SceneTooLarge {
            scene: SceneId(20),
            ..
        })
    ));
}

#[test]
fn pruning_stops_at_the_bound_even_when_it_is_allowed() {
    let disc = stateful_disc();
    let limits = Limits::NATIVE;
    let full = program(&disc, &limits);
    let options = Options {
        max_states: 3,
        allow: [FindingKind::StateBound].into(),
        ..Options::default()
    };
    let pruned = compile_pruned(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &limits,
        &options,
    )
    .unwrap();
    assert!(pruned.report.passed(), "{:?}", pruned.report.findings);
    assert_eq!(pruned.rounds, 1);
    assert_eq!(pruned.menus_pruned, 0);
    assert_eq!(pruned.disc, disc);
    assert_eq!(pruned.program.menus().count(), full.menus().count());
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

#[test]
fn menu_then_resume_is_the_identity_on_every_reachable_state() {
    let disc = stateful_disc();
    let scratch = 1 << ProgramRegister::Scratch.gprm();
    // The registers but the scratch register, which nothing keeps from one menu to the
    // next.
    let kept = |r: Registers| {
        let mut gprms = r.gprms;
        gprms[usize::from(ProgramRegister::Scratch.gprm())] = 0;
        (gprms, r.written & !scratch)
    };
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let vm = Vm::new(&program);
        let states = reachable(&vm);
        let mut scenes = 0;
        for &state in &states {
            let menu = program.menu(state.menu).unwrap();
            if menu.scene.is_screen() {
                continue;
            }
            scenes += 1;
            let paused = vm.press(state, Key::Menu).unwrap();
            let pause = program.menu(paused.menu).unwrap();
            assert_eq!(pause.scene, SceneId::PAUSE_MENU);
            let resume = pause.button(paused.button).unwrap();
            assert_eq!(resume.source, ld_compile::remote::RESUME);
            let back = vm.press(paused, Key::Enter).unwrap();
            assert_eq!(back.menu, state.menu, "{limits:?}: {state:?}");
            assert_eq!(back.button, menu.default_button);
            assert_eq!(
                kept(back.registers),
                kept(state.registers),
                "{limits:?}: {state:?}"
            );
            // Twice over is the same.
            let again = vm
                .press(vm.press(back, Key::Menu).unwrap(), Key::Enter)
                .unwrap();
            assert_eq!(again.menu, state.menu);
        }
        assert!(scenes > 50, "{limits:?}: {scenes} states on scenes");
    }
}

#[test]
fn the_dispatcher_spans_titlesets_and_chains() {
    let disc = stateful_disc();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let chains: Vec<MenuRef> = program
            .menus()
            .filter(|(_, m)| m.scene == SceneId::DISPATCHER)
            .map(|(at, _)| at)
            .collect();
        // One dispatcher in each titleset, after its menus, split where the chains are
        // small.
        let titlesets: BTreeSet<u32> = chains.iter().map(|at| at.titleset).collect();
        assert_eq!(titlesets.len(), program.titlesets.len(), "{limits:?}");
        for at in &chains {
            let menus = program.titlesets[at.titleset as usize - 1].menus.len();
            let last = chains
                .iter()
                .filter(|c| c.titleset == at.titleset)
                .map(|c| c.menu)
                .max()
                .unwrap();
            assert_eq!(last as usize, menus, "{limits:?}");
        }
        if limits.menus_per_titleset == 10 {
            assert!(program.titlesets.len() > 1, "{limits:?}");
        }
        let report = check(
            &program,
            &Options {
                allow: [FindingKind::UnusedMenu].into(),
                ..Options::default()
            },
        );
        assert!(report.passed(), "{limits:?}: {:?}", report.findings);
    }
}

/// A ring of `scenes` scenes, each going on to the next and back to the one before,
/// with a lever at the entry that changes the entry's still.
fn ring(scenes: u32) -> Disc {
    let button = |id, left, to: Option<u32>, hint, effects| Button {
        id: ButtonId(id),
        rect: SourceRect {
            left,
            top: 100,
            right: left + 100,
            bottom: 200,
        },
        action: Action {
            effects,
            go_to: to.map(SceneId),
            clips: Vec::new(),
        },
        hint,
        when: None,
    };
    let scenes = (0..scenes)
        .map(|n| {
            let mut buttons = vec![
                button(
                    0,
                    20,
                    Some((n + scenes - 1) % scenes),
                    ButtonHint::Left,
                    vec![],
                ),
                button(1, 420, Some((n + 1) % scenes), ButtonHint::Right, vec![]),
            ];
            let mut variants = Vec::new();
            if n == 0 {
                let toggle = Effect::Toggle { variable: LEVER };
                buttons.push(button(2, 220, None, ButtonHint::Use, vec![toggle]));
                variants.push(Variant {
                    when: Condition::equals(LEVER, 1),
                    still: still(1),
                    motion: None,
                    cue: None,
                    sound: None,
                });
            }
            Scene {
                id: SceneId(n),
                still: still(0),
                variants,
                on_enter: Vec::new(),
                buttons,
                source_size: SourceSize {
                    width: 544,
                    height: 333,
                },
                clips: Vec::new(),
                motion: None,
                cue: None,
                sound: None,
            }
        })
        .collect();
    Disc {
        scenes,
        entry: SceneId(0),
        variables: vec![Variable {
            id: LEVER,
            values: 2,
            initial: 0,
            life: Life::Game,
        }],
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

#[test]
fn menu_then_resume_finds_every_scene_of_a_disc_over_several_titlesets() {
    let disc = ring(300);
    for limits in [
        Limits {
            menus_per_titleset: 64,
            commands_per_pgc: 16,
            ..Limits::NATIVE
        },
        Limits {
            menus_per_titleset: 98,
            ..Limits::DVDAUTHOR
        },
    ] {
        let program = program(&disc, &limits);
        assert!(program.titlesets.len() > 3, "{limits:?}");
        let chains = program
            .menus()
            .filter(|(_, m)| m.scene == SceneId::DISPATCHER)
            .count();
        // With small chains, each titleset's dispatcher takes several.
        if limits.commands_per_pgc == 16 {
            assert!(chains > program.titlesets.len(), "{limits:?}");
        }
        let vm = Vm::new(&program);
        let states = reachable(&vm);
        let mut scenes = BTreeSet::new();
        for &state in &states {
            let menu = program.menu(state.menu).unwrap();
            if menu.scene.is_screen() {
                continue;
            }
            scenes.insert(menu.scene);
            let paused = vm.press(state, Key::Menu).unwrap();
            let back = vm.press(paused, Key::Enter).unwrap();
            assert_eq!(back.menu, state.menu, "{limits:?}: {state:?}");
            assert_eq!(back.registers.gprms, state.registers.gprms);
        }
        assert_eq!(scenes.len(), 300);
        let report = check(&program, &Options::default());
        assert!(report.passed(), "{limits:?}: {:?}", report.findings);
        for (at, n) in program.command_counts(limits.authoring) {
            assert!(n <= limits.commands_per_pgc, "{at}: {n}");
        }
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
