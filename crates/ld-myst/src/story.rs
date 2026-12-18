//! The game's story told in movies: the brothers' messages in their books, by the pages
//! each holds, and their endings once a brother has the fireplace page; Atrus's
//! message in the green book; his recording on the dock's imager; the recordings of
//! Channelwood's monitor and hologram; and Atrus's scene in D'ni, which decides the
//! ending.
//!
//! Each plays where the game plays it, chosen as the game chooses it. The brothers'
//! messages and endings loop while their card is shown, as their movie records say:
//! they are the motion of its looks, by the pages in the book
//! ([`loops`](crate::loops)). The others play by the same machinery as the one-shot
//! clips ([`one_shots`](crate::one_shots)): by a hotspot's buttons ([`STORY`]; the
//! imager's recording is with the imager's other pictures in
//! [`ONE_SHOTS`](crate::one_shots::ONE_SHOTS)), or by every button that arrives on a
//! card ([`ARRIVALS`]), for the movies the game starts as a card is shown; and as the
//! motion of the looks of a card that a movie loops over ([`LOOK_MOTIONS`]). In D'ni,
//! the state changes of Atrus's scene, tied in the game to points of his movies, come at
//! the ends of the clips that show them: entering the room decides the ending after the
//! movie that shows it; the hand, while Atrus asks, gives him the page and plays him
//! taking it and leaving; and while he is away it stands for the wait, playing his
//! return. The places are the movie hotspots' words, or `docs/media.md` (Movie
//! positions) for the movies the engine plays; `docs/lowering.md` (Story clips)
//! describes the design.

use std::collections::BTreeMap;

use ld_ir::{ContentHash, Disc};

use crate::Stack;
use crate::atrus::{ASKING, AWAY, NOT_DECIDED};
use crate::clips::{ClipBackdrop, ClipPlace, ClipSource, ClipSpan, millis};
use crate::lower::Still;
use crate::one_shots::{Arrival, OneShot, Over, case, hotspot, shot};
use crate::state::{ENDING, HELD_PAGE, WHITE_PAGE};

/// Where Atrus, having asked for the white page, holds out his hand and has stopped
/// talking (`dunny/atr1page`), in milliseconds: his movie up to here plays as the room
/// is entered, and its rest, from here, as the page is given.
pub(crate) const ASKED: u32 = 22_958;
/// A second later, a picture that matches the one at [`ASKED`]: Atrus waiting with his
/// hand held out loops between the two.
pub(crate) const WAITED: u32 = 23_958;

/// Every card whose story movie starts as the card is shown, by archive and card: the
/// buttons that arrive on it play it, chosen by the state before they are pressed.
pub(crate) const ARRIVALS: &[Arrival] = &[
    // Myst Island. Atrus's green book: his message the first time it is opened (var 302), a shorter
    // one after; after the good ending, nothing.
    Arrival {
        stack: "myst",
        card: 4168,
        cases: &[
            case(&[(ENDING, crate::state::BOOKS_GONE)], &[]),
            case(
                &[(302, 0)],
                &[shot("myst/atrusbk1", 314, 77, Over::LookOf(4168))],
            ),
            case(
                &[(302, 1)],
                &[shot("myst/atrusbk2", 314, 77, Over::LookOf(4168))],
            ),
        ],
    },
    // D'ni. Entering Atrus's room before the ending is decided: with the white page he
    // asks for it and holds out his hand; without it, he finds the player came without
    // it and goes back to writing. Each plays over the room as the ending it decides
    // shows it.
    Arrival {
        stack: "dunny",
        card: 5014,
        cases: &[
            case(
                &[(ENDING, NOT_DECIDED), (HELD_PAGE, WHITE_PAGE)],
                &[shot("dunny/atr1page", 215, 77, Over::Image(5018)).part(0, Some(ASKED))],
            ),
            case(
                &[(ENDING, NOT_DECIDED)],
                &[shot("dunny/atr1nopg", 219, 78, Over::Image(5019))],
            ),
        ],
    },
];

