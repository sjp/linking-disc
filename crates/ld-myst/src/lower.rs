//! Lowering of a stack's navigation graph to the IR, for the stills-only walkthrough:
//! every card reachable from the start card becomes a scene showing its default image,
//! and every hotspot with an edge becomes a button that goes to the edge's card.
//! `docs/lowering.md` describes the rules.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use ld_cache::{Digest, Json};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize,
};
use ld_mohawk::{Archive, Cursor, Rect, Tag, decode_image};

use crate::{Error, HotspotClass, NavGraph, Stack, StateReport};

/// The resource types a card image can be in, in the order they are looked up.
pub(crate) const IMAGE_TYPES: [Tag; 2] = [Tag(*b"PICT"), Tag(*b"WDIB")];

/// The most buttons a scene may have: a DVD menu has at most 36.
pub const MAX_BUTTONS: usize = 36;

/// A stack lowered to the IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lowering {
    /// The disc, sorted by ID.
    pub disc: Disc,
    /// How the media stage makes each still. A still that is one image resource is
    /// named by the hash of the resource's bytes and, when several images have the same
    /// bytes, made from the first in type and ID order; a composited still is named by
    /// the SHA-256 of a text that lists its inputs: the hashes of its images' bytes, the
    /// rectangles of its layers and its lines.
    pub stills: BTreeMap<ContentHash, Still>,
    /// How the media stage makes each clip, by the hash that names it
    /// ([`ClipSource::hash`](crate::ClipSource::hash)).
    pub clips: BTreeMap<ContentHash, crate::ClipSource>,
    /// How the media stage makes each sound held under a look, by the hash that names
    /// it ([`SoundSource::hash`](crate::SoundSource::hash)).
    pub sounds: BTreeMap<ContentHash, crate::SoundSource>,
    /// What was left out.
    pub report: Report,
}

/// An image resource of the stack's archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageRef {
    /// `PICT` or `WDIB`.
    pub tag: Tag,
    /// The resource ID.
    pub id: u16,
}

/// How to make a still: an image resource, with parts of other images drawn over it in
/// order, then straight lines, then pictures of movies.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Still {
    /// The image drawn first, whole.
    pub base: ImageRef,
    /// The parts drawn over it.
    pub layers: Vec<StillLayer>,
    /// The lines drawn over the parts.
    pub lines: Vec<StillLine>,
    /// The movies' pictures drawn last.
    pub movies: Vec<StillMovie>,
}

/// A movie held at one of its pictures over a still, as the game draws a part of a
/// machine that a movie moves (the clock tower's gears and weight).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StillMovie {
    /// The movie, as [`movie_name`](crate::movie_name) names it.
    pub movie: String,
    /// The picture, as the one showing this many milliseconds after the movie's first.
    pub millis: u32,
    /// The movie's left edge, in the still's pixels.
    pub left: i32,
    /// Its top edge.
    pub top: i32,
}

/// A part of an image drawn over a still.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StillLayer {
    /// The image the part is taken from.
    pub image: ImageRef,
    /// The part, in the image's pixels, top-down.
    pub source: SourceRect,
    /// Where it goes, in the still's pixels; the smaller of the two sizes is drawn.
    pub at: SourceRect,
}

/// A straight line drawn over a still, for what the game draws with lines: the pixels
/// whose centres are less than half the width from the segment between two pixels'
/// centres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StillLine {
    /// One end, in the still's pixels.
    pub from: (i32, i32),
    /// The other end.
    pub to: (i32, i32),
    /// The width, in pixels.
    pub width: u32,
    /// The colour, as red, green and blue.
    pub colour: [u8; 3],
}

impl Still {
    /// A still that is one image resource.
    pub const fn image(base: ImageRef) -> Self {
        Self {
            base,
            layers: Vec::new(),
            lines: Vec::new(),
            movies: Vec::new(),
        }
    }

    /// Whether anything is drawn over its image.
    pub fn is_composited(&self) -> bool {
        !self.layers.is_empty() || !self.lines.is_empty() || !self.movies.is_empty()
    }
}

/// What lowering left out, for checking by eye.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The stack's name.
    pub stack: String,
    /// The card play starts on.
    pub start: u16,
    /// The number of scenes.
    pub scenes: usize,
    /// The number of buttons over all scenes.
    pub buttons: usize,
    /// The most buttons of one scene.
    pub max_buttons: usize,
    /// The hotspots of the lowered cards that did not become buttons, by class: those
    /// with no edge, and those whose edge leads to a card left out. Every class is
    /// present.
    pub dropped: BTreeMap<HotspotClass, usize>,
    /// The reachable cards left out because they have no buttons, so that play would
    /// stop there, in the order found. A card whose only buttons lead to such cards is
    /// one too. Leaving them out leaves every other card reachable: no way from the
    /// start card passes through a card with no way on.
    pub dead_ends: Vec<u16>,
    /// What the lowering with state adds; `None` for the stateless lowering.
    pub state: Option<StateReport>,
}

