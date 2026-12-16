//! The movies played as clips: a movie hotspot whose movie is listed here becomes a
//! clip of its card's scene.
//!
//! A movie hotspot that starts its movie when the card is shown (its sixth word 1,
//! `docs/formats/scripts.md`) plays it as the card's motion if it loops (its third word
//! 1), over each of the card's looks; otherwise once, over the card's own look, each
//! time play arrives on the card. The movie goes where the hotspot's first two words
//! put it. The kinds of the game's movies are lowered one at a time, each as its rules
//! are written (`docs/lowering.md`, Clips); until then only the synthetic test disc's
//! own movies, under `qtw/synth/`, which no edition of the game has, are listed.

use std::collections::BTreeMap;

use ld_cache::Digest;
use ld_ir::{Clip, ContentHash, Disc, MediaKind, MediaRef, Scene};
use ld_mohawk::Action;

use crate::{Stack, movie_name};

/// A movie that plays as a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipMovie {
    /// The movie, as [`movie_name`] names it.
    pub movie: &'static str,
    /// How long it plays, in milliseconds.
    pub millis: u32,
}

/// The movies played as clips.
pub const CLIP_MOVIES: &[ClipMovie] = &[
    // The synthetic test disc's: a 2 s movie played on arriving at a card, and a 1 s
    // loop.
    ClipMovie {
        movie: "synth/blink",
        millis: 2000,
    },
    ClipMovie {
        movie: "synth/spin",
        millis: 1000,
    },
];

/// How the media stage makes a clip: a movie composited over a still at a place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClipSource {
    /// The movie, as [`movie_name`] names it: `qtw/<movie>.mov` in any case.
    pub movie: String,
    /// The still it plays over, as the lowering's stills name it.
    pub still: ContentHash,
    /// The movie's left edge on the still, in the still's pixels.
    pub left: i32,
    /// The movie's top edge.
    pub top: i32,
}

impl ClipSource {
    /// The clip's name: the SHA-256 of a text listing what it is made from.
    pub fn hash(&self) -> ContentHash {
        let text = format!(
            "clip\nmovie {}\nstill {}\nat {} {}\n",
            self.movie, self.still, self.left, self.top
        );
        ContentHash(Digest::of_bytes(text.as_bytes()).0)
    }
}

/// A movie hotspot's word for an edge: signed, with 10,000 added on some records.
fn edge(word: u16) -> i32 {
    let value = i32::from(word as i16);
    if value >= 10_000 {
        value - 10_000
    } else {
        value
    }
}

/// Gives the scenes of `disc`, lowered from `stack`, the clips of their cards' movie
/// hotspots, and returns how to make each.
pub(crate) fn lower_clips(stack: &Stack, disc: &mut Disc) -> BTreeMap<ContentHash, ClipSource> {
    let mut sources = BTreeMap::new();
    for scene in &mut disc.scenes {
        let card = (scene.id.0 & 0xffff) as u16;
        let Some(card) = stack.cards.get(&card) else {
            continue;
        };
        for hotspot in &card.hotspots {
            let Ok(Action::Movie { path, words, .. }) = &hotspot.action else {
                continue;
            };
            let movie = movie_name(path);
            let Some(listed) = CLIP_MOVIES.iter().find(|m| m.movie == movie) else {
                continue;
            };
            if words.len() < 6 || words[5] != 1 {
                continue;
            }
            let (left, top) = (edge(words[0]), edge(words[1]) + 1);
            let mut clip = |still: MediaRef| {
                let source = ClipSource {
                    movie: movie.clone(),
                    still: still.hash,
                    left,
                    top,
                };
                let hash = source.hash();
                sources.insert(hash, source);
                Clip {
                    media: MediaRef {
                        hash,
                        kind: MediaKind::Clip,
                    },
                    millis: listed.millis,
                }
            };
            if words[2] == 1 {
                let Scene {
                    still,
                    motion,
                    variants,
                    ..
                } = scene;
                *motion = Some(clip(*still));
                for v in variants {
                    v.motion = Some(clip(v.still));
                }
            } else {
                scene.clips.push(clip(scene.still));
            }
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_signed_and_lose_the_ten_thousand() {
        assert_eq!(edge(12), 12);
        assert_eq!(edge(65_535), -1);
        assert_eq!(edge(10_216), 216);
    }
}
