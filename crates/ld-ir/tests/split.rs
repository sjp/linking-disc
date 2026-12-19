//! Splitting a scene into hidden copies: each copy shows only its range's stills, every
//! way in goes to the copy of the value it arrives with, and play is the same as with
//! the scene whole.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, COPY_BUTTON_STEP, Checkpoints, Comparison,
    Condition, ContentHash, Disc, Effect, Life, MediaKind, MediaRef, Region, Scene, SceneId,
    SourceRect, SourceSize, Split, SplitError, Variable, VariableId, Variant,
};

const V: VariableId = VariableId(1);
const W: VariableId = VariableId(2);
const HALL: SceneId = SceneId(1);
const DIAL: SceneId = SceneId(10);
const SIDE: SceneId = SceneId(20);
const BRANCH: SceneId = SceneId(30);
const COPIES: [SceneId; 2] = [SceneId(1000), SceneId(1001)];

fn still(n: u8) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind: MediaKind::Still,
    }
}

fn button(
    id: u32,
    effects: Vec<Effect>,
    go_to: Option<SceneId>,
    when: Option<Condition>,
) -> Button {
    let x = i32::try_from(id).expect("small") * 10;
    Button {
        id: ButtonId(id),
        rect: SourceRect {
            left: x,
            top: 0,
            right: x + 10,
            bottom: 10,
        },
        action: Action {
            effects,
            go_to,
            clips: Vec::new(),
        },
        hint: ButtonHint::Use,
        when,
    }
}

fn compare(variable: VariableId, op: Comparison, value: u16) -> Condition {
    Condition::Compare {
        variable,
        op,
        value,
    }
}

