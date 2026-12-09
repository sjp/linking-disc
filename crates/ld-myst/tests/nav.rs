//! The navigation graph of a synthetic stack with a known graph.

use std::collections::BTreeSet;
use std::io::Cursor as Bytes;

use ld_mohawk::{Archive, Cursor, Transition};
use ld_myst::{Edge, Error, HotspotClass, NavGraph, Stack, start_card};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::{CardBuilder, CursorListBuilder, HotspotListBuilder, MohawkBuilder};

const RECT: [i16; 4] = [0, 0, 100, 100];

// Opcodes.
const SET_VARIABLE: u16 = 1;
const CHOOSE_CARD: u16 = 2;
const GO_TO_DESTINATION: u16 = 6;
const ZOOM_IN: u16 = 17;
const ZOOM_OUT: u16 = 18;
const PLAY_SOUND: u16 = 24;
const CHANGE_CARD: u16 = 34;

/// Adds card `id` with its hotspot list and, if given, its cursor list.
fn card(
    archive: MohawkBuilder,
    id: u16,
    hotspots: HotspotListBuilder,
    cursors: Option<CursorListBuilder>,
) -> MohawkBuilder {
    let hint = if cursors.is_some() { id } else { 0 };
    let archive = archive
        .resource(
            *b"VIEW",
            id,
            None,
            &CardBuilder::new()
                .image(id + 100)
                .references(id, hint, 0, 0)
                .build(),
        )
        .resource(*b"RLST", id, None, &hotspots.build());
    match cursors {
        Some(c) => archive.resource(*b"HINT", id, None, &c.build()),
        None => archive,
    }
}

/// Seven cards. From card 1: 2 and 3 directly, 4 through the default branch of a
/// switch, 6 by zooming in from 2. Card 5 is only behind the other branch of the
/// switch, and 7 only behind a switch whose default branch goes nowhere, so neither is
/// reachable.
fn stack() -> Stack {
    let switch = SwitchPayload::new(5)
        .sub(5, &script(&[(CHANGE_CARD, 0, &[4, 0])]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[5, 0])]))
        .words();
    let mut archive = MohawkBuilder::new();
    archive = card(
        archive,
        1,
        HotspotListBuilder::new()
            .go_to(1, RECT, 2)
            .hotspot(
                5,
                2,
                RECT,
                0,
                &script(&[(PLAY_SOUND, 0, &[9]), (CHANGE_CARD, 0, &[3, 4])]),
            )
            .hotspot(7, 2, RECT, 0, &switch)
            .hotspot(
                5,
                2,
                RECT,
                2,
                &script(&[(SET_VARIABLE, 3, &[1]), (CHANGE_CARD, 0, &[2, 0])]),
            )
            .hotspot(13, 2, RECT, 26, &[1, 2])
            .hotspot(0, 4, RECT, 0, &[]),
        Some(
            CursorListBuilder::new()
                .cursor(0, 400)
                .cursor(1, 200)
                .conditional(2, 5, &[100, 0]),
        ),
    );
    archive = card(
        archive,
        2,
        HotspotListBuilder::new()
            .hotspot(5, 2, RECT, 0, &script(&[(ZOOM_IN, 0, &[6, 5])]))
            .go_to(3, RECT, 1),
        None,
    );
    let to_seven = SwitchPayload::new(8)
        .sub(5, &script(&[]))
        .sub(5, &script(&[(CHANGE_CARD, 0, &[7, 0])]))
        .words();
    archive = card(
        archive,
        3,
        HotspotListBuilder::new()
            .go_to(3, RECT, 1)
            .hotspot(7, 2, RECT, 0, &to_seven),
        None,
    );
    let unconditional = SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(GO_TO_DESTINATION, 0, &[])]))
        .words();
    archive = card(
        archive,
        4,
        HotspotListBuilder::new()
            .hotspot(7, 2, RECT, 1, &unconditional)
            .hotspot(5, 2, RECT, 3, &script(&[(CHOOSE_CARD, 9, &[5])])),
        None,
    );
    archive = card(
        archive,
        5,
        HotspotListBuilder::new().go_to(3, RECT, 1),
        None,
    );
    archive = card(
        archive,
        6,
        HotspotListBuilder::new().hotspot(5, 2, RECT, 0, &script(&[(ZOOM_OUT, 0, &[6])])),
        None,
    );
    archive = card(archive, 7, HotspotListBuilder::new(), None);
    let mut archive = Archive::open(Bytes::new(archive.build())).unwrap();
    Stack::read("test", &mut archive).unwrap()
}

fn edge(from: u16, hotspot: u16, cursor: Option<Cursor>, to: u16) -> Edge {
    Edge {
        from,
        hotspot,
        cursor,
        to,
        conditional: false,
        transition: None,
    }
}

#[test]
fn edges_follow_hotspots_with_every_variable_at_0() {
    let graph = NavGraph::build(&stack(), 1).unwrap();
    let code = |c| Some(Transition::Code(c));
    assert_eq!(
        graph.edges,
        [
            edge(1, 0, Some(Cursor::TurnLeft), 2),
            Edge {
                transition: code(4),
                ..edge(1, 1, Some(Cursor::Forward), 3)
            },
            Edge {
                conditional: true,
                transition: code(0),
                ..edge(1, 2, Some(Cursor::Pointer), 4)
            },
            Edge {
                transition: code(5),
                ..edge(2, 0, None, 6)
            },
            edge(2, 1, None, 1),
            edge(3, 0, None, 1),
            edge(4, 0, None, 1),
            Edge {
                conditional: true,
                ..edge(4, 1, None, 3)
            },
            edge(5, 0, None, 1),
            Edge {
                transition: code(6),
                ..edge(6, 0, None, 2)
            },
        ]
    );
}

