//! Synthetic hotspot lists, cursor lists and hot points through their parsers.

use ld_mohawk::{
    Cursor, CursorChoice, CursorHint, CursorList, HotPoint, Hotspot, HotspotError, HotspotList,
    Rect,
};
use ld_testkit::hotspot::{SwitchPayload, hot_point, path, script};
use ld_testkit::{CursorListBuilder, HotspotListBuilder};

/// Writes a parsed hotspot list back with the test-kit writer.
fn rebuild(list: &HotspotList) -> Vec<u8> {
    let mut b = HotspotListBuilder::new();
    for h in &list.hotspots {
        let r = h.rect;
        b = b.hotspot(
            h.kind,
            h.flags,
            [r.left, r.top, r.right, r.bottom],
            h.destination,
            &h.payload,
        );
    }
    b.trailing(&list.trailing).build()
}

/// Writes a parsed cursor list back with the test-kit writer.
fn rebuild_cursors(list: &CursorList) -> Vec<u8> {
    let mut b = CursorListBuilder::new();
    for e in &list.entries {
        b = match &e.cursor {
            CursorChoice::Fixed(c) => b.cursor(e.hotspot, c.id()),
            CursorChoice::Conditional { variable, cursors } => {
                let ids: Vec<u16> = cursors.iter().map(|c| c.id()).collect();
                b.conditional(e.hotspot, *variable, &ids)
            }
        };
    }
    b.trailing(&list.trailing).build()
}

/// A list with one record of every kind, using every optional part of the payloads.
fn every_kind() -> (Vec<u8>, Vec<Vec<u16>>) {
    let action = script(&[(6, 0, &[]), (24, 0, &[4030])]);
    let mut movie = script(&[(40, 0, &[2, 3555])]);
    movie.extend(path("/qtw/a/b.mov"));
    movie.extend_from_slice(&[314, 72, 1, 1, 0, 1, 0]);
    let mut odd_movie = script(&[]);
    odd_movie.extend(path("/x"));
    odd_movie.extend_from_slice(&[0; 7]);
    let switch = SwitchPayload::new(5)
        .sub(5, &script(&[(24, 0, &[4030])]))
        .sub(6, &odd_movie)
        .sub(1, &[])
        .words();
    let image_switch = SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(3, 103, &[802])]))
        .images(103)
        .image(3004, Some([0, 0, 127, 73]))
        .image(3003, None)
        .words();
    let drag_head = SwitchPayload::new(0xFFFF)
        .image(2385, Some([0, 0, 112, 112]))
        .words();
    let mut drag = drag_head.clone();
    drag.extend_from_slice(&[1, 0, 544, 0, 333, 0, 0, 105, 106, 107]);
    drag.extend_from_slice(&[0, 2, 6220, 7220, 1, 9]);
    let mut slider = drag.clone();
    slider.push(1147);
    let mut frames = drag.clone();
    frames.extend_from_slice(&[12, 3602, 94, 77, 227, 141]);
    let payloads = vec![
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        action,
        movie,
        switch,
        image_switch,
        slider,
        drag,
        frames,
        vec![183, 184],
    ];
    let kinds = [0, 1, 2, 3, 4, 14, 5, 6, 7, 8, 10, 11, 12, 13];
    let mut b = HotspotListBuilder::new();
    for (i, (kind, payload)) in kinds.iter().zip(&payloads).enumerate() {
        let i = i16::try_from(i).unwrap();
        b = b.hotspot(*kind, 2, [i, -i, 544 + i, 333], 3000 + kind, payload);
    }
    (b.build(), payloads)
}

#[test]
fn plain_records() {
    let data = HotspotListBuilder::new()
        .go_to(1, [0, 0, 120, 332], 3029)
        .hotspot(0, 10, [-32000, -32000, 32000, 32000], 3214, &[])
        .hotspot(0, 4, [180, 31, 592, 354], 0, &[])
        .build();
    let list = HotspotList::parse(&data).unwrap();
    assert_eq!(
        list,
        HotspotList {
            hotspots: vec![
                Hotspot {
                    index: 0,
                    kind: 1,
                    flags: 2,
                    rect: Rect {
                        left: 0,
                        top: 0,
                        right: 120,
                        bottom: 332
                    },
                    destination: 3029,
                    payload: Vec::new(),
                },
                Hotspot {
                    index: 1,
                    kind: 0,
                    flags: 10,
                    rect: Rect {
                        left: -32000,
                        top: -32000,
                        right: 32000,
                        bottom: 32000
                    },
                    destination: 3214,
                    payload: Vec::new(),
                },
                Hotspot {
                    index: 2,
                    kind: 0,
                    flags: 4,
                    rect: Rect {
                        left: 180,
                        top: 31,
                        right: 592,
                        bottom: 354
                    },
                    destination: 0,
                    payload: Vec::new(),
                },
            ],
            trailing: Vec::new(),
        }
    );
    let targets: Vec<_> = list.hotspots.iter().map(Hotspot::go_to_card).collect();
    assert_eq!(targets, [Some(3029), Some(3214), None]);
    assert_eq!(rebuild(&list), data);
}

#[test]
fn empty_list() {
    let data = HotspotListBuilder::new().build();
    assert_eq!(
        HotspotList::parse(&data).unwrap(),
        HotspotList {
            hotspots: Vec::new(),
            trailing: Vec::new(),
        }
    );
}