/// The cards the walkthrough can visit, and the dead ends left out: the cards reachable
/// from the start card with no way on, found over and over until none are left.
pub(crate) fn walk(graph: &NavGraph) -> Result<(BTreeSet<u16>, Vec<u16>), Error> {
    let mut next: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    for edge in &graph.edges {
        next.entry(edge.from).or_default().insert(edge.to);
    }
    let mut cards = graph.reachable.clone();
    let mut dead_ends = Vec::new();
    loop {
        let dead: Vec<u16> = cards
            .iter()
            .copied()
            .filter(|c| next.get(c).is_none_or(|to| to.is_disjoint(&cards)))
            .collect();
        if dead.is_empty() {
            return Ok((cards, dead_ends));
        }
        if dead.contains(&graph.start) {
            return Err(Error::DeadStart(graph.start));
        }
        for card in &dead {
            cards.remove(card);
        }
        dead_ends.extend(dead);
    }
}

/// Lowers the reachable part of the stack's navigation graph to an IR disc, reading
/// each scene's still from `archive`, the stack's archive.
///
/// Every reachable card becomes a scene, except the dead ends: cards with no buttons,
/// or only buttons that lead to dead ends. They are left out, with the buttons that
/// lead to them, and listed in the report, so that the disc has no scene where play
/// stops.
///
/// Scene IDs are card IDs and button IDs are the hotspot's position in the card's
/// `RLST`, so both are stable from one run to the next. Button rectangles are the
/// hotspots' rectangles, in the card image's pixels, unchanged.
///
/// Fails if the start card is a dead end, a card has no image, its image is not in the
/// archive or does not decode, or a card would have more than [`MAX_BUTTONS`] buttons.
pub fn lower_stack<R: Read + Seek>(
    stack: &Stack,
    graph: &NavGraph,
    archive: &mut Archive<R>,
) -> Result<Lowering, Error> {
    let (cards, dead_ends) = walk(graph)?;
    let mut stills_by_image: BTreeMap<u16, (ImageRef, ContentHash, SourceSize)> = BTreeMap::new();
    let mut scenes = Vec::new();
    for &card_id in &cards {
        let card = &stack.cards[&card_id];
        let image = card.default_image().ok_or(Error::NoImage(card_id))?;
        let (_, hash, size) = match stills_by_image.get(&image) {
            Some(still) => *still,
            None => {
                let still = read_still(archive, card_id, image)?;
                stills_by_image.insert(image, still);
                still
            }
        };
        let buttons: Vec<Button> = graph
            .edges
            .iter()
            .filter(|e| e.from == card_id && cards.contains(&e.to))
            .map(|e| {
                let hotspot = card
                    .hotspots
                    .iter()
                    .find(|h| h.index() == e.hotspot)
                    .expect("every edge comes from a hotspot of its card");
                Button {
                    id: ButtonId(e.hotspot.into()),
                    rect: source_rect(hotspot.record.rect),
                    action: Action::go_to(SceneId(e.to.into())),
                    hint: hint(e.cursor),
                    when: None,
                }
            })
            .collect();
        if buttons.len() > MAX_BUTTONS {
            return Err(Error::TooManyButtons {
                card: card_id,
                buttons: buttons.len(),
            });
        }
        scenes.push(Scene {
            variants: Vec::new(),
            on_enter: Vec::new(),
            id: SceneId(card_id.into()),
            still: MediaRef {
                hash,
                kind: MediaKind::Still,
            },
            buttons,
            source_size: size,
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        });
    }

    let mut stills = BTreeMap::new();
    let mut images: Vec<_> = stills_by_image
        .into_values()
        .map(|(image, hash, _)| (image, hash))
        .collect();
    images.sort();
    for (image, hash) in images {
        stills.entry(hash).or_insert(Still::image(image));
    }

    let buttons: BTreeSet<(u16, u32)> = scenes
        .iter()
        .flat_map(|s| s.buttons.iter().map(move |b| (graph_card(s.id), b.id.0)))
        .collect();
    let mut dropped: BTreeMap<HotspotClass, usize> =
        HotspotClass::ALL.iter().map(|&c| (c, 0)).collect();
    for hotspot in &graph.hotspots {
        if cards.contains(&hotspot.card) && !buttons.contains(&(hotspot.card, hotspot.index.into()))
        {
            *dropped.entry(hotspot.class).or_default() += 1;
        }
    }
    let report = Report {
        stack: graph.stack.clone(),
        start: graph.start,
        scenes: scenes.len(),
        buttons: buttons.len(),
        max_buttons: scenes.iter().map(|s| s.buttons.len()).max().unwrap_or(0),
        dropped,
        dead_ends,
        state: None,
    };

    let mut disc = Disc {
        scenes,
        entry: SceneId(graph.start.into()),
        variables: Vec::new(),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    disc.sort_by_id();
    Ok(Lowering {
        disc,
        stills,
        clips: BTreeMap::new(),
        sounds: BTreeMap::new(),
        report,
    })
}

/// The card a scene was lowered from.
fn graph_card(scene: SceneId) -> u16 {
    u16::try_from(scene.0).expect("scene IDs are card IDs")
}

/// Reads image `image` of card `card`: from its `PICT` or, if there is none, its
/// `WDIB`. The hash is of the resource's bytes; the size is that of the decoded image.
pub(crate) fn read_still<R: Read + Seek>(
    archive: &mut Archive<R>,
    card: u16,
    image: u16,
) -> Result<(ImageRef, ContentHash, SourceSize), Error> {
    let tag = IMAGE_TYPES
        .into_iter()
        .find(|&tag| archive.resource(tag, image).is_some())
        .ok_or(Error::Missing {
            card,
            tag: IMAGE_TYPES[0],
            id: image,
        })?;
    let data = archive.read(tag, image)?;
    let decoded = decode_image(&data).map_err(|source| Error::Image {
        tag,
        id: image,
        source,
    })?;
    let size = SourceSize {
        width: decoded.width(),
        height: decoded.height(),
    };
    Ok((
        ImageRef { tag, id: image },
        ContentHash(Digest::of_bytes(&data).0),
        size,
    ))
}

pub(crate) fn source_rect(rect: Rect) -> SourceRect {
    SourceRect {
        left: rect.left.into(),
        top: rect.top.into(),
        right: rect.right.into(),
        bottom: rect.bottom.into(),
    }
}

/// The kind of move a hotspot's cursor stands for. With no cursor of its own a hotspot
/// shows the default cursor.
///
/// *Guess:* the default cursor is the same hand pointing up as [`Cursor::Pointer`] and
/// [`Cursor::Forward`], so a hotspot with it moves forward.
pub(crate) fn hint(cursor: Option<Cursor>) -> ButtonHint {
    match cursor.unwrap_or(Cursor::Default) {
        Cursor::Default | Cursor::Pointer | Cursor::Forward => ButtonHint::Forward,
        Cursor::TurnLeft => ButtonHint::Left,
        Cursor::TurnRight => ButtonHint::Right,
        Cursor::OpenHand | Cursor::ClosedHand => ButtonHint::Use,
        _ => ButtonHint::Other,
    }
}

impl Report {
    /// The report as JSON.
    pub fn to_json(&self) -> Json {
        let count = |n: usize| Json::UInt(n as u64);
        let dropped = self
            .dropped
            .iter()
            .fold(Json::object(), |o, (c, &n)| o.with(c.name(), count(n)));
        let json = Json::object()
            .with("stack", self.stack.as_str())
            .with("start", u32::from(self.start))
            .with("scenes", count(self.scenes))
            .with("buttons", count(self.buttons))
            .with("max_buttons", count(self.max_buttons))
            .with("dropped", dropped)
            .with(
                "dead_ends",
                Json::Array(
                    self.dead_ends
                        .iter()
                        .map(|&c| u32::from(c).into())
                        .collect(),
                ),
            );
        match &self.state {
            None => json,
            Some(state) => json.with("state", state.to_json()),
        }
    }
}

impl StateReport {
    /// The report as JSON.
    pub fn to_json(&self) -> Json {
        let count = |n: usize| Json::UInt(n as u64);
        let unlowered = self
            .unlowered
            .iter()
            .fold(Json::object(), |o, (n, &c)| o.with(n.to_string(), count(c)));
        let json = Json::object()
            .with("variables", count(self.variables))
            .with("guarded_buttons", count(self.guarded_buttons))
            .with("varying_scenes", count(self.varying_scenes))
            .with("variants", count(self.variants))
            .with("composited", count(self.composited))
            .with("zoom_copies", count(self.zoom_copies))
            .with("copies", count(self.copies))
            .with("zip_hotspots", count(self.zip_hotspots))
            .with(
                "actions",
                Json::object()
                    .with("lowered", count(self.actions_lowered))
                    .with(
                        "left",
                        self.actions_left
                            .iter()
                            .fold(Json::object(), |o, (n, &c)| o.with(*n, count(c))),
                    )
                    .with("unknown", count(self.actions_unknown)),
            )
            .with("never_enabled", count(self.never_enabled))
            .with("dead_states", count(self.dead_states))
            .with(
                "waiting",
                Json::Array(self.waiting.iter().map(|s| s.0.into()).collect()),
            )
            .with("unlowered", unlowered);
        // Only a lowering that plays movies lists them.
        if self.movies.is_empty() {
            return json;
        }
        json.with(
            "movies",
            self.movies
                .iter()
                .fold(Json::object(), |o, (m, &c)| o.with(m.as_str(), count(c))),
        )
    }
}