#[test]
fn hotspots_are_classified() {
    let graph = NavGraph::build(&stack(), 1).unwrap();
    let classes: Vec<(u16, u16, HotspotClass)> = graph
        .hotspots
        .iter()
        .map(|h| (h.card, h.index, h.class))
        .collect();
    use HotspotClass::{Action, Conditional, Navigation, Unknown};
    assert_eq!(
        classes,
        [
            (1, 0, Navigation),
            (1, 1, Navigation),
            (1, 2, Conditional),
            (1, 3, Action),
            (1, 4, Action),
            (1, 5, Unknown),
            (2, 0, Navigation),
            (2, 1, Navigation),
            (3, 0, Navigation),
            (3, 1, Conditional),
            (4, 0, Navigation),
            (4, 1, Conditional),
            (5, 0, Navigation),
            (6, 0, Navigation),
        ]
    );
    let counts: Vec<usize> = graph.class_counts().into_values().collect();
    assert_eq!(counts, [8, 3, 2, 1]);
}

#[test]
fn reachability_starts_at_the_start_card() {
    let graph = NavGraph::build(&stack(), 1).unwrap();
    assert_eq!(graph.reachable, BTreeSet::from([1, 2, 3, 4, 6]));
    assert_eq!(graph.unreachable(), [5, 7]);

    let from_five = NavGraph::build(&stack(), 5).unwrap();
    assert_eq!(from_five.unreachable(), [7]);
}

#[test]
fn the_start_card_must_exist() {
    assert!(matches!(
        NavGraph::build(&stack(), 8),
        Err(Error::StartCard(8))
    ));
}

/// A stack named `name` whose card 1 calls each handler before going to its
/// destination, card 2.
fn handler_stack(name: &str, handlers: &[u16]) -> Stack {
    let mut hotspots = HotspotListBuilder::new();
    for &handler in handlers {
        hotspots = hotspots.hotspot(
            5,
            2,
            RECT,
            2,
            &script(&[(handler, 0, &[1, 2]), (GO_TO_DESTINATION, 0, &[])]),
        );
    }
    let archive = card(MohawkBuilder::new(), 1, hotspots, None);
    let archive = card(
        archive,
        2,
        HotspotListBuilder::new().go_to(1, RECT, 1),
        None,
    );
    let mut archive = Archive::open(Bytes::new(archive.build())).unwrap();
    Stack::read(name, &mut archive).unwrap()
}

#[test]
fn only_listed_handlers_of_their_own_stack_are_navigation() {
    let classes = |name, handlers: &[u16]| {
        NavGraph::build(&handler_stack(name, handlers), 1)
            .unwrap()
            .hotspots
            .iter()
            .filter(|h| h.card == 1)
            .map(|h| h.class)
            .collect::<Vec<_>>()
    };
    use HotspotClass::{Action, Navigation};
    assert_eq!(classes("myst", &[198, 114]), [Navigation, Action]);
    assert_eq!(classes("stone", &[198, 114]), [Action, Action]);
    assert_eq!(classes("stone", &[102, 101]), [Navigation, Action]);
    assert_eq!(classes("myst", &[102]), [Action]);

    let graph = NavGraph::build(&handler_stack("myst", &[198]), 1).unwrap();
    assert_eq!(graph.edges[0], edge(1, 0, None, 2));
}

#[test]
fn myst_island_starts_at_the_dock_and_other_ages_where_links_arrive() {
    assert_eq!(start_card("myst"), Some(4134));
    assert_eq!(start_card("MYST"), Some(4134));
    assert_eq!(start_card("stone"), Some(2029));
    assert_eq!(start_card("dunny"), Some(5038));
    assert_eq!(start_card("intro"), None);
}

#[test]
fn the_graph_is_written_as_json_and_dot() {
    let graph = NavGraph::build(&stack(), 1).unwrap();
    let json = graph.to_json().to_pretty_string();
    assert_eq!(json, graph.to_json().to_pretty_string());
    for needle in [
        "\"stack\": \"test\"",
        "\"start\": 1",
        "\"edges\": 10",
        "\"conditional_edges\": 2",
        "\"reachable\": 5",
        "\"navigation\": 8",
        "\"transition\": 4",
    ] {
        assert!(json.contains(needle), "{needle} not in {json}");
    }
    let unreachable = json.split("\"unreachable\": [").last().unwrap();
    assert!(
        unreachable.starts_with("\n    5,\n    7\n  ]"),
        "{unreachable}"
    );

    let dot = graph.to_dot();
    assert!(dot.starts_with("digraph \"test\" {\n"), "{dot}");
    assert!(dot.contains("  1 [style=bold];\n"), "{dot}");
    assert!(
        dot.contains("  5 [style=filled, fillcolor=lightgrey];\n"),
        "{dot}"
    );
    assert!(dot.contains("  1 -> 2 [label=\"0:400\"];\n"), "{dot}");
    assert!(
        dot.contains("  1 -> 4 [label=\"2:100\", style=dashed];\n"),
        "{dot}"
    );
    assert!(dot.contains("  2 -> 1 [label=\"1\"];\n"), "{dot}");
    assert!(dot.ends_with("}\n"));
}
