//! Clips in the player: a chain of clips plays through as a step of its own
//! (`Key::Wait`), a long clip's button skips it, and a look's motion loops; the check
//! reaches and counts the chains.

use ld_compile::{AdjacencyOverrides, Limits, SKIP, compile};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Clip, ContentHash, Disc, MediaKind, MediaRef, Scene,
    SceneId, SourceRect, SourceSize, VideoStandard,
};
use ld_vm::{Key, Options, Vm, check};

fn media(n: u8, kind: MediaKind) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind,
    }
}

fn scene(id: u32, to: u32) -> Scene {
    Scene {
        id: SceneId(id),
        still: media(id as u8, MediaKind::Still),
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons: vec![Button {
            id: ButtonId(0),
            rect: SourceRect {
                left: 100,
                top: 100,
                right: 200,
                bottom: 200,
            },
            action: Action::go_to(SceneId(to)),
            hint: ButtonHint::Forward,
            when: None,
        }],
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

/// Scene 1 → 2 → 3 → 1: scene 2 plays a short clip and a `long` one on arrival, and
/// scene 3's look moves.
fn disc(long: u32) -> Disc {
    let mut scenes = vec![scene(1, 2), scene(2, 3), scene(3, 1)];
    scenes[1].clips = vec![
        Clip {
            media: media(20, MediaKind::Clip),
            millis: 1500,
        },
        Clip {
            media: media(21, MediaKind::Clip),
            millis: long,
        },
    ];
    scenes[2].motion = Some(Clip {
        media: media(30, MediaKind::Clip),
        millis: 1000,
    });
    Disc {
        scenes,
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

#[test]
fn a_chain_of_clips_plays_through_and_a_long_one_can_be_skipped() {
    for (long, skips) in [(3000, false), (30_000, true)] {
        let program = compile(
            &disc(long),
            &AdjacencyOverrides::default(),
            VideoStandard::Ntsc,
            &Limits::NATIVE,
        )
        .unwrap();
        let vm = Vm::new(&program);
        let scene = |s: &ld_vm::State| program.menu(s.menu).unwrap().scene;
        let start = vm.start().unwrap();
        let playing = vm.press(start, Key::Enter).unwrap();
        let chain = program.menu(playing.menu).unwrap();
        assert!(chain.plays_clips());
        assert_eq!(scene(&playing), SceneId(2));
        // The clips play to their end, then the look is shown.
        let shown = vm.press(playing, Key::Wait).unwrap();
        assert_eq!(scene(&shown), SceneId(2));
        assert!(!program.menu(shown.menu).unwrap().plays_clips());
        // Enter skips the clips only if one is long.
        let entered = vm.press(playing, Key::Enter).unwrap();
        if skips {
            assert_eq!(chain.button(playing.button).unwrap().source, SKIP);
            assert_eq!(entered, shown);
        } else {
            assert_eq!(entered, playing);
        }
        // The look in motion starts again when its clip ends.
        let moving = vm.press(shown, Key::Enter).unwrap();
        assert_eq!(scene(&moving), SceneId(3));
        assert_eq!(vm.press(moving, Key::Wait).unwrap(), moving);
        // Waiting does nothing on a still.
        assert_eq!(vm.press(start, Key::Wait).unwrap(), start);

        let report = check(&program, &Options::default());
        assert!(report.passed(), "{:?}", report.findings);
        let path = report.paths.iter().find(|p| p.menu == shown.menu).unwrap();
        let second = if skips { Key::Enter } else { Key::Wait };
        assert_eq!(path.keys, [Key::Enter, second]);
        assert!(report.paths.iter().any(|p| p.menu == playing.menu));
    }
}

#[test]
fn the_opening_plays_on_first_play_and_lands_on_the_entry() {
    let mut disc = disc(3000);
    disc.opening = vec![
        Clip {
            media: media(40, MediaKind::Clip),
            millis: 2000,
        },
        Clip {
            media: media(41, MediaKind::Clip),
            millis: 30_000,
        },
    ];
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let vm = Vm::new(&program);
    let start = vm.start().unwrap();
    let opening = program.menu(start.menu).unwrap();
    assert!(opening.plays_clips());
    assert_eq!(opening.clips, disc.opening);
    // The opening ends on the entry scene's look, and Enter skips it there at once.
    let landed = vm.press(start, Key::Wait).unwrap();
    let look = program.menu(landed.menu).unwrap();
    assert_eq!(look.scene, SceneId(1));
    assert!(!look.plays_clips());
    assert_eq!(opening.button(start.button).unwrap().source, SKIP);
    assert_eq!(vm.press(start, Key::Enter).unwrap(), landed);
    // Coming back to the entry scene does not play the opening again.
    let two = vm.press(landed, Key::Enter).unwrap();
    let two = vm.press(two, Key::Wait).unwrap();
    let three = vm.press(two, Key::Enter).unwrap();
    let back = vm.press(three, Key::Enter).unwrap();
    assert_eq!(back.menu, landed.menu);

    let report = check(&program, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
}

#[test]
fn a_button_plays_its_clips_before_its_move() {
    for (long, skips) in [(3000, false), (20_000, true)] {
        let mut disc = disc(3000);
        // Scene 1's button plays two clips, then goes to scene 2, which plays its own.
        disc.scenes[0].buttons[0].action.clips = vec![
            Clip {
                media: media(50, MediaKind::Clip),
                millis: 1000,
            },
            Clip {
                media: media(51, MediaKind::Clip),
                millis: long,
            },
        ];
        let program = compile(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Ntsc,
            &Limits::NATIVE,
        )
        .unwrap();
        let vm = Vm::new(&program);
        let start = vm.start().unwrap();
        let moving = vm.press(start, Key::Enter).unwrap();
        let chain = program.menu(moving.menu).unwrap();
        assert!(chain.plays_clips());
        assert_eq!(chain.scene, SceneId(1));
        assert_eq!(chain.clips, disc.scenes[0].buttons[0].action.clips);
        // When they end, play goes on to scene 2's entry: its own clips.
        let arrived = vm.press(moving, Key::Wait).unwrap();
        let arrival = program.menu(arrived.menu).unwrap();
        assert_eq!(arrival.scene, SceneId(2));
        assert_eq!(arrival.clips, disc.scenes[1].clips);
        let entered = vm.press(moving, Key::Enter).unwrap();
        if skips {
            assert_eq!(chain.button(moving.button).unwrap().source, SKIP);
            assert_eq!(entered, arrived);
        } else {
            assert_eq!(entered, moving);
        }
        let report = check(&program, &Options::default());
        assert!(report.passed(), "{:?}", report.findings);
        // A backend that authors stills only goes straight to scene 2.
        let stills = compile(
            &disc.without_clips(),
            &AdjacencyOverrides::default(),
            VideoStandard::Ntsc,
            &Limits::NATIVE,
        )
        .unwrap();
        assert!(stills.menus().all(|(_, m)| m.clips.is_empty()));
    }
}

#[test]
fn a_button_that_only_plays_clips_shows_its_scene_again() {
    let mut disc = disc(3000);
    // Scene 1 gains a button that plays a clip and goes nowhere.
    let mut button = disc.scenes[0].buttons[0].clone();
    button.id = ButtonId(1);
    button.rect.left = 300;
    button.rect.right = 400;
    button.action = Action {
        effects: Vec::new(),
        go_to: None,
        clips: vec![Clip {
            media: media(60, MediaKind::Clip),
            millis: 2000,
        }],
    };
    disc.scenes[0].buttons.push(button);
    disc.validate().unwrap();
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let vm = Vm::new(&program);
    let start = vm.start().unwrap();
    let on_it = vm.press(start, Key::Right).unwrap();
    assert_eq!(program.menu(on_it.menu).unwrap().scene, SceneId(1));
    let playing = vm.press(on_it, Key::Enter).unwrap();
    let chain = program.menu(playing.menu).unwrap();
    assert!(chain.plays_clips());
    assert_eq!(chain.clips, disc.scenes[0].buttons[1].action.clips);
    // When it ends, the scene's look is shown again.
    let back = vm.press(playing, Key::Wait).unwrap();
    assert_eq!(back.menu, start.menu);

    let report = check(&program, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
}
