//! Music cues in the player: entering a scene whose look starts music that is not
//! playing plays the cue's clip over the look with its buttons live, then shows the
//! look; entering it while the music plays shows the look at once, and so does showing
//! it again without entering it. A still look's menu holds the look's sound; its cue's
//! menu plays only the cue.

use ld_compile::{AdjacencyOverrides, Limits, compile};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Clip, Condition, ContentHash, Cue, Disc, Effect, Life,
    MediaKind, MediaRef, Scene, SceneId, SourceRect, SourceSize, Variable, VariableId, Variant,
    VideoStandard,
};
use ld_vm::{Key, Options, State, Vm, check};

/// The variable that holds the music playing.
const MUSIC: VariableId = VariableId(1);
/// A switch that changes scene 2's look.
const SWITCH: VariableId = VariableId(2);

fn media(n: u8, kind: MediaKind) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind,
    }
}

fn button(id: u32, left: i32, action: Action) -> Button {
    Button {
        id: ButtonId(id),
        rect: SourceRect {
            left,
            top: 100,
            right: left + 50,
            bottom: 200,
        },
        action,
        hint: ButtonHint::Forward,
        when: None,
    }
}

fn scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        id: SceneId(id),
        still: media(id as u8, MediaKind::Still),
        variants: Vec::new(),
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
}

fn cue(music: u16, clip: u8) -> Option<Cue> {
    Some(Cue {
        variable: MUSIC,
        music,
        clip: (clip != 0).then_some(Clip {
            media: media(clip, MediaKind::Clip),
            millis: 10_000,
        }),
    })
}

/// Scene 1 starts music 1; scene 2 changes nothing, but with the switch on its look
/// starts music 2, and it can go back to 1, on to 3, or flip the switch; scene 3 stops
/// the music.
fn disc() -> Disc {
    let mut one = scene(1, vec![button(0, 100, Action::go_to(SceneId(2)))]);
    one.cue = cue(1, 10);
    let mut two = scene(
        2,
        vec![
            button(0, 100, Action::go_to(SceneId(3))),
            button(1, 200, Action::go_to(SceneId(1))),
            button(
                2,
                300,
                Action {
                    effects: vec![Effect::Toggle { variable: SWITCH }],
                    go_to: None,
                    clips: Vec::new(),
                },
            ),
        ],
    );
    two.variants = vec![Variant {
        when: Condition::equals(SWITCH, 1),
        still: media(22, MediaKind::Still),
        motion: None,
        cue: cue(2, 20),
        sound: None,
    }];
    let mut three = scene(3, vec![button(0, 100, Action::go_to(SceneId(1)))]);
    three.cue = cue(0, 0);
    let variable = |id, values| Variable {
        id,
        values,
        initial: 0,
        life: Life::Game,
    };
    Disc {
        scenes: vec![one, two, three],
        entry: SceneId(1),
        variables: vec![variable(MUSIC, 3), variable(SWITCH, 2)],
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

/// Presses the button made from IR button `id` of the menu shown.
fn press(vm: &Vm<'_>, state: State, id: u32) -> State {
    let menu = vm.disc().menu(state.menu).unwrap();
    let number = menu
        .buttons
        .iter()
        .find(|b| b.source == ButtonId(id))
        .unwrap_or_else(|| panic!("no button {id} on {:?}", state.menu))
        .number;
    vm.press(
        State {
            button: number,
            ..state
        },
        Key::Enter,
    )
    .unwrap()
}

#[test]
fn a_cue_plays_when_its_music_starts_and_not_while_it_plays() {
    let disc = disc();
    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let program = compile(
            &disc,
            &AdjacencyOverrides::default(),
            standard,
            &Limits::NATIVE,
        )
        .unwrap();
        let vm = Vm::new(&program);
        let menu = |s: &State| program.menu(s.menu).unwrap();
        let clip = |s: &State| menu(s).clips.first().map(|c| c.media.hash.0[0]);
        let scene = |s: &State| menu(s).scene;

        // The first scene starts music 1: its cue plays over the look, buttons live.
        let start = vm.start().unwrap();
        assert_eq!((scene(&start), clip(&start)), (SceneId(1), Some(10)));
        assert!(!menu(&start).plays_clips());
        assert_eq!(menu(&start).still, Some(media(1, MediaKind::Still)));
        let look = vm.press(start, Key::Wait).unwrap();
        assert_eq!((scene(&look), clip(&look)), (SceneId(1), None));
        assert_eq!(menu(&look).buttons, menu(&start).buttons);
        // Its button works while the cue plays.
        let two = press(&vm, start, 0);
        assert_eq!((scene(&two), clip(&two)), (SceneId(2), None));
        assert_eq!(two, press(&vm, look, 0));
        // Back while music 1 plays: no cue.
        let back = press(&vm, two, 1);
        assert_eq!(back.menu, look.menu);
        // Flipping the switch shows the other look, without entering: no cue.
        let flipped = press(&vm, two, 2);
        assert_eq!((scene(&flipped), clip(&flipped)), (SceneId(2), None));
        assert_eq!(menu(&flipped).still, Some(media(22, MediaKind::Still)));
        // Entering with the switch on starts music 2, and back to 1 starts music 1.
        let one = press(&vm, flipped, 1);
        assert_eq!(one.menu, look.menu);
        let cued = press(&vm, one, 0);
        assert_eq!((scene(&cued), clip(&cued)), (SceneId(2), Some(20)));
        assert_eq!(vm.press(cued, Key::Wait).unwrap().menu, flipped.menu);
        let one = press(&vm, cued, 1);
        assert_eq!(clip(&one), Some(10));
        // Scene 3 stops the music: coming back to 1 plays its cue again.
        let three = press(&vm, two, 0);
        assert_eq!((scene(&three), clip(&three)), (SceneId(3), None));
        let again = press(&vm, three, 0);
        assert_eq!(again.menu, start.menu);

        let report = check(&program, &Options::default());
        assert!(report.passed(), "{:?}", report.findings);
    }
    // Without clips the disc has no cues, nor the variable that holds the music.
    let stills = disc.without_clips();
    assert_eq!(stills.variables.len(), 1);
    compile(
        &stills,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
}

#[test]
fn a_still_look_holds_its_sound_and_its_cue_plays_the_cue_alone() {
    let held = |n: u8| ld_ir::HeldSound {
        media: media(n, MediaKind::Sound),
        millis: 10_000,
    };
    let mut disc = disc();
    disc.scenes[0].sound = Some(held(31));
    disc.scenes[1].variants[0].sound = Some(held(32));
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let vm = Vm::new(&program);
    let sound = |s: &State| {
        program
            .menu(s.menu)
            .unwrap()
            .sound
            .map(|h| h.media.hash.0[0])
    };
    // The cue plays its clip alone; the look it shows holds the look's sound.
    let start = vm.start().unwrap();
    assert_eq!(sound(&start), None);
    let look = vm.press(start, Key::Wait).unwrap();
    assert_eq!(sound(&look), Some(31));
    // Scene 2's own look is silent; its variant's holds its sound.
    let two = press(&vm, look, 0);
    assert_eq!(sound(&two), None);
    let flipped = press(&vm, two, 2);
    assert_eq!(sound(&flipped), Some(32));
    let report = check(&program, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
    // Without clips no look holds a sound.
    let stills = compile(
        &disc.without_clips(),
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    assert!(stills.menus().all(|(_, m)| m.sound.is_none()));
}
