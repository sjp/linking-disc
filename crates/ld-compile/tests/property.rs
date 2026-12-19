//! Every generated layout is fully reachable from its default button, and back.

use ld_compile::{Direction, layout};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize,
};
use proptest::prelude::*;

/// The most buttons a DVD menu can hold.
const MAX_BUTTONS: usize = 36;

const HINTS: [ButtonHint; 5] = [
    ButtonHint::Forward,
    ButtonHint::Left,
    ButtonHint::Right,
    ButtonHint::Use,
    ButtonHint::Other,
];

/// A coordinate: usually on a coarse grid, so that buttons often overlap, share centres
/// or are empty; sometimes anywhere, including outside the still.
fn spread() -> BoxedStrategy<i32> {
    prop_oneof![
        3 => (0..6i32).prop_map(|v| v * 100),
        2 => -100..700i32,
        1 => Just(-32000),
        1 => Just(32000),
    ]
    .boxed()
}

/// A coordinate on a grid so coarse that many buttons share each centre.
fn clustered() -> BoxedStrategy<i32> {
    (0..3i32).prop_map(|v| v * 100).boxed()
}

fn scene() -> impl Strategy<Value = Scene> {
    prop_oneof![scene_from(spread()), scene_from(clustered())]
}

fn scene_from(coordinate: BoxedStrategy<i32>) -> impl Strategy<Value = Scene> {
    let c = || coordinate.clone();
    let button = (c(), c(), c(), c(), 0..HINTS.len());
    (
        prop::collection::vec(button, 1..=MAX_BUTTONS),
        1..700u32,
        1..600u32,
    )
        .prop_map(|(buttons, width, height)| Scene {
            variants: Vec::new(),
            on_enter: Vec::new(),
            id: SceneId(1),
            still: MediaRef {
                hash: ContentHash([0; 32]),
                kind: MediaKind::Still,
            },
            buttons: buttons
                .into_iter()
                .enumerate()
                .map(|(i, (left, top, right, bottom, hint))| Button {
                    id: ButtonId(i as u32),
                    rect: SourceRect {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    action: Action::go_to(SceneId(1)),
                    hint: HINTS[hint],
                    when: None,
                })
                .collect(),
            source_size: SourceSize { width, height },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        })
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn every_layout_reaches_every_button_from_the_default(scene in scene()) {
        let a = layout(&scene).unwrap();
        let ids: Vec<ButtonId> = scene.buttons.iter().map(|b| b.id).collect();
        prop_assert_eq!(a.links.keys().copied().collect::<Vec<_>>(), ids.clone());
        prop_assert!(ids.contains(&a.default));
        prop_assert_eq!(a.reachable_from(a.default).into_iter().collect::<Vec<_>>(), ids.clone());
        for &id in &ids {
            prop_assert!(a.reachable_from(id).contains(&a.default), "{} cannot get back", id);
            for d in Direction::ALL {
                if let Some(to) = a.neighbour(id, d) {
                    prop_assert!(to != id, "{} links to itself", id);
                }
            }
        }
        prop_assert!(a.is_strongly_connected());
        prop_assert_eq!(layout(&scene).unwrap(), a);
    }
}