#[test]
fn every_kind_round_trips() {
    let (data, payloads) = every_kind();
    let list = HotspotList::parse(&data).unwrap();
    assert!(list.trailing.is_empty());
    assert_eq!(list.hotspots.len(), payloads.len());
    for (i, (h, payload)) in list.hotspots.iter().zip(&payloads).enumerate() {
        assert_eq!(usize::from(h.index), i);
        assert_eq!(&h.payload, payload, "kind {}", h.kind);
        assert_eq!(h.rect.top, -h.rect.left);
        assert_eq!(h.destination, 3000 + h.kind);
        let plain = [0, 1, 2, 3, 4, 14].contains(&h.kind);
        assert_eq!(h.go_to_card().is_some(), plain, "kind {}", h.kind);
    }
    assert_eq!(rebuild(&list), data);
}

#[test]
fn trailing_words_are_kept() {
    let data = HotspotListBuilder::new()
        .go_to(2, [463, 0, 544, 332], 3005)
        .trailing(&[0, 2, 166, 49, 374, 332, 4678])
        .build();
    let list = HotspotList::parse(&data).unwrap();
    assert_eq!(list.hotspots.len(), 1);
    assert_eq!(list.trailing, [0, 2, 166, 49, 374, 332, 4678]);
    assert_eq!(rebuild(&list), data);
}

#[test]
fn every_truncation_is_an_error() {
    let (data, _) = every_kind();
    for len in (0..data.len()).step_by(2) {
        let err = HotspotList::parse(&data[..len]).unwrap_err();
        assert!(
            matches!(err, HotspotError::Truncated { offset, .. } if offset == len),
            "{len}: {err}"
        );
    }
}

#[test]
fn odd_length() {
    let mut data = HotspotListBuilder::new().build();
    data.push(0);
    assert_eq!(HotspotList::parse(&data), Err(HotspotError::OddLength(3)));
    assert_eq!(CursorList::parse(&data), Err(HotspotError::OddLength(3)));
}

#[test]
fn unknown_kind() {
    let data = HotspotListBuilder::new()
        .go_to(1, [0, 0, 1, 1], 1)
        .hotspot(9, 2, [0, 0, 1, 1], 0, &[])
        .build();
    assert_eq!(
        HotspotList::parse(&data),
        Err(HotspotError::Kind {
            kind: 9,
            offset: 16
        })
    );
}

#[test]
fn unknown_sub_kind() {
    let payload = SwitchPayload::new(1).sub(9, &[]).words();
    let data = HotspotListBuilder::new()
        .hotspot(7, 2, [0, 0, 1, 1], 0, &payload)
        .build();
    assert_eq!(
        HotspotList::parse(&data),
        Err(HotspotError::Kind {
            kind: 9,
            offset: 20
        })
    );
}

#[test]
fn nested_switch() {
    let payload = SwitchPayload::new(1).sub(8, &[0, 0, 0, 0]).words();
    let data = HotspotListBuilder::new()
        .hotspot(7, 2, [0, 0, 1, 1], 0, &payload)
        .build();
    assert_eq!(
        HotspotList::parse(&data),
        Err(HotspotError::NestedSwitch {
            kind: 8,
            offset: 20
        })
    );
}

#[test]
fn cursor_list() {
    let data = CursorListBuilder::new()
        .cursor(0, 0)
        .cursor(1, 400)
        .conditional(2, 12, &[0, 999, 500])
        .cursor(4, 1234)
        .build();
    let list = CursorList::parse(&data).unwrap();
    assert_eq!(
        list,
        CursorList {
            entries: vec![
                CursorHint {
                    hotspot: 0,
                    cursor: CursorChoice::Fixed(Cursor::Default),
                },
                CursorHint {
                    hotspot: 1,
                    cursor: CursorChoice::Fixed(Cursor::TurnLeft),
                },
                CursorHint {
                    hotspot: 2,
                    cursor: CursorChoice::Conditional {
                        variable: 12,
                        cursors: vec![Cursor::Default, Cursor::Zip, Cursor::TurnRight],
                    },
                },
                CursorHint {
                    hotspot: 4,
                    cursor: CursorChoice::Fixed(Cursor::Other(1234)),
                },
            ],
            trailing: Vec::new(),
        }
    );
    assert_eq!(rebuild_cursors(&list), data);
}

#[test]
fn cursor_list_trailing_words() {
    let data = CursorListBuilder::new()
        .cursor(0, 999)
        .trailing(&[0])
        .build();
    let list = CursorList::parse(&data).unwrap();
    assert_eq!(list.entries.len(), 1);
    assert_eq!(list.trailing, [0]);
    assert_eq!(rebuild_cursors(&list), data);
}

#[test]
fn cursor_list_truncation() {
    let data = CursorListBuilder::new()
        .cursor(0, 300)
        .conditional(1, 5, &[0, 300])
        .build();
    for len in (0..data.len()).step_by(2) {
        let err = CursorList::parse(&data[..len]).unwrap_err();
        assert!(
            matches!(err, HotspotError::Truncated { offset, .. } if offset == len),
            "{len}: {err}"
        );
    }
}

#[test]
fn cursor_ids() {
    for id in 0..=1000 {
        assert_eq!(Cursor::from_id(id).id(), id);
    }
    assert_eq!(Cursor::from_id(100), Cursor::Pointer);
    assert_eq!(Cursor::from_id(903), Cursor::Key);
    assert_eq!(Cursor::from_id(803), Cursor::Other(803));
}

#[test]
fn hot_points() {
    assert_eq!(
        HotPoint::parse(&hot_point(6, 1)),
        Ok(HotPoint { x: 6, y: 1 })
    );
    assert_eq!(
        HotPoint::parse(&[1, 0, 2]),
        Err(HotspotError::HotPointLength(3))
    );
    assert_eq!(HotPoint::parse(&[]), Err(HotspotError::HotPointLength(0)));
}
