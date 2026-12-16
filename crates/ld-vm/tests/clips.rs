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
