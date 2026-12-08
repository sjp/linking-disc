//! Indexing the age handler calls of a synthetic stack.

use std::io::Cursor as Bytes;

use ld_mohawk::Archive;
use ld_myst::{Call, CallPlace, ControlRole, HandlerIndex, HoverRole, ScriptPlace, Stack};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::{CardBuilder, CardScriptBuilder, HotspotListBuilder, MohawkBuilder};

const CARD: u16 = 100;
const OTHER_CARD: u16 = 101;
const RECT: [i16; 4] = [0, 0, 100, 100];
const NO_VARIABLE: u16 = 0xFFFF;

/// A draggable control with an image list of one whole-hotspot image and one with a
/// rectangle, then its ten fixed words ending with the handler words, then three empty
/// lists.
fn control(handlers: [u16; 3]) -> Vec<u16> {
    let mut words = SwitchPayload::new(NO_VARIABLE)
        .images(5)
        .image(300, None)
        .image(301, Some(RECT))
        .words();
    words.extend([2, 0, 0, 0, 333, 0, 0]);
    words.extend(handlers);
    words.extend([0, 0, 0]);
    words
}

/// Card 100: a hotspot script that calls handler 120 between plain entries, a switch
/// whose second branch calls 121, a drag control with handlers 130–132, a slider-like
/// control whose drag word is 0, a hover area with 140 and 141, an `INIT` that calls 200
/// and an `EXIT` that calls 300. Card 101 calls 120 again.
fn archive() -> Vec<u8> {
    let switch = SwitchPayload::new(7)
        .sub(5, &script(&[(24, 0, &[1])]))
        .sub(5, &script(&[(121, 7, &[])]))
        .words();
    let mut slider = control([133, 0, 134]);
    slider.push(9);
    let hotspots = HotspotListBuilder::new()
        .hotspot(5, 2, RECT, 0, &script(&[(24, 0, &[1]), (120, 3, &[8, 9])]))
        .hotspot(7, 2, RECT, 0, &switch)
        .hotspot(11, 2, RECT, 0, &control([130, 131, 132]))
        .hotspot(10, 2, RECT, 0, &slider)
        .hotspot(13, 2, RECT, 0, &[140, 141])
        .build();
    let view = CardBuilder::new()
        .image(200)
        .references(CARD, 0, CARD, CARD)
        .build();
    let init = CardScriptBuilder::new()
        .entry(0, 1, 4, &[1], None)
        .entry(2, 200, 0, &[5], None)
        .build();
    let exit = CardScriptBuilder::new()
        .entry(0, 300, 0, &[], Some(1))
        .build();
    let other = CardBuilder::new()
        .image(201)
        .references(OTHER_CARD, 0, 0, 0)
        .build();
    let other_hotspots = HotspotListBuilder::new()
        .hotspot(5, 2, RECT, 0, &script(&[(120, 0, &[])]))
        .build();
    MohawkBuilder::new()
        .resource(*b"VIEW", CARD, None, &view)
        .resource(*b"RLST", CARD, None, &hotspots)
        .resource(*b"INIT", CARD, None, &init)
        .resource(*b"EXIT", CARD, None, &exit)
        .resource(*b"VIEW", OTHER_CARD, None, &other)
        .resource(*b"RLST", OTHER_CARD, None, &other_hotspots)
        .build()
}

fn index() -> HandlerIndex {
    let mut archive = Archive::open(Bytes::new(archive())).unwrap();
    HandlerIndex::build(&Stack::read("TEST", &mut archive).unwrap())
}

fn script_call(
    card: u16,
    script: ScriptPlace,
    entry: usize,
    target: Option<u16>,
    var: u16,
    args: &[u16],
) -> Call {
    Call {
        card,
        place: CallPlace::Script {
            script,
            entry,
            target,
            var,
            args: args.to_vec(),
        },
    }
}

fn control_call(hotspot: u16, role: ControlRole) -> Call {
    Call {
        card: CARD,
        place: CallPlace::Control { hotspot, role },
    }
}

fn hover_call(hotspot: u16, role: HoverRole) -> Call {
    Call {
        card: CARD,
        place: CallPlace::Hover { hotspot, role },
    }
}

fn hotspot(hotspot: u16, branch: Option<usize>) -> ScriptPlace {
    ScriptPlace::Hotspot { hotspot, branch }
}

#[test]
fn every_place_a_handler_is_called_is_indexed() {
    let index = index();
    let calls = |h: u16| index.calls.get(&h).cloned().unwrap_or_default();

    assert_eq!(index.stack, "test");
    assert_eq!(
        calls(120),
        [
            script_call(CARD, hotspot(0, None), 1, None, 3, &[8, 9]),
            script_call(OTHER_CARD, hotspot(0, None), 0, None, 0, &[]),
        ]
    );
    assert_eq!(
        calls(121),
        [script_call(CARD, hotspot(1, Some(1)), 0, None, 7, &[])]
    );
    assert_eq!(calls(130), [control_call(2, ControlRole::Down)]);
    assert_eq!(calls(131), [control_call(2, ControlRole::Drag)]);
    assert_eq!(calls(132), [control_call(2, ControlRole::Up)]);
    assert_eq!(calls(133), [control_call(3, ControlRole::Down)]);
    assert_eq!(calls(134), [control_call(3, ControlRole::Up)]);
    assert_eq!(calls(140), [hover_call(4, HoverRole::Enter)]);
    assert_eq!(calls(141), [hover_call(4, HoverRole::Leave)]);
    assert_eq!(
        calls(200),
        [script_call(CARD, ScriptPlace::Init, 1, Some(2), 0, &[5])]
    );
    assert_eq!(
        calls(300),
        [script_call(CARD, ScriptPlace::Exit, 0, Some(0), 0, &[])]
    );
    assert_eq!(
        index.calls.len(),
        11,
        "no call of handler 0 or of opcodes below 100"
    );
    assert_eq!(index.len(), 12);
}

#[test]
fn a_stack_without_handlers_has_an_empty_index() {
    let view = CardBuilder::new().image(200).build();
    let bytes = MohawkBuilder::new()
        .resource(*b"VIEW", CARD, None, &view)
        .build();
    let mut archive = Archive::open(Bytes::new(bytes)).unwrap();
    let index = HandlerIndex::build(&Stack::read("TEST", &mut archive).unwrap());
    assert!(index.is_empty());
    assert_eq!(index.len(), 0);
}

#[test]
fn json_has_counts_and_calls() {
    let text = index().to_json().to_pretty_string();
    for needle in [
        r#""stack": "test""#,
        r#""handlers": 11"#,
        r#""calls": 12"#,
        r#""place": "control""#,
        r#""role": "drag""#,
        r#""place": "hover""#,
        r#""role": "leave""#,
        r#""place": "init""#,
        r#""target": 2"#,
        r#""branch": 1"#,
    ] {
        assert!(text.contains(needle), "{needle} missing from {text}");
    }
    assert!(text.ends_with('\n'));
}
