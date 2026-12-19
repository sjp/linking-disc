use super::*;

fn set(gprm: u8, op: SetOp, value: u16) -> Command {
    Command::Set(Set::constant(gprm, op, value))
}

#[test]
fn a_symbol_goes_into_its_word_and_delete_takes_it_off() {
    let b = symbol_button;
    // The first symbol of each word replaces it; the others shift it up.
    assert_eq!(keypad_commands(0, 6, b(7)), [set(2, SetOp::Mov, 7)]);
    assert_eq!(
        keypad_commands(1, 6, b(7)),
        [set(2, SetOp::Mul, 32), set(2, SetOp::Add, 7)]
    );
    assert_eq!(keypad_commands(2, 6, b(0)), [set(2, SetOp::Mul, 32)]);
    assert_eq!(keypad_commands(3, 6, b(31)), [set(3, SetOp::Mov, 31)]);
    // Nothing once the code is whole.
    assert!(keypad_commands(6, 6, b(1)).is_empty());
    // Delete divides the last symbol's word.
    assert!(keypad_commands(0, 6, DELETE).is_empty());
    assert_eq!(keypad_commands(1, 6, DELETE), [set(2, SetOp::Div, 32)]);
    assert_eq!(keypad_commands(4, 6, DELETE), [set(3, SetOp::Div, 32)]);
    assert!(keypad_commands(2, 6, OK).is_empty());
}

#[test]
fn each_keypad_leads_on_back_and_to_the_check() {
    let mut disc = one_scene_disc();
    disc.checkpoints = Some(ld_ir::Checkpoints {
        scenes: vec![SceneId(1)],
        kept: Vec::new(),
        restore: Vec::new(),
        regions: Vec::new(),
    });
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    assert_eq!(codes.len(), 2);
    let scenes = keypad_scenes(&codes);
    assert_eq!(scenes.len(), 3);
    let go_to = |typed: usize, id: ButtonId| scenes[typed].0.buttons[id.0 as usize].action.go_to;
    assert_eq!(go_to(0, symbol_button(5)), Some(SceneId::keypad(1)));
    assert_eq!(go_to(2, symbol_button(5)), None);
    assert_eq!(go_to(0, DELETE), None);
    assert_eq!(go_to(2, DELETE), Some(SceneId::keypad(1)));
    assert_eq!(go_to(1, OK), Some(SceneId::CODE_NOT_RECOGNISED));
    assert_eq!(go_to(2, OK), Some(SceneId::LOAD_CODE));
    assert!(scenes.iter().all(|(s, _)| s.buttons.len() == 34));
}

/// A disc of one scene with one button and a progress variable of 3 values.
fn one_scene_disc() -> Disc {
    let rect = SourceRect {
        left: 0,
        top: 0,
        right: 100,
        bottom: 100,
    };
    Disc {
        scenes: vec![Scene {
            id: SceneId(1),
            still: ld_ir::MediaRef {
                hash: ld_ir::ContentHash([1; 32]),
                kind: ld_ir::MediaKind::Still,
            },
            variants: Vec::new(),
            on_enter: Vec::new(),
            buttons: vec![Button {
                id: ButtonId(0),
                rect,
                action: Action::go_to(SceneId(1)),
                hint: ButtonHint::Forward,
                when: None,
            }],
            source_size: SCREEN_SIZE,
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }],
        entry: SceneId(1),
        variables: vec![ld_ir::Variable {
            id: ld_ir::VariableId(1),
            values: 3,
            initial: 0,
            life: Life::Progress,
        }],
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

#[test]
fn codes_longer_than_two_words_cannot_be_entered() {
    let mut disc = one_scene_disc();
    disc.variables = (1..=8)
        .map(|id| ld_ir::Variable {
            id: ld_ir::VariableId(id),
            values: 16,
            initial: 0,
            life: Life::Progress,
        })
        .collect();
    disc.checkpoints = Some(ld_ir::Checkpoints {
        scenes: vec![SceneId(1)],
        kept: Vec::new(),
        restore: Vec::new(),
        regions: Vec::new(),
    });
    let err = crate::compile(
        &disc,
        &crate::AdjacencyOverrides::default(),
        ld_ir::VideoStandard::Pal,
        &crate::Limits::NATIVE,
    )
    .unwrap_err();
    assert!(
        matches!(err, CompileError::SaveCodeTooLong { symbols: 9, max: 6 }),
        "{err}"
    );
}
