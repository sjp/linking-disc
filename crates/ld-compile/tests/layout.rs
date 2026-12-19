//! Layouts of hand-made scenes: grids, single buttons, overlapping and degenerate
//! buttons, turns, the default button, and overrides.

use ld_compile::{
    Adjacency, AdjacencyOverrides, Direction, LayoutError, Links, SceneOverrides, layout,
    layout_disc, layout_with,
};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize,
};

const W: u32 = 544;
const H: u32 = 333;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
    SourceRect {
        left,
        top,
        right,
        bottom,
    }
}

fn scene(id: u32, buttons: &[(u32, SourceRect, ButtonHint)]) -> Scene {
    Scene {
        variants: Vec::new(),
        on_enter: Vec::new(),
        id: SceneId(id),
        still: MediaRef {
            hash: ContentHash([0; 32]),
            kind: MediaKind::Still,
        },
        buttons: buttons
            .iter()
            .map(|&(b, rect, hint)| Button {
                id: ButtonId(b),
                rect,
                action: Action::go_to(SceneId(id)),
                hint,
                when: None,
            })
            .collect(),
        source_size: SourceSize {
            width: W,
            height: H,
        },
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// A scene of buttons that all go forward.
fn forward(buttons: &[(u32, SourceRect)]) -> Scene {
    let b: Vec<_> = buttons
        .iter()
        .map(|&(id, r)| (id, r, ButtonHint::Forward))
        .collect();
    scene(1, &b)
}

fn links(up: Option<u32>, down: Option<u32>, left: Option<u32>, right: Option<u32>) -> Links {
    Links {
        up: up.map(ButtonId),
        down: down.map(ButtonId),
        left: left.map(ButtonId),
        right: right.map(ButtonId),
    }
}

fn link(a: &Adjacency, from: u32, d: Direction) -> Option<u32> {
    a.neighbour(ButtonId(from), d).map(|b| b.0)
}

/// A 3×3 grid of 40×40 buttons, numbered 1 to 9 in reading order.
fn grid() -> Scene {
    let mut buttons = Vec::new();
    for row in 0..3 {
        for col in 0..3 {
            let (x, y) = (100 + 150 * col, 50 + 100 * row);
            buttons.push((1 + 3 * row as u32 + col as u32, rect(x, y, x + 40, y + 40)));
        }
    }
    forward(&buttons)
}

#[test]
fn a_grid_links_each_button_to_its_neighbours_and_stops_at_the_edges() {
    let a = layout(&grid()).unwrap();
    assert_eq!(a.default, ButtonId(5));
    let expected = [
        links(None, Some(4), None, Some(2)),
        links(None, Some(5), Some(1), Some(3)),
        links(None, Some(6), Some(2), None),
        links(Some(1), Some(7), None, Some(5)),
        links(Some(2), Some(8), Some(4), Some(6)),
        links(Some(3), Some(9), Some(5), None),
        links(Some(4), None, None, Some(8)),
        links(Some(5), None, Some(7), Some(9)),
        links(Some(6), None, Some(8), None),
    ];
    for (i, l) in expected.iter().enumerate() {
        assert_eq!(a.links[&ButtonId(1 + i as u32)], *l, "button {}", i + 1);
    }
    assert!(a.is_strongly_connected());
}

#[test]
fn a_ragged_grid_prefers_the_button_straight_ahead_to_a_nearer_one_off_to_the_side() {
    // 2 is 60 to the right and 50 down from 1: inside the cone, but 3, 100 to the right
    // and level with 1, is cheaper.
    let s = forward(&[
        (1, rect(0, 100, 20, 120)),
        (2, rect(60, 150, 80, 170)),
        (3, rect(100, 100, 120, 120)),
    ]);
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 1, Direction::Right), Some(3));
    assert_eq!(link(&a, 2, Direction::Left), Some(1));
    assert!(a.is_strongly_connected());
}

#[test]
fn a_tie_in_cost_goes_to_the_lower_id() {
    // 2 and 3 are equally far right of 1, one above and one below.
    let s = forward(&[
        (1, rect(0, 100, 20, 120)),
        (3, rect(100, 80, 120, 100)),
        (2, rect(100, 120, 120, 140)),
    ]);
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 1, Direction::Right), Some(2));
}

#[test]
fn a_single_button_is_the_default_and_has_no_links() {
    let a = layout(&forward(&[(7, rect(10, 10, 50, 50))])).unwrap();
    assert_eq!(a.default, ButtonId(7));
    assert_eq!(a.links.len(), 1);
    assert_eq!(a.links[&ButtonId(7)], Links::default());
    assert!(a.is_strongly_connected());
}

