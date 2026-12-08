//! The navigation graph as JSON and as a Graphviz graph, for looking at by eye.

use std::fmt::Write as _;

use ld_cache::Json;
use ld_mohawk::{Cursor, Transition};

use crate::NavGraph;

impl NavGraph {
    /// The graph as JSON: the start card, counts, every card with its hotspots, the
    /// edges and the unreachable cards.
    pub fn to_json(&self) -> Json {
        let cursor = |c: Option<Cursor>| c.map_or(Json::Null, |c| u32::from(c.id()).into());
        let cards = self
            .cards
            .iter()
            .map(|&id| {
                let hotspots = self
                    .hotspots
                    .iter()
                    .filter(|h| h.card == id)
                    .map(|h| {
                        Json::object()
                            .with("index", u32::from(h.index))
                            .with("kind", u32::from(h.kind))
                            .with("cursor", cursor(h.cursor))
                            .with("class", h.class.name())
                    })
                    .collect();
                Json::object()
                    .with("id", u32::from(id))
                    .with("reachable", self.reachable.contains(&id))
                    .with("hotspots", Json::Array(hotspots))
            })
            .collect();
        let edges = self
            .edges
            .iter()
            .map(|e| {
                Json::object()
                    .with("from", u32::from(e.from))
                    .with("hotspot", u32::from(e.hotspot))
                    .with("cursor", cursor(e.cursor))
                    .with("to", u32::from(e.to))
                    .with("conditional", e.conditional)
                    .with(
                        "transition",
                        match e.transition {
                            None => Json::Null,
                            Some(Transition::TurnLeft) => "turn-left".into(),
                            Some(Transition::TurnRight) => "turn-right".into(),
                            Some(Transition::Code(c)) => u32::from(c).into(),
                        },
                    )
            })
            .collect();
        let count = |n: usize| Json::UInt(n as u64);
        let classes = self
            .class_counts()
            .into_iter()
            .fold(Json::object(), |o, (c, n)| o.with(c.name(), count(n)));
        let counts = Json::object()
            .with("cards", count(self.cards.len()))
            .with("hotspots", count(self.hotspots.len()))
            .with("edges", count(self.edges.len()))
            .with(
                "conditional_edges",
                count(self.edges.iter().filter(|e| e.conditional).count()),
            )
            .with("reachable", count(self.reachable.len()))
            .with(
                "unreachable",
                count(self.cards.len() - self.reachable.len()),
            )
            .with("classes", classes);
        Json::object()
            .with("stack", self.stack.as_str())
            .with("start", u32::from(self.start))
            .with("counts", counts)
            .with("cards", Json::Array(cards))
            .with("edges", Json::Array(edges))
            .with(
                "unreachable",
                Json::Array(
                    self.unreachable()
                        .into_iter()
                        .map(|c| u32::from(c).into())
                        .collect(),
                ),
            )
    }

    /// The graph in Graphviz `dot` syntax. The start card is drawn bold and unreachable
    /// cards grey; each edge is labelled with the hotspot index and, if it has one, the
    /// cursor ID, and conditional edges are dashed.
    pub fn to_dot(&self) -> String {
        let mut out = String::new();
        writeln!(out, "digraph \"{}\" {{", self.stack.escape_default()).unwrap();
        out.push_str("  node [shape=box];\n");
        for &id in &self.cards {
            let style = if id == self.start {
                " [style=bold]"
            } else if self.reachable.contains(&id) {
                ""
            } else {
                " [style=filled, fillcolor=lightgrey]"
            };
            writeln!(out, "  {id}{style};").unwrap();
        }
        for e in &self.edges {
            let label = match e.cursor {
                Some(c) => format!("{}:{}", e.hotspot, c.id()),
                None => e.hotspot.to_string(),
            };
            let dashed = if e.conditional { ", style=dashed" } else { "" };
            writeln!(out, "  {} -> {} [label=\"{label}\"{dashed}];", e.from, e.to).unwrap();
        }
        out.push_str("}\n");
        out
    }
}