/// Every hotspot whose buttons play a story movie, by archive, card and hotspot.
pub(crate) const STORY: &[OneShot] = &[
    // Channelwood. The monitor's four buttons, each playing its recording.
    hotspot(
        "channel",
        3012,
        1,
        &[case(&[], &[shot("channel/monalgh", 227, 71, Over::Look)])],
    ),
    hotspot(
        "channel",
        3012,
        2,
        &[case(&[], &[shot("channel/monamth", 227, 71, Over::Look)])],
    ),
    hotspot(
        "channel",
        3012,
        3,
        &[case(&[], &[shot("channel/monasirs", 227, 71, Over::Look)])],
    ),
    hotspot(
        "channel",
        3012,
        4,
        &[case(&[], &[shot("channel/monsmsg", 226, 69, Over::Look)])],
    ),
    // The hologram, the recording the monitor last chose (var 17), full size over the
    // picture of the projector its script draws first.
    hotspot(
        "channel",
        3531,
        3,
        &[
            case(
                &[(17, 0)],
                &[shot("channel/holoalgh", 139, 65, Over::Image(3334))],
            ),
            case(
                &[(17, 1)],
                &[shot("channel/holoamth", 127, 74, Over::Image(3334))],
            ),
            case(
                &[(17, 2)],
                &[shot("channel/holoasir", 139, 65, Over::Image(3334))],
            ),
            case(
                &[(17, 3)],
                &[shot("channel/holosmsg", 127, 46, Over::Image(3334))],
            ),
        ],
    ),
    // D'ni. Atrus's hand: while he asks, giving him the page plays the rest of his
    // movie, taking it and leaving; while he is away, the wait plays his return.
    hotspot(
        "dunny",
        5014,
        1,
        &[
            case(
                &[(ENDING, ASKING)],
                &[shot("dunny/atr1page", 215, 77, Over::Look).part(ASKED, None)],
            ),
            case(
                &[(ENDING, AWAY)],
                &[shot("dunny/atrus2", 215, 78, Over::Look)],
            ),
        ],
    ),
];

/// A movie that loops as the motion of a card's looks drawn from one image.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LookMotion {
    /// The archive, by file name without `.dat`.
    pub stack: &'static str,
    /// The card.
    pub card: u16,
    /// The image the looks are drawn from.
    pub image: u16,
    /// The movie, its place and the part of it that loops.
    pub movie: &'static str,
    /// The movie's left edge on the look.
    pub left: i32,
    /// Its top edge.
    pub top: i32,
    /// The part that loops.
    pub span: ClipSpan,
}

/// Every look that a story movie loops over: Atrus in his room, holding out his hand
/// while he asks for the page, and writing once the ending is decided either way.
pub(crate) const LOOK_MOTIONS: &[LookMotion] = &[
    LookMotion {
        stack: "dunny",
        card: 5014,
        image: 5018,
        movie: "dunny/atr1page",
        left: 215,
        top: 77,
        span: ClipSpan {
            from_millis: ASKED,
            to_millis: Some(WAITED),
            backwards: false,
        },
    },
    LookMotion {
        stack: "dunny",
        card: 5014,
        image: 5019,
        movie: "dunny/atrwrite",
        left: 215,
        top: 78,
        span: ClipSpan::WHOLE,
    },
];