#[test]
fn a_scene_without_buttons_is_an_error() {
    assert_eq!(
        layout(&forward(&[])),
        Err(LayoutError::NoButtons(SceneId(1)))
    );
}

#[test]
fn a_myst_like_card_turns_left_and_right_through_the_forward_button() {
    let s = scene(
        1,
        &[
            (0, rect(0, 0, 100, 333), ButtonHint::Left),
            (1, rect(444, 0, 544, 333), ButtonHint::Right),
            (2, rect(200, 100, 344, 250), ButtonHint::Forward),
        ],
    );
    let a = layout(&s).unwrap();
    assert_eq!(a.default, ButtonId(2));
    assert_eq!(a.links[&ButtonId(0)], links(None, None, None, Some(2)));
    assert_eq!(a.links[&ButtonId(1)], links(None, None, Some(2), None));
    assert_eq!(a.links[&ButtonId(2)], links(None, None, Some(0), Some(1)));
}

#[test]
fn identical_buttons_are_joined_by_extra_links() {
    let r = rect(100, 100, 200, 200);
    let a = layout(&forward(&[(1, r), (2, r), (3, r)])).unwrap();
    assert!(a.is_strongly_connected());
    // Nothing lies in any direction, so only the fix-up links exist: the first free
    // direction of the lowest IDs.
    assert_eq!(a.default, ButtonId(1));
    assert_eq!(a.links[&ButtonId(1)], links(Some(2), Some(3), None, None));
    assert_eq!(a.links[&ButtonId(2)], links(Some(1), None, None, None));
    assert_eq!(a.links[&ButtonId(3)], links(Some(1), None, None, None));
}

#[test]
fn a_button_inside_another_is_reachable_both_ways() {
    // 2 fills the still; 1 sits in its lower right quarter.
    let s = forward(&[(1, rect(300, 200, 340, 240)), (2, rect(0, 0, 544, 333))]);
    let a = layout(&s).unwrap();
    assert_eq!(a.default, ButtonId(2));
    assert_eq!(link(&a, 2, Direction::Down), Some(1));
    assert_eq!(link(&a, 1, Direction::Up), Some(2));
    assert!(a.is_strongly_connected());
}

#[test]
fn degenerate_and_off_screen_buttons_are_laid_out_by_their_clamped_centres() {
    let s = forward(&[
        // Empty.
        (1, rect(100, 100, 100, 100)),
        // Inside out.
        (2, rect(300, 200, 250, 150)),
        // Everywhere: clamped to the whole still.
        (3, rect(-32000, -32000, 32000, 32000)),
        // Wholly off the right edge: clamped to a line on it.
        (4, rect(600, 150, 700, 180)),
        // Wholly above the still: clamped to a point on the top edge.
        (5, rect(20, -50, 40, -10)),
    ]);
    let a = layout(&s).unwrap();
    assert_eq!(a.default, ButtonId(3));
    assert!(a.is_strongly_connected());
    assert_eq!(link(&a, 3, Direction::Right), Some(4));
    assert_eq!(link(&a, 1, Direction::Up), Some(5));
    assert_eq!(link(&a, 4, Direction::Left), Some(3));
}

#[test]
fn the_default_is_the_forward_button_nearest_the_centre() {
    let s = scene(
        1,
        &[
            (0, rect(250, 150, 290, 180), ButtonHint::Use),
            (1, rect(0, 0, 40, 40), ButtonHint::Forward),
            (2, rect(400, 100, 440, 140), ButtonHint::Forward),
        ],
    );
    assert_eq!(layout(&s).unwrap().default, ButtonId(2));
}

#[test]
fn without_a_forward_button_the_default_is_the_button_nearest_the_centre() {
    let s = scene(
        1,
        &[
            (0, rect(0, 0, 40, 40), ButtonHint::Left),
            (1, rect(250, 150, 290, 180), ButtonHint::Other),
            (2, rect(500, 0, 544, 40), ButtonHint::Right),
        ],
    );
    assert_eq!(layout(&s).unwrap().default, ButtonId(1));
}

#[test]
fn equally_central_defaults_go_to_the_lower_id() {
    let s = forward(&[(4, rect(200, 100, 240, 140)), (3, rect(304, 193, 344, 233))]);
    assert_eq!(layout(&s).unwrap().default, ButtonId(3));
}

#[test]
fn layout_is_the_same_every_time() {
    let s = grid();
    assert_eq!(layout(&s).unwrap(), layout(&s).unwrap());
}

