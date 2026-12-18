//! Lowering a synthetic stack with state to the IR, against the snapshots in
//! `tests/snapshots/`. The stack is read as Myst Island, so that the catalogue gives its
//! variables' ranges and lives.

use std::fs;
use std::io::Cursor as Bytes;
use std::path::PathBuf;

use ld_cache::Digest;
use ld_ir::{ContentHash, SceneId, SourceRect};
use ld_mohawk::{Archive, Tag};
use ld_myst::{ImageRef, NavGraph, Stack, Still, StillLayer, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const SET_VARIABLE: u16 = 1;
const ZOOM_IN: u16 = 17;
const ZOOM_OUT: u16 = 18;
const ENABLE_HOTSPOTS: u16 = 19;
const CHANGE_CARD: u16 = 34;

// Catalogue numbers of Myst Island.
/// Marker switch near the cabin: stored, 2 values, kept for the game.
const MARKER: u16 = 2;
/// Ship afloat: stored, 2 values, progress.
const SHIP: u16 = 10;
/// Cabin door open: stored, 2 values, card state.
const DOOR: u16 = 11;
/// Clock tower bridge raised: stored, 2 values, kept for the game.
const BRIDGE: u16 = 12;

/// Flags: the image list is drawn; the hotspot is enabled; zip mode.
const DRAWN: u16 = 1;
const ENABLED: u16 = 2;
const ZIP: u16 = 8;

/// `width` × `height` pixels of a gradient starting at `seed`.
fn pixels(width: u32, height: u32, seed: u8) -> Vec<u8> {
    (0..3 * width * height)
        .map(|i| seed.wrapping_add(i as u8))
        .collect()
}

fn pict(seed: u8) -> Vec<u8> {
    direct_pict(8, 6, &pixels(8, 6, seed))
}

/// Two 2 × 2 parts, one above the other.
fn parts() -> Vec<u8> {
    direct_pict(2, 4, &pixels(2, 4, 200))
}

fn view(image: CardBuilder, id: u16) -> Vec<u8> {
    image.references(id, 0, 0, 0).build()
}

/// Seven cards, read as Myst Island:
///
/// - 1, the start, shows image 101 or 102 by the ship, and draws the lower part of
///   image 103 over itself when the cabin's marker switch is on. It goes to 2, to 3 or
///   4 by the bridge, to 5 by a zip-mode hotspot, and flips the marker switch.
/// - 2 and 3 zoom into 6, which zooms back out. 3 also has a door to 4, opened by a
///   hotspot that sets the door's variable.
/// - 4 goes back to 1, and has a way to 7 wholly under that, which no player can
///   click; 5 is behind zip mode only.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let bridge = SwitchPayload::new(BRIDGE)
        .sub(5, &script(&[(CHANGE_CARD, 0, &[3, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[4, 0])]))
        .words();
    let marker_image = SwitchPayload::new(0xFFFF)
        .images(MARKER)
        .image(0xFFFF, None)
        .image(103, Some([0, 0, 2, 2]))
        .words();
    let card = |archive: MohawkBuilder, id, image, hotspots: HotspotListBuilder| {
        archive
            .resource(*b"VIEW", id, None, &view(image, id))
            .resource(*b"RLST", id, None, &hotspots.build())
    };
    let mut archive = MohawkBuilder::new()
        .resource(*b"PICT", 101, None, &pict(10))
        .resource(*b"PICT", 102, None, &pict(90))
        .resource(*b"PICT", 103, None, &parts());
    archive = card(
        archive,
        1,
        CardBuilder::new().conditional_image(SHIP, &[101, 102]),
        HotspotListBuilder::new()
            .go_to(4, [0, 0, 2, 2], 2)
            .hotspot(8, DRAWN, [4, 2, 6, 4], 0, &marker_image)
            .hotspot(7, ENABLED, [0, 4, 8, 6], 0, &bridge)
            .hotspot(0, ZIP | ENABLED, [6, 0, 8, 2], 5, &[])
            .hotspot(
                5,
                ENABLED,
                [2, 0, 4, 2],
                0,
                &script(&[(TOGGLE_VARIABLE, MARKER, &[])]),
            ),
    );
    archive = card(
        archive,
        2,
        CardBuilder::new().image(101),
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                [0, 0, 4, 6],
                0,
                &script(&[(ZOOM_IN, 0, &[6, 0])]),
            )
            .go_to(3, [4, 0, 8, 6], 1),
    );
    archive = card(
        archive,
        3,
        CardBuilder::new().image(102),
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                [0, 0, 2, 6],
                0,
                &script(&[(ZOOM_IN, 0, &[6, 0])]),
            )
            .go_to(3, [2, 0, 4, 6], 1)
            .hotspot(0, 0, [4, 0, 6, 6], 4, &[])
            .hotspot(
                5,
                ENABLED,
                [6, 0, 8, 6],
                0,
                &script(&[(ENABLE_HOTSPOTS, 0, &[1, 2]), (SET_VARIABLE, DOOR, &[1])]),
            ),
    );
    archive = card(
        archive,
        4,
        CardBuilder::new().image(101),
        HotspotListBuilder::new()
            .go_to(3, [0, 0, 8, 6], 1)
            .go_to(3, [2, 2, 4, 4], 7),
    );
    archive = card(
        archive,
        7,
        CardBuilder::new().image(101),
        HotspotListBuilder::new().go_to(3, [0, 0, 8, 6], 1),
    );
    archive = card(
        archive,
        5,
        CardBuilder::new().image(101),
        HotspotListBuilder::new().go_to(3, [0, 0, 8, 6], 1),
    );
    archive = card(
        archive,
        6,
        CardBuilder::new().image(102),
        HotspotListBuilder::new().hotspot(
            5,
            ENABLED,
            [0, 0, 8, 6],
            0,
            &script(&[(ZOOM_OUT, 0, &[0])]),
        ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

fn snapshot(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    fs::read_to_string(path).unwrap()
}

fn hash(bytes: &[u8]) -> ContentHash {
    ContentHash(Digest::of_bytes(bytes).0)
}

fn lower() -> ld_myst::Lowering {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    lower_stack_with_state(&stack, &graph, &mut archive).unwrap()
}

#[test]
fn lowers_looks_to_variants_and_conditional_hotspots_to_guarded_buttons() {
    let lowering = lower();
    assert_eq!(lowering.disc.validate(), Ok(()));
    assert_eq!(lowering.disc.to_json(), snapshot("lower-state-disc.json"));
    assert_eq!(
        lowering.report.to_json().to_pretty_string(),
        snapshot("lower-state-report.json")
    );
}

#[test]
fn a_card_zoomed_into_from_two_cards_is_lowered_once_for_each() {
    let disc = lower().disc;
    let copy = |origin: u32| SceneId(origin << 16 | 6);
    for origin in [2, 3] {
        let scene = disc.scene(copy(origin)).unwrap();
        assert_eq!(scene.buttons[0].action.go_to, Some(SceneId(origin)));
        let into = &disc.scene(SceneId(origin)).unwrap().buttons[0];
        assert_eq!(into.action.go_to, Some(copy(origin)));
    }
    assert!(disc.scene(SceneId(6)).is_none());
}

#[test]
fn image_lists_are_composited_and_named_by_their_inputs() {
    let lowering = lower();
    let image = |id| ImageRef {
        tag: Tag(*b"PICT"),
        id,
    };
    let scene = lowering.disc.scene(SceneId(1)).unwrap();
    assert_eq!(scene.still.hash, hash(&pict(10)));
    assert_eq!(scene.variants.len(), 3);
    let layer = StillLayer {
        image: image(103),
        // Rows 0 to 2 counted from the bottom of a 4-row image: its lower half.
        source: SourceRect {
            left: 0,
            top: 2,
            right: 2,
            bottom: 4,
        },
        at: SourceRect {
            left: 4,
            top: 2,
            right: 6,
            bottom: 4,
        },
    };
    let mut composited: Vec<&Still> = lowering
        .stills
        .values()
        .filter(|s| !s.layers.is_empty())
        .collect();
    composited.sort_by_key(|s| s.base.id);
    assert_eq!(
        composited,
        [
            &Still {
                base: image(101),
                layers: vec![layer],
                lines: Vec::new(),
                movies: Vec::new(),
            },
            &Still {
                base: image(102),
                layers: vec![layer],
                lines: Vec::new(),
                movies: Vec::new(),
            },
        ]
    );
    // A still drawn over is named by its inputs, and differs from its base's.
    for (hash, still) in &lowering.stills {
        if still.layers.is_empty() {
            assert_eq!(
                *hash,
                self::hash(&pict(if still.base.id == 101 { 10 } else { 90 }))
            );
        }
    }
    assert_eq!(lowering.stills.len(), 4);
}

#[test]
fn a_hotspot_wholly_under_an_earlier_one_gives_no_button() {
    let lowering = lower();
    assert!(lowering.disc.scene(SceneId(4)).is_some());
    assert!(lowering.disc.scene(SceneId(7)).is_none());
}

#[test]
fn zip_mode_gives_no_button_and_the_cards_behind_it_are_left_out() {
    let lowering = lower();
    assert!(lowering.disc.scene(SceneId(5)).is_none());
    let state = lowering.report.state.unwrap();
    assert_eq!(state.zip_hotspots, 1);
    assert_eq!(state.actions_lowered, 2);
}
