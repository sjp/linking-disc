//! Validation: a well-formed disc passes and each problem is reported.

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, Invalid, MediaKind, MediaRef, Problem,
    Scene, SceneId, SourceRect, SourceSize,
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