#[test]
fn overrides_set_the_default_and_single_links_and_keep_the_rest() {
    let o = SceneOverrides {
        default: Some(ButtonId(1)),
        links: [(ButtonId(5), links(None, None, Some(7), None))].into(),
    };
    let a = layout_with(&grid(), &o).unwrap();
    assert_eq!(a.default, ButtonId(1));
    assert_eq!(
        a.links[&ButtonId(5)],
        links(Some(2), Some(8), Some(7), Some(6))
    );
    assert_eq!(a.links[&ButtonId(1)], links(None, Some(4), None, Some(2)));
    assert!(a.is_strongly_connected());
}

#[test]
fn overridden_links_are_kept_and_the_rest_joined_around_them() {
    // Both buttons sit on the same spot; 1 is pointed at itself upwards, so the
    // fix-up uses its next free direction.
    let r = rect(100, 100, 200, 200);
    let o = SceneOverrides {
        default: None,
        links: [(ButtonId(1), links(Some(1), None, None, None))].into(),
    };
    let a = layout_with(&forward(&[(1, r), (2, r)]), &o).unwrap();
    assert_eq!(a.links[&ButtonId(1)], links(Some(1), Some(2), None, None));
    assert!(a.is_strongly_connected());
}

#[test]
fn overrides_that_leave_no_free_direction_are_an_error() {
    let r = rect(100, 100, 200, 200);
    let o = SceneOverrides {
        default: None,
        links: [(ButtonId(1), links(Some(1), Some(1), Some(1), Some(1)))].into(),
    };
    assert_eq!(
        layout_with(&forward(&[(1, r), (2, r)]), &o),
        Err(LayoutError::Disconnected(SceneId(1)))
    );
}

#[test]
fn overrides_naming_an_unknown_button_are_an_error() {
    let unknown = |o: SceneOverrides| layout_with(&grid(), &o);
    let error = Err(LayoutError::UnknownButton {
        scene: SceneId(1),
        button: ButtonId(10),
    });
    assert_eq!(
        unknown(SceneOverrides {
            default: Some(ButtonId(10)),
            links: Default::default(),
        }),
        error
    );
    assert_eq!(
        unknown(SceneOverrides {
            default: None,
            links: [(ButtonId(10), links(Some(1), None, None, None))].into(),
        }),
        error
    );
    assert_eq!(
        unknown(SceneOverrides {
            default: None,
            links: [(ButtonId(1), links(None, None, None, Some(10)))].into(),
        }),
        error
    );
}

