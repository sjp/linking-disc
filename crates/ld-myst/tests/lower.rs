//! Lowering a synthetic stack with a known graph to the IR, against the snapshots in
//! `tests/snapshots/`.

use std::fs;
use std::io::Cursor as Bytes;
use std::path::PathBuf;

use ld_cache::Digest;
use ld_ir::{ContentHash, Disc};
use ld_mohawk::{Archive, Tag};
use ld_myst::{Error, HotspotClass, ImageRef, NavGraph, Stack, Still, lower_stack};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::{bmp24, direct_pict, lz_bmp};
use ld_testkit::{CardBuilder, CursorListBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD: u16 = 34;

/// A card's view, naming its hotspot list by its own ID and no cursor list.
fn view(image: CardBuilder, id: u16) -> Vec<u8> {
    image.references(id, 0, 0, 0).build()
}

/// A card's view, naming its hotspot list and cursor list by its own ID.
fn view_with_cursors(image: CardBuilder, id: u16) -> Vec<u8> {
    image.references(id, id, 0, 0).build()
}

/// `width` × `height` pixels of a gradient starting at `seed`.
fn pixels(width: u32, height: u32, seed: u8) -> Vec<u8> {
    (0..3 * width * height)
        .map(|i| seed.wrapping_add(i as u8))
        .collect()
}

fn pict_101() -> Vec<u8> {
    direct_pict(4, 3, &pixels(4, 3, 10))
}

fn wdib_102() -> Vec<u8> {
    lz_bmp(&bmp24(3, 2, &pixels(3, 2, 20)))
}

fn pict_103() -> Vec<u8> {
    direct_pict(2, 5, &pixels(2, 5, 30))
}

/// Eight cards. From the start card 1: 2 forward, 3 by turning left, 4 through the
/// default branch of a switch. 5 is only behind the other branch, so not reachable.
/// 6 has no hotspots, and 7 only goes to 6, so both are dead ends; 4 goes to 1 and 7,
/// 2 to 1 and 6.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let switch = SwitchPayload::new(5)
        .sub(5, &script(&[(CHANGE_CARD, 0, &[4, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[5, 0])]))
        .words();
    let card = |archive: MohawkBuilder, id, image, hotspots: HotspotListBuilder| {
        archive
            .resource(*b"VIEW", id, None, &view(image, id))
            .resource(*b"RLST", id, None, &hotspots.build())
    };
    let card_with_cursors = |archive: MohawkBuilder,
                             id,
                             image,
                             hotspots: HotspotListBuilder,
                             cursors: CursorListBuilder| {
        archive
            .resource(*b"VIEW", id, None, &view_with_cursors(image, id))
            .resource(*b"RLST", id, None, &hotspots.build())
            .resource(*b"HINT", id, None, &cursors.build())
    };
    let mut archive = MohawkBuilder::new()
        .resource(*b"PICT", 101, None, &pict_101())
        .resource(*b"WDIB", 102, None, &wdib_102())
        .resource(*b"PICT", 103, None, &pict_103());
    archive = card_with_cursors(
        archive,
        1,
        CardBuilder::new().image(101),
        HotspotListBuilder::new()
            .go_to(4, [-5, 10, 120, 330], 2)
            .go_to(1, [0, 0, 50, 333], 3)
            .hotspot(7, 2, [200, 0, 300, 100], 0, &switch)
            .hotspot(
                5,
                2,
                [300, 0, 400, 100],
                0,
                &script(&[(SET_VARIABLE, 3, &[1]), (CHANGE_CARD, 0, &[2, 0])]),
            )
            .hotspot(0, 4, [400, 0, 544, 100], 0, &[]),
        CursorListBuilder::new()
            .cursor(0, 200)
            .cursor(1, 400)
            .conditional(2, 5, &[500, 0]),
    );
    archive = card(
        archive,
        2,
        CardBuilder::new().image(102),
        HotspotListBuilder::new()
            .go_to(3, [0, 300, 544, 333], 1)
            .go_to(4, [100, 100, 200, 200], 6),
    );
    archive = card_with_cursors(
        archive,
        3,
        CardBuilder::new().image(101),
        HotspotListBuilder::new().go_to(0, [0, 0, 544, 333], 1),
        CursorListBuilder::new().cursor(0, 999),
    );
    archive = card(
        archive,
        4,
        CardBuilder::new().conditional_image(9, &[103, 101]),
        HotspotListBuilder::new()
            .go_to(2, [500, 0, 600, 333], 1)
            .go_to(4, [0, 0, 100, 100], 7),
    );
    archive = card(
        archive,
        5,
        CardBuilder::new().image(101),
        HotspotListBuilder::new().go_to(3, [0, 0, 1, 1], 1),
    );
    archive = card(
        archive,
        6,
        CardBuilder::new().image(101),
        HotspotListBuilder::new(),
    );
    archive = card(
        archive,
        7,
        CardBuilder::new().image(101),
        HotspotListBuilder::new().go_to(4, [0, 0, 1, 1], 6),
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

#[test]
fn lowers_the_reachable_cards_to_scenes_and_edges_to_buttons() {
    let mut archive = archive();
    let stack = Stack::read("test", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    let lowering = lower_stack(&stack, &graph, &mut archive).unwrap();

    assert_eq!(lowering.disc.validate(), Ok(()));
    assert_eq!(lowering.disc.to_json(), snapshot("lower-disc.json"));
    assert_eq!(
        lowering.report.to_json().to_pretty_string(),
        snapshot("lower-report.json")
    );
    let image = |tag: &[u8; 4], id| Still::image(ImageRef { tag: Tag(*tag), id });
    assert_eq!(lowering.stills.into_iter().collect::<Vec<_>>(), {
        let mut stills = vec![
            (hash(&pict_101()), image(b"PICT", 101)),
            (hash(&pict_103()), image(b"PICT", 103)),
            (hash(&wdib_102()), image(b"WDIB", 102)),
        ];
        stills.sort_by_key(|(hash, _)| *hash);
        stills
    });
}

#[test]
fn the_disc_round_trips_through_json() {
    let mut archive = archive();
    let stack = Stack::read("test", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    let disc = lower_stack(&stack, &graph, &mut archive).unwrap().disc;
    assert_eq!(Disc::from_json(&disc.to_json()).unwrap(), disc);
}

#[test]
fn dropped_hotspots_are_counted_by_class() {
    let mut archive = archive();
    let stack = Stack::read("test", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    let report = lower_stack(&stack, &graph, &mut archive).unwrap().report;
    let dropped: Vec<_> = report.dropped.into_iter().collect();
    // Card 1's action and unknown hotspots; card 2's and 4's buttons to dead ends.
    assert_eq!(
        dropped,
        [
            (HotspotClass::Navigation, 2),
            (HotspotClass::Conditional, 0),
            (HotspotClass::Action, 1),
            (HotspotClass::Unknown, 1),
        ]
    );
    assert_eq!(report.dead_ends, [6, 7]);
}

#[test]
fn a_dead_end_start_card_is_an_error() {
    let mut archive = archive();
    let stack = Stack::read("test", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 7).unwrap();
    assert!(matches!(
        lower_stack(&stack, &graph, &mut archive),
        Err(Error::DeadStart(7))
    ));
}

#[test]
fn too_many_buttons_is_an_error() {
    let mut hotspots = HotspotListBuilder::new();
    for _ in 0..37 {
        hotspots = hotspots.go_to(4, [0, 0, 1, 1], 2);
    }
    let archive = MohawkBuilder::new()
        .resource(*b"PICT", 101, None, &pict_101())
        .resource(*b"VIEW", 1, None, &view(CardBuilder::new().image(101), 1))
        .resource(*b"RLST", 1, None, &hotspots.build())
        .resource(*b"VIEW", 2, None, &view(CardBuilder::new().image(101), 2))
        .resource(
            *b"RLST",
            2,
            None,
            &HotspotListBuilder::new().go_to(4, [0, 0, 1, 1], 1).build(),
        )
        .build();
    let mut archive = Archive::open(Bytes::new(archive)).unwrap();
    let stack = Stack::read("test", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    assert!(matches!(
        lower_stack(&stack, &graph, &mut archive),
        Err(Error::TooManyButtons {
            card: 1,
            buttons: 37
        })
    ));
}
