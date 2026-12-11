//! Synthetic card scripts and hotspot payloads through the script decoder.

use ld_mohawk::{
    Action, CardChange, CardTarget, HotspotList, Opcode, Script, ScriptEntry, ScriptError,
    ScriptKind, Transition,
};
use ld_testkit::hotspot::{SwitchPayload, path, script};
use ld_testkit::{CardScriptBuilder, HotspotListBuilder};

/// Every named opcode, with its code and arguments typical of the known disc.
const KNOWN: [(u16, Opcode, u16, &[u16]); 35] = [
    (0, Opcode::ToggleVariable, 3, &[]),
    (1, Opcode::SetVariable, 105, &[1]),
    (2, Opcode::ChooseCard, 2, &[3353]),
    (3, Opcode::TakePage, 102, &[801]),
    (4, Opcode::Redraw, 0, &[]),
    (6, Opcode::GoToDestination, 0, &[]),
    (7, Opcode::GoToDestinationRight, 0, &[]),
    (8, Opcode::GoToDestinationLeft, 0, &[]),
    (12, Opcode::ChooseCardRight, 5, &[1244]),
    (13, Opcode::ChooseCardLeft, 5, &[1244]),
    (16, Opcode::ChangeCardDirect, 0, &[3247, 0]),
    (17, Opcode::ZoomIn, 0, &[4396, 4]),
    (18, Opcode::ZoomOut, 0, &[5]),
    (19, Opcode::EnableHotspots, 0, &[2, 0, 1]),
    (20, Opcode::DisableHotspots, 0, &[1, 0xFFFF]),
    (22, Opcode::GoToDestinationAhead, 0, &[]),
    (23, Opcode::ToggleHotspots, 0, &[1, 0]),
    (24, Opcode::PlaySound, 0, &[4030]),
    (26, Opcode::StopSound, 0, &[]),
    (27, Opcode::PlaySoundAndWait, 0, &[5097]),
    (28, Opcode::CopyToScreen, 0, &[0, 0, 544, 333]),
    (29, Opcode::DrawImage, 0, &[3231, 0, 0, 127, 220, 209, 85]),
    (30, Opcode::ChangeBackgroundSound, 0, &[4280, 49152]),
    (31, Opcode::PlaySoundForVariable, 30, &[0, 3494]),
    (34, Opcode::ChangeCard, 0, &[3005, 4]),
    (35, Opcode::DrawImageAndChangeCard, 0, &[4101, 4100, 6]),
    (36, Opcode::SetCursor, 0, &[900]),
    (37, Opcode::HideCursor, 0, &[]),
    (38, Opcode::ShowCursor, 0, &[]),
    (39, Opcode::Pause, 0, &[500]),
    (40, Opcode::ChangeStack, 0, &[2, 3555, 6396]),
    (
        41,
        Opcode::ChangeCardWithSound,
        0,
        &[3251, 4251, 5, 6, 140, 43, 404, 332, 1, 20],
    ),
    (43, Opcode::SaveCursor, 0, &[]),
    (44, Opcode::RestoreCursor, 0, &[]),
    (46, Opcode::WaitForSound, 0, &[]),
];