fn disc() -> Disc {
    let mut second = grid();
    second.id = SceneId(2);
    Disc {
        scenes: vec![forward(&[(0, rect(0, 0, 10, 10))]), second],
        entry: SceneId(1),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

#[test]
fn a_disc_is_laid_out_scene_by_scene_with_its_overrides() {
    let o = AdjacencyOverrides::from_json(r#"{"scenes": {"2": {"default": 9}}}"#).unwrap();
    let all = layout_disc(&disc(), &o).unwrap();
    assert_eq!(
        all.keys().copied().collect::<Vec<_>>(),
        [SceneId(1), SceneId(2)]
    );
    assert_eq!(all[&SceneId(1)].default, ButtonId(0));
    assert_eq!(all[&SceneId(2)].default, ButtonId(9));
}

#[test]
fn overrides_naming_an_unknown_scene_are_an_error() {
    let o = AdjacencyOverrides::from_json(r#"{"scenes": {"3": {}}}"#).unwrap();
    assert_eq!(
        layout_disc(&disc(), &o),
        Err(LayoutError::UnknownScene(SceneId(3)))
    );
}

#[test]
fn the_documented_override_file_reads_as_documented() {
    let text = r#"{
  "scenes": {
    "4134": {
      "default": 2,
      "links": {
        "0": { "right": 2 },
        "2": { "left": 0, "up": 5 }
      }
    },
    "4135": {
      "default": 1
    }
  }
}
"#;
    let o = AdjacencyOverrides::from_json(text).unwrap();
    let a = &o.scenes[&SceneId(4134)];
    assert_eq!(a.default, Some(ButtonId(2)));
    assert_eq!(a.links[&ButtonId(0)], links(None, None, None, Some(2)));
    assert_eq!(a.links[&ButtonId(2)], links(Some(5), None, Some(0), None));
    let b = &o.scenes[&SceneId(4135)];
    assert_eq!(b.default, Some(ButtonId(1)));
    assert!(b.links.is_empty());
}

#[test]
fn an_override_file_with_unknown_fields_or_directions_is_rejected() {
    for text in [
        r#"{"scenes": {}, "version": 1}"#,
        r#"{"scenes": {"1": {"selected": 0}}}"#,
        r#"{"scenes": {"1": {"links": {"0": {"forward": 1}}}}}"#,
        r#"{"scenes": {"card": {}}}"#,
        r#"{}"#,
    ] {
        assert!(AdjacencyOverrides::from_json(text).is_err(), "{text}");
    }
}

/// A Myst-like card with a `use` button between the forward button and the turn-left
/// strip, and another between it and the turn-right strip.
fn a_card_with_buttons_by_the_turns() -> Scene {
    scene(
        1,
        &[
            (0, rect(0, 0, 60, 333), ButtonHint::Left),
            (1, rect(484, 0, 544, 333), ButtonHint::Right),
            (2, rect(200, 100, 344, 250), ButtonHint::Forward),
            (3, rect(90, 150, 130, 190), ButtonHint::Use),
            (4, rect(400, 140, 440, 180), ButtonHint::Other),
        ],
    )
}

#[test]
fn left_and_right_go_to_the_turns_past_nearer_buttons() {
    let a = layout(&a_card_with_buttons_by_the_turns()).unwrap();
    assert_eq!(a.default, ButtonId(2));
    assert_eq!(link(&a, 2, Direction::Left), Some(0));
    assert_eq!(link(&a, 2, Direction::Right), Some(1));
    // From the buttons by the turns too, in either direction.
    assert_eq!(link(&a, 3, Direction::Left), Some(0));
    assert_eq!(link(&a, 3, Direction::Right), Some(1));
    assert_eq!(link(&a, 4, Direction::Left), Some(0));
    assert_eq!(link(&a, 4, Direction::Right), Some(1));
    assert!(a.is_strongly_connected());
}

#[test]
fn keys_pressed_on_a_turn_go_to_the_nearest_button() {
    let a = layout(&a_card_with_buttons_by_the_turns()).unwrap();
    // Not across the card to the other turn.
    assert_eq!(link(&a, 0, Direction::Right), Some(3));
    assert_eq!(link(&a, 1, Direction::Left), Some(4));
    assert_eq!(link(&a, 0, Direction::Left), None);
    assert_eq!(link(&a, 1, Direction::Right), None);
}

#[test]
fn up_and_down_ignore_the_turns() {
    // The turn strip lies straight below 1 and is nearer than 2, which is in the cone.
    let s = scene(
        1,
        &[
            (0, rect(100, 250, 300, 333), ButtonHint::Left),
            (1, rect(180, 100, 220, 140), ButtonHint::Forward),
            (2, rect(140, 300, 180, 333), ButtonHint::Forward),
        ],
    );
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 1, Direction::Down), Some(0));
    let s = scene(
        1,
        &[
            (0, rect(100, 250, 300, 333), ButtonHint::Left),
            (1, rect(180, 100, 220, 140), ButtonHint::Forward),
            (2, rect(180, 200, 220, 240), ButtonHint::Forward),
        ],
    );
    assert_eq!(link(&layout(&s).unwrap(), 1, Direction::Down), Some(2));
}

#[test]
fn a_turn_outside_the_cone_is_still_one_press_away() {
    // The forward button is near the top left corner; the strip's centre is far below
    // it and only a little to the left, outside the cone.
    let s = scene(
        1,
        &[
            (0, rect(0, 0, 100, 333), ButtonHint::Left),
            (1, rect(60, 0, 140, 40), ButtonHint::Forward),
        ],
    );
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 1, Direction::Left), Some(0));
}

#[test]
fn a_turn_on_the_wrong_side_is_not_preferred() {
    // 1 lies left of the turn-left strip's centre, so Left from 1 is laid out as usual
    // and goes nowhere; Right goes back to the strip.
    let s = scene(
        1,
        &[
            (0, rect(0, 0, 200, 333), ButtonHint::Left),
            (1, rect(10, 150, 50, 190), ButtonHint::Forward),
        ],
    );
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 1, Direction::Left), None);
    assert_eq!(link(&a, 1, Direction::Right), Some(0));
    assert!(a.is_strongly_connected());
}

#[test]
fn of_several_turns_the_cheapest_is_chosen() {
    // Two turn-left buttons: 0 nearer but far off to the side, 1 level with 2.
    let s = scene(
        1,
        &[
            (0, rect(200, 0, 240, 40), ButtonHint::Left),
            (1, rect(0, 150, 40, 190), ButtonHint::Left),
            (2, rect(300, 150, 340, 190), ButtonHint::Forward),
        ],
    );
    let a = layout(&s).unwrap();
    assert_eq!(link(&a, 2, Direction::Left), Some(1));
}

#[test]
fn overridden_links_win_over_the_turns() {
    let overrides = SceneOverrides {
        default: None,
        links: [(ButtonId(2), links(None, None, Some(3), None))].into(),
    };
    let a = layout_with(&a_card_with_buttons_by_the_turns(), &overrides).unwrap();
    assert_eq!(link(&a, 2, Direction::Left), Some(3));
    assert_eq!(link(&a, 2, Direction::Right), Some(1));
}