fn scene(id: SceneId, buttons: Vec<Button>) -> Scene {
    Scene {
        id,
        still: still(200),
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons,
        source_size: SourceSize {
            width: 100,
            height: 10,
        },
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// A hall leading to a dial of ten values, one still per value, whose buttons step it,
/// jump it round, flip a flag local to the dial, go back in again (which clears the
/// flag) or, past 7 with the flag, go on to a branch; a side room adds 2 on the way in.
fn disc() -> Disc {
    let add = |amount, at_end| Effect::Add {
        variable: V,
        amount,
        at_end,
    };
    let mut dial = scene(
        DIAL,
        vec![
            button(
                0,
                vec![add(1, AtEnd::Clamp)],
                None,
                Some(compare(V, Comparison::Ne, 9)),
            ),
            button(
                1,
                vec![Effect::Subtract {
                    variable: V,
                    amount: 1,
                    at_end: AtEnd::Clamp,
                }],
                None,
                Some(compare(V, Comparison::Ne, 0)),
            ),
            button(2, vec![add(3, AtEnd::Wrap)], None, None),
            button(3, vec![Effect::Toggle { variable: W }], None, None),
            button(4, Vec::new(), Some(HALL), None),
            button(
                5,
                Vec::new(),
                Some(DIAL),
                Some(compare(W, Comparison::Eq, 1)),
            ),
            button(
                6,
                Vec::new(),
                Some(BRANCH),
                Some(Condition::And(vec![
                    compare(V, Comparison::Ge, 7),
                    compare(W, Comparison::Eq, 1),
                ])),
            ),
        ],
    );
    dial.still = still(0);
    dial.variants = (1..10)
        .map(|u| Variant {
            when: compare(V, Comparison::Eq, u),
            still: still(u8::try_from(u).expect("small")),
            motion: None,
            cue: None,
            sound: None,
        })
        .collect();
    dial.on_enter = vec![Effect::Set {
        variable: W,
        value: 0,
    }];
    let mut disc = Disc {
        scenes: vec![
            scene(
                HALL,
                vec![
                    button(0, Vec::new(), Some(DIAL), None),
                    button(
                        1,
                        vec![Effect::Set {
                            variable: V,
                            value: 8,
                        }],
                        Some(DIAL),
                        None,
                    ),
                    button(2, Vec::new(), Some(SIDE), None),
                ],
            ),
            dial,
            scene(
                SIDE,
                vec![
                    button(0, Vec::new(), Some(HALL), None),
                    button(1, vec![add(2, AtEnd::Clamp)], Some(DIAL), None),
                ],
            ),
            scene(BRANCH, vec![button(0, Vec::new(), Some(DIAL), None)]),
        ],
        entry: HALL,
        variables: vec![
            Variable {
                id: V,
                values: 10,
                initial: 0,
                life: Life::Game,
            },
            Variable {
                id: W,
                values: 2,
                initial: 0,
                life: Life::Local(vec![DIAL]),
            },
        ],
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    disc.sort_by_id();
    disc
}

fn split() -> Split {
    Split {
        scene: DIAL,
        variable: V,
        starts: vec![4, 7],
        copies: COPIES.to_vec(),
    }
}

/// Where play is: the scene and every variable's value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Play {
    scene: SceneId,
    values: BTreeMap<VariableId, u16>,
}

/// Goes to `to` from `from`, as the IR's rules say: local variables entered from
/// outside their scenes reset, then the scene's `on_enter` effects apply.
fn enter(disc: &Disc, play: &mut Play, from: Option<SceneId>, to: SceneId) {
    for v in &disc.variables {
        if let Life::Local(list) = &v.life
            && list.contains(&to)
            && from.is_none_or(|f| !list.contains(&f))
        {
            play.values.insert(v.id, v.initial);
        }
    }
    let scene = disc.scene(to).expect("a scene");
    for e in &scene.on_enter {
        apply(disc, play, e);
    }
    play.scene = to;
}

fn apply(disc: &Disc, play: &mut Play, e: &Effect) {
    let values = disc.variable(e.variable()).expect("a variable").values;
    let v = play.values[&e.variable()];
    play.values.insert(e.variable(), e.apply(v, values));
}

fn start(disc: &Disc) -> Play {
    let mut play = Play {
        scene: disc.entry,
        values: disc.variables.iter().map(|v| (v.id, v.initial)).collect(),
    };
    enter(disc, &mut play, None, disc.entry);
    play
}

/// What the player sees: the scene, its still, and the
/// buttons shown, each by the ID of the button it is a part of.
fn seen(disc: &Disc, play: &Play) -> (SceneId, MediaRef, Vec<u32>) {
    let scene = disc.scene(play.scene).expect("a scene");
    let value = |v: VariableId| play.values[&v];
    let mut shown: Vec<u32> = scene
        .buttons
        .iter()
        .filter(|b| b.shown_in(&value))
        .map(|b| b.id.0 % COPY_BUTTON_STEP)
        .collect();
    shown.sort_unstable();
    (play.scene, scene.still_in(&value), shown)
}

/// Presses the button shown that is, or is a part of, button `id`.
fn press(disc: &Disc, play: &Play, id: u32) -> Play {
    let scene = disc.scene(play.scene).expect("a scene");
    let value = |v: VariableId| play.values[&v];
    let shown: Vec<&Button> = scene
        .buttons
        .iter()
        .filter(|b| b.shown_in(&value) && b.id.0 % COPY_BUTTON_STEP == id)
        .collect();
    assert_eq!(shown.len(), 1, "one part of {id} is shown in {play:?}");
    let mut next = play.clone();
    for e in &shown[0].action.effects {
        apply(disc, &mut next, e);
    }
    if let Some(to) = shown[0].action.go_to {
        enter(disc, &mut next, Some(play.scene), to);
    }
    next
}

/// Plays both discs side by side from the start, pressing every button shown in every
/// state reached, and checks that they always show the same and keep the same state;
/// `copies` are the dial's copies. Gives the number of states reached.
fn same_play(whole: &Disc, split: &Disc, copies: &[SceneId]) -> usize {
    let first = (start(whole), start(split));
    let mut seen_states = BTreeSet::from([first.clone()]);
    let mut queue = VecDeque::from([first]);
    while let Some((a, b)) = queue.pop_front() {
        let (sa, mut sb) = (seen(whole, &a), seen(split, &b));
        if copies.contains(&sb.0) {
            sb.0 = DIAL;
        }
        assert_eq!(sa, sb, "the same is shown in {a:?} and {b:?}");
        assert_eq!(a.values, b.values, "the state is the same");
        for &id in &sa.2 {
            let next = (press(whole, &a, id), press(split, &b, id));
            if seen_states.insert(next.clone()) {
                queue.push_back(next);
            }
        }
    }
    seen_states.len()
}

/// The stills a scene can show over every value of its variables, the values out of a
/// copy's range included.
fn stills(disc: &Disc, id: SceneId) -> BTreeSet<MediaRef> {
    let scene = disc.scene(id).expect("a scene");
    let mut out = BTreeSet::new();
    for v in 0..10 {
        for w in 0..2 {
            let value = |x: VariableId| if x == V { v } else { w };
            out.insert(scene.still_in(&value));
        }
    }
    out
}

#[test]
fn each_copy_shows_only_its_range() {
    let mut disc = disc();
    disc.split_scene(&split()).expect("splits");
    disc.validate().expect("the split disc is valid");
    let range = |r: std::ops::Range<u8>| r.map(still).collect::<BTreeSet<_>>();
    assert_eq!(stills(&disc, DIAL), range(0..4));
    assert_eq!(stills(&disc, COPIES[0]), range(4..7));
    assert_eq!(stills(&disc, COPIES[1]), range(7..10));
    for id in [DIAL, COPIES[0], COPIES[1]] {
        assert!(disc.scene(id).expect("a copy").on_enter.is_empty());
    }
    let w = disc.variable(W).expect("w");
    assert_eq!(w.life, Life::Local(vec![DIAL, COPIES[0], COPIES[1]]));
}

#[test]
fn every_way_in_goes_to_the_copy_of_its_value() {
    let mut whole = disc();
    whole.split_scene(&split()).expect("splits");
    let hall = whole.scene(HALL).expect("hall");
    let ways: Vec<(u32, Option<SceneId>)> = hall
        .buttons
        .iter()
        .map(|b| (b.id.0, b.action.go_to))
        .collect();
    // The plain way in, once per copy; the one that sets 8, to the last copy only.
    assert_eq!(
        ways,
        [
            (0, Some(DIAL)),
            (1, Some(COPIES[1])),
            (2, Some(SIDE)),
            (COPY_BUTTON_STEP * 2, Some(COPIES[0])),
            (COPY_BUTTON_STEP * 3, Some(COPIES[1])),
        ]
    );
    for v in 0..10 {
        let value = |x: VariableId| if x == V { v } else { 0 };
        let shown: Vec<SceneId> = hall
            .buttons
            .iter()
            .filter(|b| b.id.0 % COPY_BUTTON_STEP == 0 && b.shown_in(&value))
            .filter_map(|b| b.action.go_to)
            .collect();
        let want = match v {
            0..4 => DIAL,
            4..7 => COPIES[0],
            _ => COPIES[1],
        };
        assert_eq!(shown, [want], "the way in with {v}");
    }
}

#[test]
fn play_is_the_same_as_with_the_scene_whole() {
    let whole = disc();
    let mut split_disc = disc();
    split_disc.split_scene(&split()).expect("splits");
    let states = same_play(&whole, &split_disc, &COPIES);
    // Every value of the dial, with the flag either way, is reached.
    assert!(states > 40, "{states} states");
    // Split in one place more, and at every value.
    for starts in [vec![5], (1..10).collect::<Vec<u16>>()] {
        let mut more = disc();
        let copies: Vec<SceneId> = (0..starts.len())
            .map(|k| SceneId(2000 + u32::try_from(k).expect("small")))
            .collect();
        more.split_scene(&Split {
            scene: DIAL,
            variable: V,
            starts,
            copies: copies.clone(),
        })
        .expect("splits");
        more.validate().expect("valid");
        same_play(&whole, &more, &copies);
    }
}

#[test]
fn a_scene_play_starts_in_or_a_code_loads_is_not_split() {
    let mut disc_entry = disc();
    disc_entry.entry = DIAL;
    assert_eq!(
        disc_entry.split_scene(&split()),
        Err(SplitError::Entry(DIAL))
    );
    let mut with_code = disc();
    with_code.checkpoints = Some(Checkpoints {
        scenes: vec![DIAL],
        kept: Vec::new(),
        restore: Vec::new(),
        regions: Vec::new(),
    });
    assert_eq!(
        with_code.split_scene(&split()),
        Err(SplitError::Checkpoint(DIAL))
    );
}

#[test]
fn regions_list_every_copy() {
    let mut disc = disc();
    disc.checkpoints = Some(Checkpoints {
        scenes: vec![HALL],
        kept: Vec::new(),
        restore: Vec::new(),
        regions: vec![Region {
            checkpoint: HALL,
            scenes: vec![HALL, DIAL],
        }],
    });
    disc.split_scene(&split()).expect("splits");
    let regions = &disc.checkpoints.as_ref().expect("checkpoints").regions;
    assert_eq!(regions[0].scenes, [HALL, DIAL, COPIES[0], COPIES[1]]);
}

#[test]
fn on_enter_effects_that_a_reset_would_undo_stop_the_split() {
    let mut disc = disc();
    let dial = disc.scenes.iter_mut().find(|s| s.id == DIAL).expect("dial");
    dial.on_enter = vec![Effect::Toggle { variable: W }];
    assert_eq!(
        disc.split_scene(&split()),
        Err(SplitError::EnterAfterReset {
            scene: DIAL,
            from: HALL,
            variable: W,
        })
    );
}

#[test]
fn bad_ranges_and_taken_ids_are_refused() {
    for (starts, copies) in [
        (vec![], vec![]),
        (vec![0], vec![COPIES[0]]),
        (vec![10], vec![COPIES[0]]),
        (vec![5, 5], COPIES.to_vec()),
        (vec![5], COPIES.to_vec()),
    ] {
        let mut d = disc();
        let s = Split {
            scene: DIAL,
            variable: V,
            starts,
            copies,
        };
        assert_eq!(d.split_scene(&s), Err(SplitError::Ranges(DIAL)));
    }
    let mut d = disc();
    let s = Split {
        copies: vec![SIDE, COPIES[1]],
        ..split()
    };
    assert_eq!(d.split_scene(&s), Err(SplitError::Taken(SIDE)));
    let mut d = disc();
    assert_eq!(
        d.split_scene(&Split {
            scene: SceneId(99),
            ..split()
        }),
        Err(SplitError::NoScene(SceneId(99)))
    );
}
