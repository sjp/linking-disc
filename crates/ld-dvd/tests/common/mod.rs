//! A small synthetic disc shared by the tests.

#![allow(dead_code, reason = "each test uses a different part")]

use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, compile};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize, VideoStandard,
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
        action: Action::GoTo(SceneId(to)),
        hint,
    }
}

/// The still of scene `id`.
pub fn still(id: u32) -> MediaRef {
    MediaRef {
        hash: ContentHash([id.to_le_bytes()[0]; 32]),
        kind: MediaKind::Still,
    }
}

fn scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        id: SceneId(id),
        still: still(id),
        buttons,
        source_size: SourceSize {
            width: 544,
            height: 333,
        },
    }
}

/// Three scenes in a loop: a fork, a corridor and a turn back, starting in the
/// corridor.
pub fn three_scenes() -> Disc {
    Disc {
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
    }
}

/// The three scenes compiled for `standard` with at most two menus per titleset, so
/// that they need two titlesets and some buttons jump between them.
pub fn three_scene_program(standard: VideoStandard) -> CompiledDisc {
    let limits = Limits {
        menus_per_titleset: 2,
        ..Limits::DVDAUTHOR
    };
    compile(
        &three_scenes(),
        &AdjacencyOverrides::default(),
        standard,
        &limits,
    )
    .unwrap()
}