/// Little-endian bytes of the words.
fn bytes(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// A hotspot entry with no target or tail.
fn entry(opcode: Opcode, var: u16, args: &[u16]) -> ScriptEntry {
    ScriptEntry {
        target: None,
        opcode,
        var,
        args: args.to_vec(),
        tail: None,
    }
}

/// The action of the only hotspot of a list with one record of the kind and payload.
fn action(kind: u16, destination: u16, payload: &[u16]) -> Result<Action, ScriptError> {
    let data = HotspotListBuilder::new()
        .hotspot(kind, 2, [0, 0, 10, 10], destination, payload)
        .build();
    let list = HotspotList::parse(&data).unwrap();
    list.hotspots[0].action()
}

#[test]
fn opcodes_map_to_and_from_their_codes() {
    for (code, opcode, _, _) in KNOWN {
        assert_eq!(Opcode::from_code(code), opcode);
        assert_eq!(opcode.code(), code);
    }
    for code in [5, 9, 11, 14, 15, 21, 22, 25, 32, 33, 42, 45, 51, 99] {
        assert_eq!(Opcode::from_code(code), Opcode::Unknown(code));
        assert_eq!(Opcode::Unknown(code).code(), code);
    }
    for code in [100, 133, 201, 222, 300, 312, 0xFFFF] {
        assert_eq!(Opcode::from_code(code), Opcode::Handler(code));
        assert_eq!(Opcode::Handler(code).code(), code);
    }
}

#[test]
fn decodes_every_known_opcode_in_a_hotspot_script() {
    let entries: Vec<(u16, u16, &[u16])> = KNOWN
        .iter()
        .map(|&(c, _, var, args)| (c, var, args))
        .collect();
    let words = script(&entries);
    let decoded = Script::parse(&bytes(&words), ScriptKind::Hotspot).unwrap();
    let expected: Vec<ScriptEntry> = KNOWN
        .iter()
        .map(|&(_, op, var, args)| entry(op, var, args))
        .collect();
    assert_eq!(decoded.entries, expected);
    assert!(decoded.trailing.is_empty());

    let Action::Script(from_record) = action(5, 0, &words).unwrap() else {
        panic!("kind 5 is not a script");
    };
    assert_eq!(from_record, decoded);
}

#[test]
fn decodes_unknown_opcodes_and_handlers_without_error() {
    let words = script(&[
        (21, 0, &[0, 0, 544, 333, 0, 5]),
        (117, 0, &[2]),
        (51, 0, &[]),
    ]);
    let decoded = Script::parse(&bytes(&words), ScriptKind::Hotspot).unwrap();
    assert_eq!(
        decoded.entries,
        [
            entry(Opcode::Unknown(21), 0, &[0, 0, 544, 333, 0, 5]),
            entry(Opcode::Handler(117), 0, &[2]),
            entry(Opcode::Unknown(51), 0, &[]),
        ]
    );
}

#[test]
fn decodes_init_entries_with_a_target_word() {
    let data = CardScriptBuilder::new()
        .entry(0, 1, 105, &[0], None)
        .entry(6, 201, 0, &[6257], None)
        .build();
    let decoded = Script::parse_init(&data).unwrap();
    assert_eq!(
        decoded.entries,
        [
            ScriptEntry {
                target: Some(0),
                ..entry(Opcode::SetVariable, 105, &[0])
            },
            ScriptEntry {
                target: Some(6),
                ..entry(Opcode::Handler(201), 0, &[6257])
            },
        ]
    );
    assert!(decoded.trailing.is_empty());
}

#[test]
fn decodes_exit_entries_with_a_tail_word_and_keeps_trailing_words() {
    let data = CardScriptBuilder::new()
        .entry(0, 300, 100, &[], Some(2))
        .entry(0, 1, 309, &[0], Some(1))
        .trailing(&[0])
        .build();
    let decoded = Script::parse_exit(&data).unwrap();
    assert_eq!(
        decoded.entries,
        [
            ScriptEntry {
                target: Some(0),
                tail: Some(2),
                ..entry(Opcode::Handler(300), 100, &[])
            },
            ScriptEntry {
                target: Some(0),
                tail: Some(1),
                ..entry(Opcode::SetVariable, 309, &[0])
            },
        ]
    );
    assert_eq!(decoded.trailing, [0]);
}

#[test]
fn the_same_words_decode_differently_as_init_and_exit() {
    // As INIT: two entries, (0, 300, 0, []) and (1, 0, 100, []). As EXIT, the first
    // entry takes the 1 as its tail and the second runs out of words.
    let data = bytes(&[2, 0, 300, 0, 0, 1, 0, 100, 0]);
    let init = Script::parse_init(&data).unwrap();
    assert_eq!(init.entries.len(), 2);
    assert_eq!(init.entries[1].opcode, Opcode::ToggleVariable);
    assert!(matches!(
        Script::parse_exit(&data),
        Err(ScriptError::Truncated { .. })
    ));
}

#[test]
fn rejects_odd_and_truncated_scripts() {
    assert_eq!(
        Script::parse_init(&[1, 0, 0]),
        Err(ScriptError::OddLength(3))
    );
    assert_eq!(
        Script::parse_init(&[]),
        Err(ScriptError::Truncated {
            field: "script count",
            index: 0
        })
    );
    // The argument count says two, but only one argument follows.
    assert_eq!(
        Script::parse_init(&bytes(&[1, 0, 34, 0, 2, 3005])),
        Err(ScriptError::Truncated {
            field: "script entry",
            index: 6
        })
    );
}

#[test]
fn finds_card_changes() {
    let change = |target, transition| Some(CardChange { target, transition });
    let cases: [(u16, u16, &[u16], Option<CardChange>); 14] = [
        (6, 0, &[], change(CardTarget::Destination, None)),
        (22, 0, &[], change(CardTarget::Destination, None)),
        (
            7,
            0,
            &[],
            change(CardTarget::Destination, Some(Transition::TurnRight)),
        ),
        (
            8,
            0,
            &[],
            change(CardTarget::Destination, Some(Transition::TurnLeft)),
        ),
        (
            2,
            5,
            &[1244],
            change(
                CardTarget::DestinationOr {
                    variable: 5,
                    card: 1244,
                },
                None,
            ),
        ),
        (
            13,
            5,
            &[1244],
            change(
                CardTarget::DestinationOr {
                    variable: 5,
                    card: 1244,
                },
                Some(Transition::TurnLeft),
            ),
        ),
        (
            34,
            0,
            &[3005, 4],
            change(CardTarget::Card(3005), Some(Transition::Code(4))),
        ),
        (
            16,
            0,
            &[3247, 0],
            change(CardTarget::Card(3247), Some(Transition::Code(0))),
        ),
        (
            17,
            0,
            &[4396, 4],
            change(CardTarget::Card(4396), Some(Transition::Code(4))),
        ),
        (
            18,
            0,
            &[5],
            change(CardTarget::Remembered, Some(Transition::Code(5))),
        ),
        (
            35,
            0,
            &[4101, 4100, 6],
            change(CardTarget::Card(4100), Some(Transition::Code(6))),
        ),
        (
            41,
            0,
            &[3251, 4251, 5, 6, 140, 43, 404, 332, 1, 20],
            change(CardTarget::Card(3251), None),
        ),
        (34, 0, &[], None),
        (24, 0, &[4030], None),
    ];
    for (code, var, args, expected) in cases {
        let e = entry(Opcode::from_code(code), var, args);
        assert_eq!(e.card_change(), expected, "opcode {code}");
    }
    assert_eq!(
        entry(Opcode::ChangeStack, 0, &[2, 3555, 6396]).card_change(),
        None
    );
}

#[test]
fn decodes_plain_movie_and_hover_records() {
    assert_eq!(action(4, 4100, &[]), Ok(Action::None));
    assert_eq!(
        action(13, 26, &[181, 182]),
        Ok(Action::Words(vec![181, 182]))
    );

    let mut movie = script(&[(40, 0, &[2, 3555, 6396])]);
    movie.extend(path("/qtw/a/b.mov"));
    movie.extend_from_slice(&[314, 72, 1, 1, 0, 1, 0]);
    assert_eq!(
        action(6, 0, &movie),
        Ok(Action::Movie {
            script: Script {
                entries: vec![entry(Opcode::ChangeStack, 0, &[2, 3555, 6396])],
                trailing: Vec::new(),
            },
            path: "/qtw/a/b.mov".to_owned(),
            words: vec![314, 72, 1, 1, 0, 1, 0],
        })
    );
}

#[test]
fn decodes_switches_into_one_branch_per_value() {
    let mut movie = script(&[(9, 0, &[])]);
    movie.extend(path("/m.mov"));
    movie.extend_from_slice(&[0; 7]);
    let payload = SwitchPayload::new(15)
        .sub(5, &script(&[(129, 0, &[4246])]))
        .sub(
            5,
            &script(&[
                (37, 0, &[]),
                (16, 0, &[3247, 0]),
                (1, 2, &[0]),
                (38, 0, &[]),
            ]),
        )
        .sub(6, &movie)
        .words();
    let decoded = action(7, 0, &payload).unwrap();
    let Action::Switch {
        variable,
        branches,
        rest,
    } = &decoded
    else {
        panic!("kind 7 is not a switch: {decoded:?}");
    };
    assert_eq!(*variable, 15);
    assert!(rest.is_empty());
    assert_eq!(branches.len(), 3);
    assert!(matches!(branches[2], Action::Movie { ref path, .. } if path == "/m.mov"));

    let scripts = decoded.scripts();
    assert_eq!(scripts.len(), 3);
    assert_eq!(
        scripts[0].entries,
        [entry(Opcode::Handler(129), 0, &[4246])]
    );
    let changes: Vec<_> = scripts[1]
        .entries
        .iter()
        .filter_map(ScriptEntry::card_change)
        .collect();
    assert_eq!(
        changes,
        [CardChange {
            target: CardTarget::Card(3247),
            transition: Some(Transition::Code(0)),
        }]
    );
    assert_eq!(scripts[2].entries, [entry(Opcode::Unknown(9), 0, &[])]);
}

#[test]
fn keeps_the_image_list_of_image_switches_raw() {
    let payload = SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(3, 103, &[802])]))
        .images(103)
        .image(3004, Some([0, 0, 127, 73]))
        .image(3003, None)
        .words();
    let decoded = action(8, 0, &payload).unwrap();
    assert_eq!(
        decoded,
        Action::Switch {
            variable: 0xFFFF,
            branches: vec![Action::Script(Script {
                entries: vec![entry(Opcode::TakePage, 103, &[802])],
                trailing: Vec::new(),
            })],
            rest: vec![103, 2, 3004, 0, 0, 127, 73, 3003, 0xFFFF],
        }
    );
}

#[test]
fn rejects_payloads_that_do_not_fit_their_kind() {
    let list = |kind, payload: &[u16]| {
        let mut list = HotspotList::parse(
            &HotspotListBuilder::new()
                .hotspot(5, 2, [0; 4], 0, &script(&[]))
                .build(),
        )
        .unwrap();
        list.hotspots[0].kind = kind;
        list.hotspots[0].payload = payload.to_vec();
        list.hotspots[0].action()
    };
    // A switch inside a switch.
    assert_eq!(list(7, &[1, 1, 7, 2, 0]), Err(ScriptError::NestedSwitch(7)));
    assert_eq!(list(9, &[]), Err(ScriptError::Kind(9)));
    assert_eq!(list(5, &[0, 0]), Err(ScriptError::Leftover(1)));
    assert_eq!(
        list(5, &[1, 24, 0, 1]),
        Err(ScriptError::Truncated {
            field: "script entry",
            index: 4
        })
    );
    assert_eq!(
        list(6, &[0, u16::from_le_bytes([b'a', 0xC3])]),
        Err(ScriptError::PathNotAscii)
    );
}
