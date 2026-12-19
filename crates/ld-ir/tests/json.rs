//! The IR's JSON form: round trip, sorted keys and the exact text of a small disc.

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize,
};

fn still(n: u8) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind: MediaKind::Still,
    }
}

fn button(id: u32, to: u32, hint: ButtonHint) -> Button {
    Button {
        id: ButtonId(id),
        rect: SourceRect {
            left: -2,
            top: 10,
            right: 200,
            bottom: 333,
        },
        action: Action::go_to(SceneId(to)),
        hint,
        when: None,
    }
}

fn two_scenes() -> Disc {
    let size = SourceSize {
        width: 544,
        height: 333,
    };
    Disc {
        variables: Vec::new(),
        scenes: vec![
            Scene {
                variants: Vec::new(),
                on_enter: Vec::new(),
                id: SceneId(1),
                still: still(0xab),
                buttons: vec![
                    button(0, 2, ButtonHint::Forward),
                    button(1, 1, ButtonHint::Left),
                    button(2, 1, ButtonHint::Right),
                    button(3, 2, ButtonHint::Use),
                    button(4, 2, ButtonHint::Other),
                ],
                source_size: size,
                clips: Vec::new(),
                motion: None,
                cue: None,
                sound: None,
            },
            Scene {
                variants: Vec::new(),
                on_enter: Vec::new(),
                id: SceneId(2),
                still: still(0x01),
                buttons: vec![button(0, 1, ButtonHint::Forward)],
                source_size: SourceSize {
                    width: 545,
                    height: 334,
                },
                clips: Vec::new(),
                motion: None,
                cue: None,
                sound: None,
            },
        ],
        entry: SceneId(1),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

#[test]
fn round_trip() {
    let mut disc = two_scenes();
    let clip = ld_ir::Clip {
        media: MediaRef {
            hash: still(0x33).hash,
            kind: MediaKind::Clip,
        },
        millis: 2500,
    };
    disc.scenes[1].clips.push(clip);
    disc.scenes[0].motion = Some(clip);
    assert!(disc.to_json().contains("\"kind\": \"clip\""));
    let text = disc.to_json();
    assert!(text.ends_with("}\n"));
    let back = Disc::from_json(&text).unwrap();
    assert_eq!(back, disc);
    assert_eq!(back.to_json(), text);
}

#[test]
fn exact_text() {
    let disc = Disc {
        scenes: vec![Scene {
            variants: Vec::new(),
            on_enter: Vec::new(),
            id: SceneId(7),
            still: still(0x0f),
            buttons: vec![button(3, 7, ButtonHint::Forward)],
            source_size: SourceSize {
                width: 544,
                height: 333,
            },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }],
        entry: SceneId(7),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let hash = "0f".repeat(32);
    let expected = format!(
        r#"{{
  "entry": 7,
  "scenes": [
    {{
      "buttons": [
        {{
          "action": {{
            "go_to": 7
          }},
          "hint": "forward",
          "id": 3,
          "rect": {{
            "bottom": 333,
            "left": -2,
            "right": 200,
            "top": 10
          }}
        }}
      ],
      "id": 7,
      "source_size": {{
        "height": 333,
        "width": 544
      }},
      "still": {{
        "hash": "{hash}",
        "kind": "still"
      }}
    }}
  ]
}}
"#
    );
    assert_eq!(disc.to_json(), expected);
}

#[test]
fn rejects_unknown_fields_and_bad_hashes() {
    let text = two_scenes().to_json();
    let extra = text.replacen("\"entry\"", "\"extra\": 0,\n  \"entry\"", 1);
    assert!(Disc::from_json(&extra).is_err());
    let bad_hash = text.replacen(&"ab".repeat(32), &"AB".repeat(32), 1);
    assert_ne!(bad_hash, text);
    assert!(Disc::from_json(&bad_hash).is_err());
}
