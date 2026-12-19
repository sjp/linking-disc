//! State in the IR's JSON form: every new type round-trips, has a fixed text, and
//! rejects unknown fields; a stateless disc's JSON is unchanged.

use ld_ir::{
    Action, AtEnd, Book, BookPage, Button, ButtonHint, ButtonId, Checkpoints, Comparison,
    Condition, ContentHash, Disc, Effect, Kept, Life, MediaKind, MediaRef, Page, Pages, Place,
    Problem, Region, Restore, Scene, SceneId, SourceRect, SourceSize, Variable, VariableId,
    Variant,
};
use serde_json::{Value, json};

fn still(n: u8) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind: MediaKind::Still,
    }
}

const LEVER: VariableId = VariableId(1);
const DIAL: VariableId = VariableId(2);

/// One scene with a lever and a dial: the lever's button is shown while it is down,
/// the door only once it is up, and the still changes with both.
fn lever_room() -> Disc {
    let rect = SourceRect {
        left: 0,
        top: 0,
        right: 100,
        bottom: 100,
    };
    Disc {
        scenes: vec![Scene {
            id: SceneId(5),
            still: still(1),
            variants: vec![
                Variant {
                    when: Condition::And(vec![
                        Condition::equals(LEVER, 1),
                        Condition::Compare {
                            variable: DIAL,
                            op: Comparison::Ge,
                            value: 5,
                        },
                    ]),
                    still: still(2),
                    motion: None,
                    cue: None,
                    sound: None,
                },
                Variant {
                    when: Condition::Or(vec![
                        Condition::Not(Box::new(Condition::equals(LEVER, 0))),
                        Condition::AnyBits {
                            variable: DIAL,
                            mask: 0b1000,
                        },
                    ]),
                    still: still(3),
                    motion: None,
                    cue: None,
                    sound: None,
                },
            ],
            on_enter: vec![Effect::Set {
                variable: DIAL,
                value: 0,
            }],
            buttons: vec![
                Button {
                    id: ButtonId(0),
                    rect,
                    action: Action {
                        effects: vec![Effect::Toggle { variable: LEVER }],
                        go_to: None,
                        clips: Vec::new(),
                    },
                    hint: ButtonHint::Use,
                    when: Some(Condition::equals(LEVER, 0)),
                },
                Button {
                    id: ButtonId(1),
                    rect,
                    action: Action {
                        effects: vec![
                            Effect::Add {
                                variable: DIAL,
                                amount: 1,
                                at_end: AtEnd::Wrap,
                            },
                            Effect::Subtract {
                                variable: DIAL,
                                amount: 2,
                                at_end: AtEnd::Clamp,
                            },
                        ],
                        go_to: Some(SceneId(5)),
                        clips: Vec::new(),
                    },
                    hint: ButtonHint::Other,
                    when: None,
                },
                Button {
                    id: ButtonId(2),
                    rect,
                    action: Action::go_to(SceneId(5)),
                    hint: ButtonHint::Forward,
                    when: Some(Condition::equals(LEVER, 1)),
                },
            ],
            source_size: SourceSize {
                width: 544,
                height: 333,
            },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }],
        entry: SceneId(5),
        variables: vec![
            Variable {
                id: LEVER,
                values: 2,
                initial: 0,
                life: Life::Progress,
            },
            Variable {
                id: DIAL,
                values: 10,
                initial: 3,
                life: Life::Local(vec![SceneId(5)]),
            },
        ],
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

fn json_of(disc: &Disc) -> Value {
    serde_json::from_str(&disc.to_json()).unwrap()
}

#[test]
fn stateful_disc_round_trips_and_is_valid() {
    let disc = lever_room();
    assert_eq!(disc.validate(), Ok(()));
    let text = disc.to_json();
    let back = Disc::from_json(&text).unwrap();
    assert_eq!(back, disc);
    assert_eq!(back.to_json(), text);
}

#[test]
fn variables_and_lives_as_json() {
    let value = json_of(&lever_room());
    assert_eq!(
        value["variables"],
        json!([
            {"id": 1, "values": 2, "initial": 0, "life": "progress"},
            {"id": 2, "values": 10, "initial": 3, "life": {"local": [5]}},
        ])
    );
    let game: Life = serde_json::from_value(json!("game")).unwrap();
    assert_eq!(game, Life::Game);
}

#[test]
fn conditions_and_variants_as_json() {
    let value = json_of(&lever_room());
    assert_eq!(
        value["scenes"][0]["variants"],
        json!([
            {
                "when": {"and": [
                    {"compare": {"variable": 1, "op": "eq", "value": 1}},
                    {"compare": {"variable": 2, "op": "ge", "value": 5}},
                ]},
                "still": {"hash": "02".repeat(32), "kind": "still"},
            },
            {
                "when": {"or": [
                    {"not": {"compare": {"variable": 1, "op": "eq", "value": 0}}},
                    {"any_bits": {"variable": 2, "mask": 8}},
                ]},
                "still": {"hash": "03".repeat(32), "kind": "still"},
            },
        ])
    );
    for (op, name) in [
        (Comparison::Eq, "eq"),
        (Comparison::Ne, "ne"),
        (Comparison::Lt, "lt"),
        (Comparison::Le, "le"),
        (Comparison::Gt, "gt"),
        (Comparison::Ge, "ge"),
    ] {
        assert_eq!(serde_json::to_value(op).unwrap(), json!(name));
    }
}

#[test]
fn effects_and_actions_as_json() {
    let value = json_of(&lever_room());
    let scene = &value["scenes"][0];
    assert_eq!(
        scene["on_enter"],
        json!([{"set": {"variable": 2, "value": 0}}])
    );
    assert_eq!(
        scene["buttons"][0]["action"],
        json!({"effects": [{"toggle": {"variable": 1}}]})
    );
    assert_eq!(
        scene["buttons"][0]["when"],
        json!({"compare": {"variable": 1, "op": "eq", "value": 0}})
    );
    assert_eq!(
        scene["buttons"][1]["action"],
        json!({
            "effects": [
                {"add": {"variable": 2, "amount": 1, "at_end": "wrap"}},
                {"subtract": {"variable": 2, "amount": 2, "at_end": "clamp"}},
            ],
            "go_to": 5,
        })
    );
    assert!(scene["buttons"][1].get("when").is_none());
    assert_eq!(scene["buttons"][2]["action"], json!({"go_to": 5}));
}

#[test]
fn stateless_disc_writes_no_state_fields() {
    let mut disc = lever_room();
    disc.variables.clear();
    let scene = &mut disc.scenes[0];
    scene.variants.clear();
    scene.on_enter.clear();
    for button in &mut scene.buttons {
        button.when = None;
        button.action = Action::go_to(SceneId(5));
    }
    let value = json_of(&disc);
    assert!(value.get("variables").is_none());
    let scene = value["scenes"][0].as_object().unwrap();
    let keys: Vec<&str> = scene.keys().map(String::as_str).collect();
    assert_eq!(keys, ["buttons", "id", "source_size", "still"]);
    let button = scene["buttons"][0].as_object().unwrap();
    let keys: Vec<&str> = button.keys().map(String::as_str).collect();
    assert_eq!(keys, ["action", "hint", "id", "rect"]);
    assert!(disc.is_stateless());
    assert!(!lever_room().is_stateless());
}

#[test]
fn new_types_reject_unknown_fields() {
    let text = lever_room().to_json();
    for (from, to) in [
        (r#""life": "progress""#, r#""life": "progress", "extra": 0"#),
        (r#""op": "eq""#, r#""op": "eq", "extra": 0"#),
        (r#""mask": 8"#, r#""mask": 8, "extra": 0"#),
        (r#""at_end": "wrap""#, r#""at_end": "wrap", "extra": 0"#),
        (r#""go_to": 5"#, r#""go_to": 5, "extra": 0"#),
        (r#""life": "progress""#, r#""life": "forever""#),
        (r#""op": "eq""#, r#""op": "equals""#),
        (r#""toggle""#, r#""flip""#),
    ] {
        let compact: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let changed = compact.replacen(from, to, 1);
        assert_ne!(changed, compact, "{from} is in the text");
        assert!(Disc::from_json(&changed).is_err(), "{to} is rejected");
    }
}

#[test]
fn state_picks_the_still_and_buttons() {
    let disc = lever_room();
    let scene = &disc.scenes[0];
    let state = |lever: u16, dial: u16| move |v: VariableId| if v == LEVER { lever } else { dial };
    assert_eq!(scene.still_in(&state(0, 0)), still(1));
    assert_eq!(scene.still_in(&state(1, 5)), still(2));
    assert_eq!(scene.still_in(&state(1, 4)), still(3));
    assert_eq!(scene.still_in(&state(0, 8)), still(3));
    let shown = |lever, dial| -> Vec<u32> {
        let value = state(lever, dial);
        let buttons = scene.buttons.iter().filter(|b| b.shown_in(&value));
        buttons.map(|b| b.id.0).collect()
    };
    assert_eq!(shown(0, 0), [0, 1]);
    assert_eq!(shown(1, 0), [1, 2]);
}

fn with_checkpoints(kept: Vec<Kept>, restore: Vec<Restore>) -> Disc {
    let mut disc = lever_room();
    disc.variables.push(Variable {
        id: PAGES,
        values: 8,
        initial: 0,
        life: Life::Progress,
    });
    disc.checkpoints = Some(Checkpoints {
        scenes: vec![SceneId(5)],
        kept,
        restore,
        regions: Vec::new(),
    });
    disc
}

const PAGES: VariableId = VariableId(3);

#[test]
fn checkpoints_round_trip_and_are_valid() {
    let disc = with_checkpoints(
        vec![Kept {
            variable: PAGES,
            low: 0,
            width: 2,
        }],
        vec![Restore {
            when: Condition::equals(PAGES, 3),
            effect: Effect::Add {
                variable: PAGES,
                amount: 4,
                at_end: AtEnd::Clamp,
            },
        }],
    );
    assert_eq!(disc.validate(), Ok(()));
    let text = disc.to_json();
    assert_eq!(Disc::from_json(&text).unwrap(), disc);
    let value = json_of(&disc);
    assert_eq!(
        value["checkpoints"],
        json!({
            "kept": [{ "low": 0, "variable": 3, "width": 2 }],
            "restore": [{
                "effect": { "add": { "amount": 4, "at_end": "clamp", "variable": 3 } },
                "when": { "compare": { "op": "eq", "value": 3, "variable": 3 } },
            }],
            "scenes": [5],
        })
    );
    // Without kept bits or rules, only the scenes are written.
    let plain = with_checkpoints(Vec::new(), Vec::new());
    assert_eq!(json_of(&plain)["checkpoints"], json!({ "scenes": [5] }));
    assert!(json_of(&lever_room()).get("checkpoints").is_none());
}

#[test]
fn bad_checkpoints_are_reported() {
    let mut disc = with_checkpoints(
        vec![
            Kept {
                variable: DIAL,
                low: 0,
                width: 1,
            },
            Kept {
                variable: PAGES,
                low: 2,
                width: 2,
            },
            Kept {
                variable: PAGES,
                low: 0,
                width: 0,
            },
        ],
        vec![Restore {
            when: Condition::equals(PAGES, 9),
            effect: Effect::Set {
                variable: DIAL,
                value: 1,
            },
        }],
    );
    disc.checkpoints
        .as_mut()
        .unwrap()
        .scenes
        .extend([SceneId(5), SceneId(6)]);
    let place = Place::Restore(0);
    assert_eq!(
        disc.validate().unwrap_err().0,
        [
            Problem::DuplicateCheckpointScene(SceneId(5)),
            Problem::UnknownCheckpointScene(SceneId(6)),
            Problem::KeptNotProgress(DIAL),
            Problem::KeptOutOfRange {
                variable: PAGES,
                low: 2,
                width: 2,
                values: 8,
            },
            Problem::DuplicateKept(PAGES),
            Problem::KeptOutOfRange {
                variable: PAGES,
                low: 0,
                width: 0,
                values: 8,
            },
            Problem::ValueOutOfRange {
                place,
                variable: PAGES,
                value: 9,
                values: 8,
            },
            Problem::RestoreLocal {
                place,
                variable: DIAL,
            },
        ]
    );
    disc.checkpoints = with_checkpoints(Vec::new(), Vec::new()).checkpoints;
    disc.checkpoints.as_mut().unwrap().regions = vec![
        Region {
            checkpoint: SceneId(5),
            scenes: vec![SceneId(5), SceneId(7)],
        },
        Region {
            checkpoint: SceneId(6),
            scenes: vec![SceneId(5)],
        },
    ];
    assert_eq!(
        disc.validate().unwrap_err().0,
        [
            Problem::UnknownRegionScene(SceneId(7)),
            Problem::RegionNotCheckpoint(SceneId(6)),
            Problem::DuplicateRegionScene(SceneId(5)),
        ]
    );
    disc.checkpoints.as_mut().unwrap().scenes.clear();
    assert!(
        disc.validate()
            .unwrap_err()
            .0
            .contains(&Problem::NoCheckpointScenes)
    );
}

/// The lever room with the dial as the page carried and the pages as a book.
fn with_pages(pages: Vec<(u16, &str)>, book: Vec<(u16, &str)>) -> Disc {
    let mut disc = with_checkpoints(Vec::new(), Vec::new());
    disc.pages = Some(Pages {
        carried: DIAL,
        pages: pages
            .into_iter()
            .map(|(value, name)| Page {
                value,
                name: name.to_owned(),
            })
            .collect(),
        books: vec![Book {
            name: "Book".to_owned(),
            variable: PAGES,
            pages: book
                .into_iter()
                .map(|(mask, name)| BookPage {
                    mask,
                    name: name.to_owned(),
                })
                .collect(),
        }],
    });
    disc
}

#[test]
fn pages_round_trip_and_are_valid() {
    let disc = with_pages(
        vec![(1, "First"), (9, "Last")],
        vec![(1, "One"), (4, "Three")],
    );
    assert_eq!(disc.validate(), Ok(()));
    assert_eq!(Disc::from_json(&disc.to_json()).unwrap(), disc);
    assert_eq!(
        json_of(&disc)["pages"],
        json!({
            "books": [{
                "name": "Book",
                "pages": [{ "mask": 1, "name": "One" }, { "mask": 4, "name": "Three" }],
                "variable": 3,
            }],
            "carried": 2,
            "pages": [{ "name": "First", "value": 1 }, { "name": "Last", "value": 9 }],
        })
    );
    assert!(json_of(&lever_room()).get("pages").is_none());
    assert_eq!(SceneId::pages(0).to_string(), "the pages screen 0");
}

#[test]
fn bad_pages_are_reported() {
    let disc = with_pages(
        vec![
            (0, "None"),
            (10, "Past the end"),
            (3, "Three"),
            (3, "Again"),
        ],
        vec![
            (3, "Two bits"),
            (8, "Past the end"),
            (2, "Two"),
            (2, "Again"),
        ],
    );
    let (carried, book) = (DIAL, PAGES);
    assert_eq!(
        disc.validate().unwrap_err().0,
        [
            Problem::BadPageValue {
                variable: carried,
                value: 0
            },
            Problem::BadPageValue {
                variable: carried,
                value: 10
            },
            Problem::BadPageValue {
                variable: carried,
                value: 3
            },
            Problem::BadPageMask {
                variable: book,
                mask: 3
            },
            Problem::BadPageMask {
                variable: book,
                mask: 8
            },
            Problem::BadPageMask {
                variable: book,
                mask: 2
            },
        ]
    );
    let mut disc = with_pages(vec![(1, "One")], Vec::new());
    let pages = disc.pages.as_mut().unwrap();
    pages.carried = VariableId(9);
    pages.books[0].variable = VariableId(8);
    let book = pages.books[0].clone();
    pages
        .books
        .extend(std::iter::repeat_n(book, SceneId::PAGE_SCREENS - 1));
    let problems = disc.validate().unwrap_err().0;
    assert_eq!(
        problems[..4],
        [
            Problem::UnknownPagesVariable(VariableId(9)),
            Problem::TooManyBooks(SceneId::PAGE_SCREENS),
            Problem::EmptyBook("Book".to_owned()),
            Problem::UnknownPagesVariable(VariableId(8)),
        ]
    );
}