/// Gives the looks of `disc`'s scenes, lowered from `stack` with the stills `stills`,
/// the motions [`LOOK_MOTIONS`] lists for them, and returns how to make each clip.
/// Movies whose length [`millis`] does not know are left out.
pub(crate) fn lower_look_motions(
    stack: &Stack,
    disc: &mut Disc,
    stills: &BTreeMap<ContentHash, Still>,
) -> BTreeMap<ContentHash, ClipSource> {
    let mut sources = BTreeMap::new();
    for entry in LOOK_MOTIONS.iter().filter(|e| e.stack == stack.name) {
        let Some(whole) = millis(entry.movie) else {
            continue;
        };
        let to = entry.span.to_millis.unwrap_or(whole).min(whole);
        let length = to.saturating_sub(entry.span.from_millis).max(1);
        let mut motion = |still: ContentHash| {
            let drawn = stills.get(&still).is_some_and(|s| s.base.id == entry.image);
            drawn.then(|| {
                let source = ClipSource {
                    movie: Some(entry.movie.to_owned()),
                    backdrop: ClipBackdrop::Still(still),
                    place: ClipPlace::At {
                        left: entry.left,
                        top: entry.top,
                    },
                    sound: None,
                    span: entry.span,
                    layers: Vec::new(),
                    mixed: Vec::new(),
                    cut: None,
                };
                let clip = source.clip(length);
                sources.insert(clip.media.hash, source);
                clip
            })
        };
        for scene in &mut disc.scenes {
            if (scene.id.0 & 0xFFFF) as u16 != entry.card {
                continue;
            }
            if let Some(clip) = motion(scene.still.hash) {
                scene.motion = Some(clip);
            }
            for v in &mut scene.variants {
                if let Some(clip) = motion(v.still.hash) {
                    v.motion = Some(clip);
                }
            }
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MOVIE_POSITIONS;
    use crate::MoviePlace;
    use std::collections::BTreeSet;

    /// Every story movie played by a button, on arrival or as a look's motion here:
    /// Atrus's green book's two, the imager's, Channelwood's eight recordings and Atrus's
    /// four in D'ni. The brothers' 16 loop as their movie records say.
    const STORY_MOVIES: usize = 15;

    /// The brothers' messages and endings, which loop on their cards.
    const BROTHERS: [&str; 16] = [
        "myst/spage0",
        "myst/spage1",
        "myst/spage2",
        "myst/spage3",
        "myst/spage4",
        "myst/spage5",
        "myst/sextra",
        "myst/slose",
        "myst/apage0",
        "myst/apage1",
        "myst/apage2",
        "myst/apage3",
        "myst/apage4",
        "myst/apage5",
        "myst/aextra",
        "myst/alose",
    ];

    #[test]
    fn the_brothers_messages_have_their_lengths() {
        for movie in BROTHERS {
            assert!(millis(movie).is_some(), "{movie} has no length");
        }
    }

    #[test]
    fn every_story_movie_is_played_and_has_its_length() {
        let mut movies = BTreeSet::new();
        let cases = STORY
            .iter()
            .flat_map(|e| e.cases)
            .chain(ARRIVALS.iter().flat_map(|e| e.cases))
            .chain(
                crate::one_shots::ONE_SHOTS
                    .iter()
                    .flat_map(|e| e.cases)
                    .filter(|c| c.shots.iter().any(|s| s.movie == "myst/vltatrus")),
            );
        for case in cases {
            for s in case.shots {
                assert!(millis(s.movie).is_some(), "{} has no length", s.movie);
                movies.insert(s.movie);
            }
        }
        for m in LOOK_MOTIONS {
            assert!(millis(m.movie).is_some(), "{} has no length", m.movie);
            movies.insert(m.movie);
        }
        assert_eq!(movies.len(), STORY_MOVIES, "{movies:?}");
    }

    #[test]
    fn handler_movies_play_where_they_were_found() {
        let shots = STORY
            .iter()
            .flat_map(|e| e.cases)
            .chain(ARRIVALS.iter().flat_map(|e| e.cases))
            .flat_map(|c| c.shots)
            .map(|s| (s.movie, s.left, s.top))
            .chain(LOOK_MOTIONS.iter().map(|m| (m.movie, m.left, m.top)));
        for (movie, left, top) in shots {
            let places: Vec<(i32, i32)> = MOVIE_POSITIONS
                .iter()
                .filter(|p| p.movie == movie)
                .filter_map(|p| match p.place {
                    MoviePlace::Card { left, top, .. } => Some((left.into(), top.into())),
                    _ => None,
                })
                .collect();
            if !places.is_empty() {
                assert!(places.contains(&(left, top)), "{movie}");
            }
        }
    }

    #[test]
    fn atrus_waits_inside_his_first_movie() {
        let whole = millis("dunny/atr1page").unwrap();
        assert!(ASKED < WAITED && WAITED < whole);
    }
}
