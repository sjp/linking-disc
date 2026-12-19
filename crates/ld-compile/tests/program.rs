//! The menu program of hand-made discs: its exact JSON, the split across titlesets,
//! and an error for each DVD limit it can exceed.

use ld_compile::{
    AdjacencyOverrides, Authoring, Command, CompileError, CompiledDisc, Limits, MenuRef, Pgc,
    compile,
};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, Effect, Life, MediaKind, MediaRef,
    Scene, SceneId, SourceRect, SourceSize, Variable, VariableId, VideoStandard,
};

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
    SourceRect {
        left,
        top,
        right,
        bottom,
    }
}

fn button(id: u32, rect: SourceRect, to: u32, hint: ButtonHint) -> Button {
    Button {
        id: ButtonId(id),
        rect,
        action: Action::go_to(SceneId(to)),
        hint,
        when: None,
    }
}

fn scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        variants: Vec::new(),
        on_enter: Vec::new(),
        id: SceneId(id),
        still: MediaRef {
            hash: ContentHash([id.to_le_bytes()[0]; 32]),
            kind: MediaKind::Still,
        },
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
}

/// Three scenes in a loop: a fork, a corridor and a turn back.
fn three_scenes() -> Disc {
    Disc {
        variables: Vec::new(),
        scenes: vec![
            scene(
                10,
                vec![
                    button(0, rect(0, 0, 100, 333), 30, ButtonHint::Left),
                    button(2, rect(200, 100, 344, 233), 20, ButtonHint::Forward),
                    button(5, rect(444, 0, 544, 333), 20, ButtonHint::Right),
                ],
            ),
            scene(
                20,
                vec![button(1, rect(-10, -10, 600, 400), 30, ButtonHint::Forward)],
            ),
            scene(
                30,
                vec![
                    button(0, rect(0, 0, 272, 333), 10, ButtonHint::Left),
                    button(1, rect(272, 0, 544, 333), 20, ButtonHint::Use),
                ],
            ),
        ],
        entry: SceneId(20),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

/// `count` scenes, each with one button to the next and the last back to the first.
fn ring(count: u32) -> Disc {
    Disc {
        scenes: (1..=count)
            .map(|i| {
                let to = i % count + 1;
                scene(
                    i,
                    vec![button(0, rect(100, 100, 200, 200), to, ButtonHint::Forward)],
                )
            })
            .collect(),
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

fn compile_with(disc: &Disc, limits: &Limits) -> Result<CompiledDisc, CompileError> {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
}

fn small_titlesets(menus_per_titleset: usize) -> Limits {
    Limits {
        menus_per_titleset,
        ..Limits::DVDAUTHOR
    }
}

fn sizes(program: &CompiledDisc) -> Vec<usize> {
    program.titlesets.iter().map(|t| t.menus.len()).collect()
}

#[test]
fn three_scenes_compile_to_the_snapshot() {
    let program = compile_with(&three_scenes(), &small_titlesets(2)).unwrap();
    assert_eq!(
        program.to_json(),
        include_str!("snapshots/three-scenes.json")
    );
}

#[test]
fn every_command_leads_to_the_menu_of_its_target() {
    let disc = three_scenes();
    for limits in [Limits::DVDAUTHOR, small_titlesets(2), small_titlesets(1)] {
        let program = compile_with(&disc, &limits).unwrap();
        let scene_at = |c: Command| {
            let Command::JumpMenu(at) = c else {
                panic!("not a jump");
            };
            program.menu(at).unwrap().scene
        };
        assert_eq!(scene_at(program.first_play[0]), disc.entry);
        assert_eq!(scene_at(program.remote.title.unwrap()), disc.entry);
        assert_eq!(scene_at(program.remote.menu.unwrap()), disc.entry);
        assert_eq!(program.remote.r#return, None);
        assert!(program.gprms_used.is_empty());
        let menus: Vec<_> = program.menus().collect();
        assert_eq!(menus.len(), disc.scenes.len());
        for ((_, menu), scene) in menus.iter().zip(&disc.scenes) {
            assert_eq!(menu.scene, scene.id);
            assert_eq!(menu.still, Some(scene.still));
            for (b, source) in menu.buttons.iter().zip(&scene.buttons) {
                assert_eq!(b.source, source.id);
                assert_eq!(Some(scene_at(b.command)), source.action.target());
            }
        }
    }
}

#[test]
fn rectangles_follow_the_standard() {
    let disc = three_scenes();
    let ntsc = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Ntsc,
        &Limits::DVDAUTHOR,
    )
    .unwrap();
    assert!(ntsc.to_json().contains("\"standard\": \"ntsc\""));
    let corridor = ntsc
        .menus()
        .find(|(_, m)| m.scene == SceneId(20))
        .unwrap()
        .1;
    let r = corridor.buttons[0].rect;
    assert_eq!((r.left, r.top, r.right, r.bottom), (0, 40, 720, 440));
}

#[test]
fn one_titleset_holds_up_to_its_limit() {
    let program = compile_with(&ring(98), &Limits::DVDAUTHOR).unwrap();
    assert_eq!(sizes(&program), [98]);
    let program = compile_with(&ring(99), &Limits::DVDAUTHOR).unwrap();
    assert_eq!(sizes(&program), [50, 49]);
}

#[test]
fn scenes_are_split_evenly_in_id_order() {
    let program = compile_with(&ring(7), &small_titlesets(3)).unwrap();
    assert_eq!(sizes(&program), [3, 2, 2]);
    let places: Vec<_> = program
        .menus()
        .map(|(at, m)| (m.scene.0, at.titleset, at.menu))
        .collect();
    assert_eq!(
        places,
        [
            (1, 1, 1),
            (2, 1, 2),
            (3, 1, 3),
            (4, 2, 1),
            (5, 2, 2),
            (6, 3, 1),
            (7, 3, 2)
        ]
    );
    let last = program
        .menu(MenuRef {
            titleset: 3,
            menu: 2,
        })
        .unwrap();
    assert_eq!(
        last.buttons[0].command,
        Command::JumpMenu(MenuRef {
            titleset: 1,
            menu: 1
        })
    );
    assert!(
        program
            .menu(MenuRef {
                titleset: 3,
                menu: 3
            })
            .is_none()
    );
    assert!(
        program
            .menu(MenuRef {
                titleset: 0,
                menu: 1
            })
            .is_none()
    );
}

/// A scene with `count` buttons in a row, each leading to scene `to`.
fn row(id: u32, count: u32, to: u32) -> Scene {
    scene(
        id,
        (0..count)
            .map(|i| {
                let left = i32::try_from(i * 15).unwrap();
                button(i, rect(left, 100, left + 10, 200), to, ButtonHint::Forward)
            })
            .collect(),
    )
}

#[test]
fn a_menu_holds_36_buttons() {
    let disc = Disc {
        scenes: vec![row(1, 36, 1)],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let program = compile_with(&disc, &Limits::DVDAUTHOR).unwrap();
    assert_eq!(program.titlesets[0].menus[0].buttons.len(), 36);
}

#[test]
fn a_menu_with_37_buttons_is_an_error() {
    let disc = Disc {
        scenes: vec![row(1, 37, 1)],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let err = compile_with(&disc, &Limits::DVDAUTHOR).unwrap_err();
    assert!(matches!(
        err,
        CompileError::TooManyButtons {
            scene: SceneId(1),
            buttons: 37,
            max: 36
        }
    ));
    assert_eq!(
        err.to_string(),
        "scene 1 shows 37 buttons in one look; a menu can have at most 36"
    );
}

#[test]
fn buttons_that_overfill_a_menu_move_to_chains_of_their_own() {
    // Each button toggles two variables and jumps to another titleset: three
    // instructions, which dvdauthor runs from the menu's pre commands under a test of
    // its own, so 36 of them would need 182 commands. Buttons move their commands into
    // a chain of their own, longest first, until the menu fits.
    let mut disc = ring(60);
    disc.scenes[0] = row(1, 36, 60);
    for id in [1, 2] {
        disc.variables.push(Variable {
            id: VariableId(id),
            values: 2,
            initial: 0,
            life: Life::Game,
        });
    }
    for b in &mut disc.scenes[0].buttons {
        b.action.effects = [1, 2]
            .map(|id| Effect::Toggle {
                variable: VariableId(id),
            })
            .to_vec();
    }
    let limits = Limits {
        menus_per_titleset: 40,
        ..Limits::DVDAUTHOR
    };
    let program = compile_with(&disc, &limits).unwrap();
    assert_eq!(sizes(&program).len(), 2);
    let first = &program.titlesets[0].menus[0];
    assert_eq!(first.scene, SceneId(1));
    let chains: Vec<_> = first
        .buttons
        .iter()
        .filter_map(|b| {
            let Command::JumpMenu(to) = b.command else {
                panic!("not a jump");
            };
            let target = program.menu(to).unwrap();
            target.still.is_none().then_some((b.number, to, target))
        })
        .collect();
    assert!(!chains.is_empty());
    for (number, to, chain) in &chains {
        assert_eq!(to.titleset, 1, "button {number}");
        assert_eq!(chain.scene, SceneId(1));
        let Some(&Command::JumpMenu(on)) = chain.pre.last() else {
            panic!("not a jump");
        };
        assert_eq!(program.menu(on).unwrap().scene, SceneId(60));
    }
    // The buttons that moved are the first ones.
    let moved: Vec<u32> = chains.iter().map(|c| c.0).collect();
    assert_eq!(moved, (1..=moved.len() as u32).collect::<Vec<_>>());
    assert!(
        program
            .command_counts(limits.authoring)
            .all(|(_, n)| n <= 128)
    );
    // The native writer's jump table is shorter: nothing moves.
    let program = compile_with(&disc, &Limits::NATIVE).unwrap();
    assert_eq!(sizes(&program).len(), 1);
    let scenes: Vec<SceneId> = program.titlesets[0].menus.iter().map(|m| m.scene).collect();
    assert_eq!(scenes.iter().filter(|&&s| s == SceneId(1)).count(), 1);
}

#[test]
fn a_menu_that_cannot_be_made_to_fit_is_an_error() {
    // A menu of commands that cannot be moved: the selection of its button and the
    // exit dvdauthor puts in place of post commands.
    let limits = |commands_per_pgc| Limits {
        commands_per_pgc,
        ..Limits::DVDAUTHOR
    };
    let err = compile_with(&ring(2), &limits(1)).unwrap_err();
    assert!(
        matches!(
            err,
            CompileError::TooManyCommands {
                pgc: Pgc::Menu(SceneId(1)),
                commands: 2,
                max: 1
            }
        ),
        "{err}"
    );
    assert_eq!(
        err.to_string(),
        "the menu of scene 1 needs 2 navigation commands; \
         a program chain can have at most 1"
    );
    compile_with(&ring(2), &limits(2)).unwrap();
}

#[test]
fn the_native_writer_needs_no_jump_table() {
    // The menu of 36 buttons to another titleset fits in two commands: every button
    // is one instruction in the NAV pack, and the chain holds only the selection of
    // the default button. First play sets the target and jumps to its titleset.
    let disc = Disc {
        scenes: vec![row(1, 36, 2), row(2, 1, 1)],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let limits = |commands_per_pgc| Limits {
        menus_per_titleset: 1,
        commands_per_pgc,
        ..Limits::NATIVE
    };
    assert_eq!(sizes(&compile_with(&disc, &limits(2)).unwrap()), [1, 1]);
    let err = compile_with(&disc, &limits(1)).unwrap_err();
    assert!(matches!(
        err,
        CompileError::TooManyCommands {
            pgc: Pgc::FirstPlay,
            commands: 2,
            max: 1
        }
    ));
}

#[test]
fn native_limits_spread_menus_over_titlesets_of_1024() {
    // More menus than dvdauthor can address, in 4 titlesets of 1,000 or 1,001.
    let program = compile_with(&ring(4001), &Limits::NATIVE).unwrap();
    let sizes = sizes(&program);
    assert_eq!(sizes, [1001, 1000, 1000, 1000]);
    assert!(compile_with(&ring(99 * 1024), &Limits::NATIVE).is_ok());
    assert!(matches!(
        compile_with(&ring(99 * 1024 + 1), &Limits::NATIVE),
        Err(CompileError::TooManyMenus { .. })
    ));
}

#[test]
fn the_smallest_menu_needs_two_commands() {
    // Selecting the default button, and the exit dvdauthor puts in place of post
    // commands.
    let limits = Limits {
        commands_per_pgc: 2,
        ..Limits::DVDAUTHOR
    };
    let program = compile_with(&ring(3), &Limits::DVDAUTHOR).unwrap();
    let counts: Vec<usize> = program
        .command_counts(Authoring::Dvdauthor)
        .map(|(_, n)| n)
        .collect();
    assert_eq!(counts, [2, 2, 2]);
    let counts: Vec<usize> = program
        .command_counts(Authoring::Native)
        .map(|(_, n)| n)
        .collect();
    assert_eq!(counts, [1, 1, 1]);
    compile_with(&ring(1), &limits).unwrap();
    let limits = Limits {
        commands_per_pgc: 1,
        ..Limits::DVDAUTHOR
    };
    let err = compile_with(&ring(1), &limits).unwrap_err();
    assert!(matches!(
        err,
        CompileError::TooManyCommands {
            pgc: Pgc::Menu(SceneId(1)),
            commands: 2,
            max: 1
        }
    ));
}

#[test]
fn too_many_scenes_for_the_titlesets_is_an_error() {
    let limits = Limits {
        menus_per_titleset: 1,
        titlesets: 2,
        ..Limits::DVDAUTHOR
    };
    compile_with(&ring(2), &limits).unwrap();
    let err = compile_with(&ring(3), &limits).unwrap_err();
    assert!(matches!(
        err,
        CompileError::TooManyMenus {
            menus: 3,
            menus_per_titleset: 1,
            titlesets: 2
        }
    ));
    assert_eq!(
        err.to_string(),
        "3 menus do not fit in 2 titlesets of at most 1 menus each"
    );
    // 99 titlesets of 98 menus.
    assert!(compile_with(&ring(9702), &Limits::DVDAUTHOR).is_ok());
    assert!(matches!(
        compile_with(&ring(9703), &Limits::DVDAUTHOR),
        Err(CompileError::TooManyMenus { menus: 9703, .. })
    ));
}

#[test]
fn a_button_outside_the_still_is_an_error() {
    let mut disc = three_scenes();
    disc.scenes[2].buttons[1].rect = rect(600, 0, 700, 333);
    let err = compile_with(&disc, &Limits::DVDAUTHOR).unwrap_err();
    assert!(matches!(
        err,
        CompileError::InvisibleButton {
            scene: SceneId(30),
            button: ButtonId(1)
        }
    ));
}

#[test]
fn an_invalid_disc_is_an_error() {
    let mut disc = three_scenes();
    disc.entry = SceneId(99);
    assert!(matches!(
        compile_with(&disc, &Limits::DVDAUTHOR),
        Err(CompileError::Invalid(_))
    ));
}

#[test]
fn bad_overrides_are_an_error() {
    let overrides = AdjacencyOverrides::from_json(r#"{"scenes": {"99": {"default": 0}}}"#).unwrap();
    let err = compile(
        &three_scenes(),
        &overrides,
        VideoStandard::Pal,
        &Limits::DVDAUTHOR,
    )
    .unwrap_err();
    assert!(matches!(err, CompileError::Layout(_)));
}

fn clip(n: u8, millis: u32) -> ld_ir::Clip {
    ld_ir::Clip {
        media: MediaRef {
            hash: ContentHash([n; 32]),
            kind: MediaKind::Clip,
        },
        millis,
    }
}

#[test]
fn clips_play_on_entering_their_scene_and_motion_loops() {
    let mut disc = three_scenes();
    disc.scenes[2].clips = vec![clip(1, 2000), clip(2, 1000)];
    disc.scenes[1].motion = Some(clip(3, 1000));
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let menus: Vec<_> = program.menus().collect();
    // Scene 30's look, then its chain of clips, which goes on to the look.
    let (look_at, _) = menus
        .iter()
        .find(|(_, m)| m.scene == SceneId(30) && m.still.is_some())
        .unwrap();
    let (chain_at, chain) = menus
        .iter()
        .find(|(_, m)| m.scene == SceneId(30) && m.plays_clips())
        .unwrap();
    assert_eq!(chain.clips, [clip(1, 2000), clip(2, 1000)]);
    assert!(chain.buttons.is_empty(), "short clips have no skip button");
    assert_eq!(chain.post, [Command::JumpMenu(*look_at)]);
    // Buttons to scene 30 enter the chain.
    let (_, fork) = menus.iter().find(|(_, m)| m.scene == SceneId(10)).unwrap();
    assert_eq!(fork.buttons[0].command, Command::JumpMenu(*chain_at));
    // Scene 20's look loops its motion.
    let (motion_at, motion) = menus.iter().find(|(_, m)| m.scene == SceneId(20)).unwrap();
    assert_eq!(motion.clips, [clip(3, 1000)]);
    assert!(motion.still.is_some() && !motion.plays_clips());
    assert_eq!(motion.post, [Command::JumpMenu(*motion_at)]);
}

#[test]
fn a_long_clip_has_a_button_that_skips_it() {
    let mut disc = three_scenes();
    disc.scenes[2].clips = vec![clip(1, 2000), clip(2, 12_000)];
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let (_, chain) = program.menus().find(|(_, m)| m.plays_clips()).unwrap();
    assert_eq!(chain.buttons.len(), 1);
    assert_eq!(chain.buttons[0].source, ld_compile::SKIP);
    assert_eq!(chain.default_button, 1);
    assert_eq!(chain.buttons[0].command, chain.post[0]);
}

#[test]
fn clips_over_a_titleset_s_menu_vobs_are_an_error_of_their_own() {
    let mut disc = three_scenes();
    // 900 s at 10.08 Mbit/s is more than 1 GiB.
    disc.scenes[0].clips = vec![clip(1, 900_000)];
    let error = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            CompileError::ClipsTooLarge {
                scene: SceneId(10),
                max: ld_compile::MENU_VOB_BYTES,
                ..
            }
        ),
        "{error}"
    );
    // Smaller clips that do not fit together go to titlesets of their own.
    disc.scenes[0].clips = vec![clip(1, 500_000)];
    disc.scenes[1].clips = vec![clip(2, 500_000)];
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    assert!(program.titlesets.len() >= 2);
}
