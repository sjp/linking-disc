//! Validation: a well-formed disc passes and each problem is reported.

use std::collections::BTreeSet;

use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Clip, Comparison, Condition, ContentHash, Disc,
    Effect, Invalid, Life, MAX_STATES_CHECKED, MediaKind, MediaRef, Place, Problem, Scene, SceneId,
    SourceRect, SourceSize, Values, Variable, VariableId, Variant,
};

fn button(id: u32, to: u32) -> Button {
    Button {
        id: ButtonId(id),
        rect: SourceRect {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        },
        action: Action::go_to(SceneId(to)),
        hint: ButtonHint::Forward,
        when: None,
    }
}

fn scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        variants: Vec::new(),
        on_enter: Vec::new(),
        id: SceneId(id),
        still: MediaRef {
            hash: ContentHash([id as u8; 32]),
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

/// Scenes 1 → 2 → 3 → 1.
fn ring() -> Disc {
    Disc {
        scenes: vec![
            scene(1, vec![button(0, 2)]),
            scene(2, vec![button(0, 3), button(1, 1)]),
            scene(3, vec![button(0, 1)]),
        ],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

fn problems(disc: &Disc) -> Vec<Problem> {
    disc.validate()
        .err()
        .map(|Invalid(p)| p)
        .unwrap_or_default()
}

#[test]
fn well_formed_disc_passes() {
    assert_eq!(ring().validate(), Ok(()));
}

#[test]
fn no_scenes() {
    let disc = Disc {
        scenes: vec![],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    assert_eq!(
        problems(&disc),
        [Problem::NoScenes, Problem::MissingEntry(SceneId(1))]
    );
}

#[test]
fn missing_entry() {
    let mut disc = ring();
    disc.entry = SceneId(9);
    assert_eq!(problems(&disc), [Problem::MissingEntry(SceneId(9))]);
}

#[test]
fn screen_ids_are_kept_for_the_disc_own_screens() {
    let mut disc = ring();
    let id = SceneId::FIRST_SCREEN.0 + 7;
    disc.scenes.push(scene(id, vec![button(0, 1)]));
    assert_eq!(problems(&disc), [Problem::ScreenId(SceneId(id))]);
    assert_eq!(
        Problem::ScreenId(SceneId(id)).to_string(),
        format!("scene {id} has an ID kept for the disc's own screens")
    );
    assert_eq!(SceneId(id).to_string(), "screen 7");
    assert_eq!(SceneId::PAUSE_MENU.to_string(), "the pause menu");
    assert_eq!(SceneId::TITLE_MENU.to_string(), "the title menu");
    assert_eq!(SceneId::DISPATCHER.to_string(), "the scene dispatcher");
    assert!(!SceneId(SceneId::FIRST_SCREEN.0 - 1).is_screen());
}

#[test]
fn the_save_code_s_symbols_have_ids_of_their_own() {
    let mut ids = BTreeSet::from([
        SceneId::TITLE_MENU,
        SceneId::PAUSE_MENU,
        SceneId::DISPATCHER,
    ]);
    for position in 0..SceneId::SAVE_CODE_SYMBOLS {
        let id = SceneId::save_code(position);
        assert!(id.is_screen() && ids.insert(id), "{position}");
    }
    assert_eq!(
        SceneId::save_code(1).to_string(),
        "the save code's symbol 2"
    );
}

#[test]
fn entering_a_save_code_has_ids_of_its_own() {
    let mut ids: BTreeSet<SceneId> = (0..SceneId::SAVE_CODE_SYMBOLS)
        .map(SceneId::save_code)
        .chain([
            SceneId::TITLE_MENU,
            SceneId::PAUSE_MENU,
            SceneId::DISPATCHER,
        ])
        .collect();
    for id in [SceneId::CODE_NOT_RECOGNISED, SceneId::LOAD_CODE]
        .into_iter()
        .chain((0..=SceneId::SAVE_CODE_SYMBOLS).map(SceneId::keypad))
        .chain((0..SceneId::PAGE_SCREENS).map(SceneId::pages))
    {
        assert!(id.is_screen() && ids.insert(id), "{id}");
    }
    assert_eq!(
        SceneId::keypad(2).to_string(),
        "the keypad with 2 symbols typed"
    );
    assert_eq!(
        SceneId::CODE_NOT_RECOGNISED.to_string(),
        "the code not recognised screen"
    );
}

#[test]
fn dangling_target() {
    let mut disc = ring();
    disc.scenes[1].buttons[1].action = Action::go_to(SceneId(4));
    assert_eq!(
        problems(&disc),
        [Problem::DanglingTarget {
            scene: SceneId(2),
            button: ButtonId(1),
            target: SceneId(4),
        }]
    );
}

#[test]
fn duplicate_scene() {
    let mut disc = ring();
    disc.scenes.push(scene(3, vec![button(0, 1)]));
    assert_eq!(problems(&disc), [Problem::DuplicateScene(SceneId(3))]);
}

#[test]
fn duplicate_button() {
    let mut disc = ring();
    disc.scenes[1].buttons.push(button(1, 3));
    assert_eq!(
        problems(&disc),
        [Problem::DuplicateButton {
            scene: SceneId(2),
            button: ButtonId(1),
        }]
    );
}

#[test]
fn empty_scene() {
    let mut disc = ring();
    disc.scenes[2].buttons.clear();
    assert_eq!(problems(&disc), [Problem::EmptyScene(SceneId(3))]);
}

#[test]
fn out_of_order_ids_are_reported_and_sorting_fixes_them() {
    let mut disc = ring();
    disc.scenes.swap(0, 2);
    disc.scenes[1].buttons.swap(0, 1);
    assert_eq!(
        problems(&disc),
        [
            Problem::ScenesOutOfOrder(SceneId(2), SceneId(3)),
            Problem::ButtonsOutOfOrder {
                scene: SceneId(2),
                button: ButtonId(0),
                after: ButtonId(1),
            },
            Problem::ScenesOutOfOrder(SceneId(1), SceneId(2)),
        ]
    );
    disc.sort_by_id();
    assert_eq!(disc, ring());
}

#[test]
fn every_problem_is_reported_in_one_message() {
    let mut disc = ring();
    disc.entry = SceneId(9);
    disc.scenes[2].buttons.clear();
    let message = disc.validate().unwrap_err().to_string();
    assert_eq!(
        message,
        "invalid disc: the entry scene 9 does not exist; scene 3 has no buttons"
    );
}

fn variable(id: u32, values: u16) -> Variable {
    Variable {
        id: VariableId(id),
        values,
        initial: 0,
        life: Life::Game,
    }
}

/// The ring with a two-valued variable 1 and a ten-valued variable 2.
fn stateful_ring() -> Disc {
    let mut disc = ring();
    disc.variables = vec![variable(1, 2), variable(2, 10)];
    disc
}

const SCENE: SceneId = SceneId(2);
const BUTTON: ButtonId = ButtonId(1);
const AT_BUTTON: Place = Place::Action {
    scene: SCENE,
    button: BUTTON,
};
const AT_WHEN: Place = Place::When {
    scene: SCENE,
    button: BUTTON,
};

/// The problems of the stateful ring with `effect` on scene 2's button 1.
fn effect_problems(effect: Effect) -> Vec<Problem> {
    let mut disc = stateful_ring();
    disc.scenes[1].buttons[1].action.effects.push(effect);
    problems(&disc)
}

/// The problems of the stateful ring with `condition` on scene 2's button 1.
fn condition_problems(condition: Condition) -> Vec<Problem> {
    let mut disc = stateful_ring();
    disc.scenes[1].buttons[1].when = Some(condition);
    problems(&disc)
}

#[test]
fn stateful_disc_passes() {
    let mut disc = stateful_ring();
    let toggle = Effect::Toggle {
        variable: VariableId(1),
    };
    disc.scenes[0].on_enter.push(toggle);
    disc.scenes[0].variants.push(Variant {
        when: Condition::equals(VariableId(2), 9),
        still: MediaRef {
            hash: ContentHash([9; 32]),
            kind: MediaKind::Still,
        },
        motion: None,
        cue: None,
        sound: None,
    });
    disc.scenes[1].buttons[0].when = Some(Condition::equals(VariableId(1), 0));
    disc.scenes[1].buttons[1].when = Some(Condition::equals(VariableId(1), 1));
    disc.scenes[1].buttons[1].action = Action {
        effects: vec![toggle],
        go_to: None,
        clips: Vec::new(),
    };
    disc.variables[1].life = Life::Local(vec![SceneId(1), SceneId(3)]);
    assert_eq!(disc.validate(), Ok(()));
}

#[test]
fn idle_button() {
    let mut disc = ring();
    disc.scenes[1].buttons[1].action.go_to = None;
    assert_eq!(
        problems(&disc),
        [Problem::IdleButton {
            scene: SCENE,
            button: BUTTON,
        }]
    );
    // A button that only plays clips does something.
    disc.scenes[1].buttons[1].action.clips = vec![Clip {
        media: MediaRef {
            hash: ContentHash([9; 32]),
            kind: MediaKind::Clip,
        },
        millis: 1000,
    }];
    assert_eq!(disc.validate(), Ok(()));
}

#[test]
fn duplicate_and_out_of_order_variables() {
    let mut disc = stateful_ring();
    disc.variables.push(variable(1, 3));
    disc.variables.push(variable(0, 2));
    assert_eq!(
        problems(&disc),
        [
            Problem::DuplicateVariable(VariableId(1)),
            Problem::VariablesOutOfOrder(VariableId(0), VariableId(1)),
        ]
    );
    disc.variables.remove(2);
    disc.sort_by_id();
    assert_eq!(disc.validate(), Ok(()));
}

#[test]
fn variable_ranges() {
    let mut disc = stateful_ring();
    disc.variables[0].values = 0;
    disc.variables[1].initial = 10;
    assert_eq!(
        problems(&disc),
        [
            Problem::NoValues(VariableId(1)),
            Problem::InitialOutOfRange {
                variable: VariableId(2),
                initial: 10,
                values: 10,
            },
        ]
    );
}

#[test]
fn local_life_scenes() {
    let mut disc = stateful_ring();
    disc.variables[0].life = Life::Local(Vec::new());
    disc.variables[1].life = Life::Local(vec![SceneId(1), SceneId(7)]);
    assert_eq!(
        problems(&disc),
        [
            Problem::NoLocalScenes(VariableId(1)),
            Problem::UnknownLocalScene {
                variable: VariableId(2),
                scene: SceneId(7),
            },
        ]
    );
}

#[test]
fn unknown_variable_everywhere() {
    let missing = VariableId(5);
    let mut disc = ring();
    disc.scenes[0]
        .on_enter
        .push(Effect::Toggle { variable: missing });
    let still = disc.scenes[0].still;
    disc.scenes[0].variants.push(Variant {
        when: Condition::equals(missing, 0),
        still,
        motion: None,
        cue: None,
        sound: None,
    });
    disc.scenes[1].buttons[1].when = Some(Condition::Not(Box::new(Condition::equals(missing, 0))));
    disc.scenes[1].buttons[1].action.effects.push(Effect::Set {
        variable: missing,
        value: 0,
    });
    let unknown = |place| Problem::UnknownVariable {
        place,
        variable: missing,
    };
    assert_eq!(
        problems(&disc),
        [
            unknown(Place::Variant {
                scene: SceneId(1),
                index: 0,
            }),
            unknown(Place::OnEnter(SceneId(1))),
            unknown(AT_WHEN),
            unknown(AT_BUTTON),
        ]
    );
}

#[test]
fn constants_out_of_range() {
    let out = |place, value| Problem::ValueOutOfRange {
        place,
        variable: VariableId(2),
        value,
        values: 10,
    };
    let set = Effect::Set {
        variable: VariableId(2),
        value: 10,
    };
    assert_eq!(effect_problems(set), [out(AT_BUTTON, 10)]);
    let compare = Condition::Compare {
        variable: VariableId(2),
        op: Comparison::Lt,
        value: 11,
    };
    assert_eq!(condition_problems(compare), [out(AT_WHEN, 11)]);
    // The highest value is in range.
    assert_eq!(condition_problems(Condition::equals(VariableId(2), 9)), []);
}

#[test]
fn bit_masks() {
    let bits = |mask| Condition::AnyBits {
        variable: VariableId(2),
        mask,
    };
    // Ten values need four bits.
    assert_eq!(condition_problems(bits(0b1001)), []);
    for mask in [0, 0b1_0000] {
        assert_eq!(
            condition_problems(bits(mask)),
            [Problem::BadMask {
                place: AT_WHEN,
                variable: VariableId(2),
                mask,
                values: 10,
            }]
        );
    }
}

#[test]
fn toggle_needs_two_values() {
    let toggle = |id| Effect::Toggle {
        variable: VariableId(id),
    };
    assert_eq!(effect_problems(toggle(1)), []);
    assert_eq!(
        effect_problems(toggle(2)),
        [Problem::NotBinary {
            place: AT_BUTTON,
            variable: VariableId(2),
            values: 10,
        }]
    );
}

#[test]
fn flips_need_a_power_of_two_and_bits_in_range() {
    let flip = |id, mask| Effect::FlipBits {
        variable: VariableId(id),
        mask,
    };
    assert_eq!(effect_problems(flip(1, 1)), []);
    for (id, mask, values) in [(1, 0, 2), (1, 2, 2), (2, 1, 10)] {
        assert_eq!(
            effect_problems(flip(id, mask)),
            [Problem::BadFlip {
                place: AT_BUTTON,
                variable: VariableId(id),
                mask,
                values,
            }]
        );
    }
}

#[test]
fn step_amounts() {
    for (amount, ok) in [(0, false), (1, true), (9, true), (10, false)] {
        for at_end in [AtEnd::Wrap, AtEnd::Clamp] {
            let effects = [
                Effect::Add {
                    variable: VariableId(2),
                    amount,
                    at_end,
                },
                Effect::Subtract {
                    variable: VariableId(2),
                    amount,
                    at_end,
                },
            ];
            for effect in effects {
                let expected = if ok {
                    vec![]
                } else {
                    vec![Problem::BadAmount {
                        place: AT_BUTTON,
                        variable: VariableId(2),
                        amount,
                        values: 10,
                    }]
                };
                assert_eq!(effect_problems(effect), expected);
            }
        }
    }
}

#[test]
fn empty_and_or() {
    for condition in [Condition::And(vec![]), Condition::Or(vec![])] {
        let found = condition_problems(Condition::Not(Box::new(condition)));
        assert_eq!(found, [Problem::EmptyCondition(AT_WHEN)]);
    }
}

#[test]
fn no_way_out() {
    let mut disc = stateful_ring();
    let lever = VariableId(1);
    let dial = VariableId(2);
    // Button 0 while the lever is up; button 1 while the dial is below 3.
    disc.scenes[1].buttons[0].when = Some(Condition::equals(lever, 1));
    disc.scenes[1].buttons[1].when = Some(Condition::Compare {
        variable: dial,
        op: Comparison::Lt,
        value: 3,
    });
    let problem = Problem::NoWayOut {
        scene: SCENE,
        state: Values(vec![(lever, 0), (dial, 3)]),
    };
    assert_eq!(problems(&disc), std::slice::from_ref(&problem));
    assert_eq!(
        problem.to_string(),
        "scene 2 shows no button when variable 1 = 0, variable 2 = 3"
    );

    // Covering the lever down with the dial at 3 or more leaves every state a button.
    disc.scenes[1].buttons[1].when = Some(Condition::Or(vec![
        Condition::equals(lever, 0),
        Condition::Compare {
            variable: dial,
            op: Comparison::Lt,
            value: 3,
        },
    ]));
    assert_eq!(disc.validate(), Ok(()));

    // A button with no condition is always a way out.
    disc.scenes[1].buttons[1].when = None;
    disc.scenes[1].buttons[0].when = Some(Condition::Or(vec![]));
    assert_eq!(
        problems(&disc),
        [Problem::EmptyCondition(Place::When {
            scene: SCENE,
            button: ButtonId(0),
        })]
    );
}

#[test]
fn no_way_out_is_not_checked_past_the_state_limit() {
    let mut disc = ring();
    let big = u16::try_from(MAX_STATES_CHECKED.isqrt() + 1).unwrap();
    disc.variables = vec![variable(1, big), variable(2, big)];
    let never = Condition::And(vec![
        Condition::equals(VariableId(1), 0),
        Condition::equals(VariableId(1), 1),
    ]);
    disc.scenes[2].buttons[0].when = Some(never.clone());
    disc.variables[1].values = 1;
    assert_eq!(problems(&disc).len(), 1, "checked while the states are few");
    disc.scenes[2].buttons[0].when = Some(Condition::And(vec![
        never,
        Condition::equals(VariableId(2), 0),
    ]));
    disc.variables[1].values = big;
    assert_eq!(disc.validate(), Ok(()), "not checked past the limit");
}

#[test]
fn a_clip_must_be_a_clip_that_lasts() {
    let clip = |kind, millis| ld_ir::Clip {
        media: MediaRef {
            hash: ContentHash([9; 32]),
            kind,
        },
        millis,
    };
    let mut disc = ring();
    disc.scenes[0].clips.push(clip(MediaKind::Clip, 2000));
    disc.scenes[1].motion = Some(clip(MediaKind::Clip, 500));
    assert_eq!(disc.validate(), Ok(()));
    disc.scenes[0].clips.push(clip(MediaKind::Still, 2000));
    disc.scenes[1].motion = Some(clip(MediaKind::Clip, 0));
    assert_eq!(
        problems(&disc),
        [Problem::BadClip(SceneId(1)), Problem::BadClip(SceneId(2))]
    );
    assert!(disc.has_clips());
    let stills = disc.without_clips();
    assert!(!stills.has_clips());
    assert_eq!(stills.validate(), Ok(()));
}

#[test]
fn a_cue_names_music_its_variable_holds() {
    let clip = Clip {
        media: MediaRef {
            hash: ContentHash([9; 32]),
            kind: MediaKind::Clip,
        },
        millis: 10_000,
    };
    let mut disc = ring();
    disc.variables = vec![variable(7, 3)];
    let cue = |music| ld_ir::Cue {
        variable: VariableId(7),
        music,
        clip: (music != 0).then_some(clip),
    };
    disc.scenes[0].cue = Some(cue(2));
    disc.scenes[1].cue = Some(cue(0));
    assert_eq!(disc.validate(), Ok(()));
    assert!(disc.has_clips());
    // Without its clips the disc plays no music, and has no variable to hold it.
    let stills = disc.without_clips();
    assert!(stills.scenes.iter().all(|s| s.cue.is_none()));
    assert!(stills.variables.is_empty());
    assert_eq!(stills.validate(), Ok(()));
    disc.scenes[2].cue = Some(cue(3));
    assert_eq!(
        problems(&disc),
        [Problem::ValueOutOfRange {
            place: Place::Cue(SceneId(3)),
            variable: VariableId(7),
            value: 3,
            values: 3,
        }]
    );
}

#[test]
fn a_held_sound_is_a_sound_that_lasts_under_a_still_look() {
    let sound = |kind, millis| ld_ir::HeldSound {
        media: MediaRef {
            hash: ContentHash([5; 32]),
            kind,
        },
        millis,
    };
    let mut disc = ring();
    disc.scenes[0].sound = Some(sound(MediaKind::Sound, 10_000));
    assert_eq!(disc.validate(), Ok(()));
    assert_eq!(disc.scenes[0].sounds().count(), 1);
    // Without its clips the disc holds no sound either.
    let stills = disc.without_clips();
    assert!(stills.scenes.iter().all(|s| s.sounds().next().is_none()));
    assert_eq!(stills.validate(), Ok(()));
    // Not another kind of media, not for no time, and not under a look in motion.
    disc.scenes[1].sound = Some(sound(MediaKind::Clip, 10_000));
    disc.scenes[2].sound = Some(sound(MediaKind::Sound, 0));
    disc.scenes[0].motion = Some(Clip {
        media: MediaRef {
            hash: ContentHash([9; 32]),
            kind: MediaKind::Clip,
        },
        millis: 500,
    });
    assert_eq!(
        problems(&disc),
        [
            Problem::BadSound(SceneId(1)),
            Problem::BadSound(SceneId(2)),
            Problem::BadSound(SceneId(3))
        ]
    );
}
