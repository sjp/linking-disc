//! The movies that loop while a card is shown, as the motion of its looks: the
//! windmills, pipes and water, the fountain, the linking books' panels, Atrus seen from
//! afar, the brothers' messages and the like.
//!
//! A movie record that loops (its third word 1, `docs/formats/scripts.md`), on its own
//! or as a branch of a switch, loops on each look of its card in which it is shown: for
//! a branch, the looks in which the switch's variable picks it. The movie goes where
//! the record's first two words put it. Each look then has the movies that loop on it,
//! and looks of the same still with other movies are looks of their own
//! (`docs/lowering.md`, Looping movies). The movies the engine loops by itself, which
//! no record names, are listed here with the value that picks them (the gulls, the
//! boiler's fire and gauge, the imager's water, the end of Atrus's message in the green
//! book).

use ld_ir::ContentHash;
use ld_mohawk::{Action, Opcode};

use crate::Card;
use crate::clips::{
    ClipBackdrop, ClipLayer, ClipPart, ClipPlace, ClipSource, ClipSpan, edge, millis,
};
use crate::movie_name;
use crate::one_shots::{FORTRESS_TURN, HOLOGRAM_RISEN};

/// The switch variable that stands for no variable (*guess*).
const NO_VARIABLE: u16 = 0xFFFF;

/// A movie that loops on a look, or is held at a picture while others loop.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LoopMovie {
    /// The movie, as [`movie_name`] names it.
    pub movie: String,
    /// Its left edge on the look.
    pub left: i32,
    /// Its top edge.
    pub top: i32,
    /// The part that loops; where it is held, if `held`.
    pub span: ClipSpan,
    /// Whether it is held at the picture at the start of `span`, drawn into the look's
    /// still, rather than looping.
    pub held: bool,
}

/// The movies that loop on a card, each picked by a catalogue number's value as a
/// switch picks its branch, or always if it has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardLoop {
    /// The catalogue number that picks the movie, if any.
    pub number: Option<u16>,
    /// The movies by value; none where nothing loops.
    pub movies: Vec<Option<LoopMovie>>,
}

impl CardLoop {
    /// The movie that loops when the number has `value`, picked as a switch picks its
    /// branch: by position, a single entry by any value but 0.
    pub(crate) fn pick(&self, value: u16) -> Option<&LoopMovie> {
        match (self.number, self.movies.as_slice()) {
            (None, [first, ..]) => first.as_ref(),
            (Some(_), [only]) => only.as_ref().filter(|_| value != 0),
            (Some(_), movies) => movies.get(usize::from(value)).and_then(Option::as_ref),
            (None, []) => None,
        }
    }
}

/// The movie of a record, if it loops and plays as a clip.
fn looping(action: &Action) -> Option<LoopMovie> {
    let Action::Movie { path, words, .. } = action else {
        return None;
    };
    let movie = movie_name(path);
    if words.len() < 3 || words[2] != 1 || millis(&movie).is_none() {
        return None;
    }
    Some(LoopMovie {
        movie,
        left: edge(words[0]),
        top: edge(words[1]) + 1,
        span: ClipSpan::WHOLE,
        held: false,
    })
}

/// A movie that an `INIT` handler loops, or holds at a picture, by a catalogue number's
/// value: what the engine plays itself, which no record names.
#[derive(Clone, Copy, Debug)]
struct HandlerLoop {
    /// The archive, by file name without `.dat`.
    stack: &'static str,
    /// The card.
    card: u16,
    /// The `INIT` handler that plays it.
    handler: u16,
    /// The catalogue number whose value picks the movie.
    number: u16,
    /// The movies by value, picked as a switch picks its branch.
    movies: &'static [Option<Looped>],
}

/// A movie of a [`HandlerLoop`], at its place as `docs/media.md` (Movie positions)
/// finds it.
#[derive(Clone, Copy, Debug)]
struct Looped {
    movie: &'static str,
    left: i32,
    top: i32,
    span: ClipSpan,
    held: bool,
}

const fn looped(
    movie: &'static str,
    left: i32,
    top: i32,
    from: u32,
    to: Option<u32>,
) -> Option<Looped> {
    Some(Looped {
        movie,
        left,
        top,
        span: ClipSpan {
            from_millis: from,
            to_millis: to,
            backwards: false,
        },
        held: false,
    })
}

const fn held(movie: &'static str, left: i32, top: i32, at: u32) -> Option<Looped> {
    Some(Looped {
        movie,
        left,
        top,
        span: ClipSpan {
            from_millis: at,
            to_millis: Some(at),
            backwards: false,
        },
        held: true,
    })
}

/// The fire's part that loops while the boiler burns (var 305: the pilot lit and the
/// valve open), from 201 to 1900 of the game's 600ths of a second; with the valve shut
/// the engine loops only the pilot's flicker, under a sixth of a second, which the disc
/// leaves out.
const FIRE: (u32, Option<u32>) = (335, Some(3167));
/// The gauge's last picture, where the engine draws it while the pressure is over the
/// tree's balance (var 307); below it, its first, which the card's picture shows.
const GAUGE_FULL: u32 = 2000;

/// The movies the engine loops by itself, or holds at a picture by the state.
const HANDLER_LOOPS: &[HandlerLoop] = &[
    // Myst Island. Gulls fly over three cards while the ship is sunk (var 10 at 0), one
    // at a time, at a random place along the top on two of them (here the middle of
    // the engine's range) and at a fixed place on the right on the dock; the engine
    // waits between 13 and 30 seconds between them, where the disc flies them one
    // after another.
    HandlerLoop {
        stack: "myst",
        card: 4524,
        handler: 213,
        number: 10,
        movies: &[looped("myst/birds1", 340, 1, 0, None), None],
    },
    HandlerLoop {
        stack: "myst",
        card: 4134,
        handler: 215,
        number: 10,
        movies: &[looped("myst/birds2", 424, 1, 0, None), None],
    },
    HandlerLoop {
        stack: "myst",
        card: 4141,
        handler: 222,
        number: 10,
        movies: &[looped("myst/birds3", 275, 1, 0, None), None],
    },
    // The cabin's boiler: its fire while it burns, close up and from the door, and the
    // pressure gauge, full while the pressure is over the tree's balance.
    HandlerLoop {
        stack: "myst",
        card: 4098,
        handler: 218,
        number: 305,
        movies: &[None, looped("myst/cabfire", 240, 279, FIRE.0, FIRE.1)],
    },
    HandlerLoop {
        stack: "myst",
        card: 4098,
        handler: 218,
        number: 307,
        movies: &[None, held("myst/cabingau", 243, 97, GAUGE_FULL)],
    },
    HandlerLoop {
        stack: "myst",
        card: 4097,
        handler: 218,
        number: 305,
        movies: &[None, looped("myst/cabfirfr", 254, 244, FIRE.0, FIRE.1)],
    },
    HandlerLoop {
        stack: "myst",
        card: 4097,
        handler: 218,
        number: 307,
        movies: &[None, held("myst/cabcgfar", 254, 137, GAUGE_FULL)],
    },
    // Mechanical's fortress gears, held at the direction the fortress faces (var 5):
    // their movie holds two directions 3 s apart and loops round.
    HandlerLoop {
        stack: "mechan",
        card: 6156,
        handler: 205,
        number: 5,
        movies: &[
            held("mech/hcgears", 246, 0, 0),
            held("mech/hcgears", 246, 0, FORTRESS_TURN),
            held("mech/hcgears", 246, 0, 0),
            held("mech/hcgears", 246, 0, FORTRESS_TURN),
        ],
    },
    // Stoneship: Achenar's hologram, held where it has risen while it is on (var 29).
    HandlerLoop {
        stack: "stone",
        card: 2013,
        handler: 200,
        number: 29,
        movies: &[None, held("stone/achholo", 192, 7, HOLOGRAM_RISEN)],
    },
    // The imager, while it shows the water (var 45).
    HandlerLoop {
        stack: "myst",
        card: 4698,
        handler: 208,
        number: 45,
        movies: &[None, looped("myst/vltwater", 153, 137, 0, None)],
    },
    // Atrus's green book: once his message has played, its last part loops, of the
    // first message (var 302 at 0) or the later one; 113,200 to 116,400 and 8,800 to
    // 9,700 of the game's 600ths of a second.
    HandlerLoop {
        stack: "myst",
        card: 4168,
        handler: 221,
        number: 302,
        movies: &[
            looped("myst/atrusbk1", 314, 77, 188_667, Some(194_000)),
            looped("myst/atrusbk2", 314, 77, 14_667, Some(16_167)),
        ],
    },
];

/// The loops of `card` of `stack`: its movie records', in hotspot order, then those its
/// `INIT` handlers play.
pub(crate) fn card_loops(stack: &str, card: &Card) -> Vec<CardLoop> {
    let mut loops = record_loops(card);
    let handlers: Vec<u16> = card
        .init
        .iter()
        .flat_map(|s| &s.entries)
        .filter_map(|e| match e.opcode {
            Opcode::Handler(n) => Some(n),
            _ => None,
        })
        .collect();
    for entry in HANDLER_LOOPS
        .iter()
        .filter(|e| e.stack == stack && e.card == card.id && handlers.contains(&e.handler))
    {
        let movies = entry
            .movies
            .iter()
            .map(|m| {
                m.filter(|m| millis(m.movie).is_some()).map(|m| LoopMovie {
                    movie: m.movie.to_owned(),
                    left: m.left,
                    top: m.top,
                    span: m.span,
                    held: m.held,
                })
            })
            .collect();
        loops.push(CardLoop {
            number: Some(entry.number),
            movies,
        });
    }
    loops
}

/// The loops of `card`'s movie records, in hotspot order.
fn record_loops(card: &Card) -> Vec<CardLoop> {
    let mut loops = Vec::new();
    for hotspot in &card.hotspots {
        match &hotspot.action {
            Ok(action @ Action::Movie { .. }) => {
                if let Some(movie) = looping(action) {
                    loops.push(CardLoop {
                        number: None,
                        movies: vec![Some(movie)],
                    });
                }
            }
            Ok(Action::Switch {
                variable, branches, ..
            }) => {
                let movies: Vec<Option<LoopMovie>> = branches.iter().map(looping).collect();
                if movies.iter().any(Option::is_some) {
                    loops.push(CardLoop {
                        number: (*variable != NO_VARIABLE).then_some(*variable),
                        movies,
                    });
                }
            }
            _ => {}
        }
    }
    loops
}

/// How long a movie's part plays, in milliseconds, if its movie's length is known.
fn length(movie: &LoopMovie) -> Option<u32> {
    let whole = millis(&movie.movie)?;
    let to = movie.span.to_millis.unwrap_or(whole).min(whole);
    Some(to.saturating_sub(movie.span.from_millis.min(to)))
}

/// The clip that loops `movies` over the still `still`, and how long it lasts: one
/// movie over the still, or, for several, every one played together, each part played
/// again until the longest has played. None if nothing loops.
pub(crate) fn motion_source(still: ContentHash, movies: &[LoopMovie]) -> Option<(ClipSource, u32)> {
    let longest = movies.iter().filter_map(length).max()?.max(1);
    if let [only] = movies {
        let mut source = ClipSource::over_still(&only.movie, still, only.left, only.top);
        source.span = only.span;
        return Some((source, longest));
    }
    let mut layers = Vec::new();
    for movie in movies {
        let Some(each) = length(movie).filter(|&l| l > 0) else {
            continue;
        };
        let mut parts = Vec::new();
        let mut start = 0;
        while start < longest {
            let played = each.min(longest - start);
            parts.push(ClipPart {
                start_millis: start,
                span: ClipSpan {
                    from_millis: movie.span.from_millis,
                    to_millis: Some(movie.span.from_millis + played),
                    backwards: false,
                },
            });
            start += each;
        }
        layers.push(ClipLayer {
            movie: movie.movie.clone(),
            left: movie.left,
            top: movie.top,
            parts,
        });
    }
    let source = ClipSource {
        movie: None,
        backdrop: ClipBackdrop::Still(still),
        place: ClipPlace::Centred,
        sound: None,
        span: ClipSpan::WHOLE,
        layers,
        mixed: Vec::new(),
        cut: None,
    };
    Some((source, longest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(name: &str, held: bool) -> LoopMovie {
        LoopMovie {
            movie: name.to_owned(),
            left: 1,
            top: 2,
            span: ClipSpan::WHOLE,
            held,
        }
    }

    #[test]
    fn a_switch_s_loop_is_picked_as_its_branch_is() {
        let by_value = CardLoop {
            number: Some(46),
            movies: vec![None, Some(movie("synth/spin", false))],
        };
        assert_eq!(by_value.pick(0), None);
        assert_eq!(
            by_value.pick(1).map(|m| m.movie.as_str()),
            Some("synth/spin")
        );
        assert_eq!(by_value.pick(2), None);
        let single = CardLoop {
            number: Some(46),
            movies: vec![Some(movie("synth/spin", false))],
        };
        assert_eq!(single.pick(0), None);
        assert!(single.pick(3).is_some());
        let always = CardLoop {
            number: None,
            movies: vec![Some(movie("synth/spin", false))],
        };
        assert!(always.pick(0).is_some());
    }

    #[test]
    fn one_movie_loops_as_a_movie_over_the_still() {
        let still = ContentHash([3; 32]);
        let (source, millis) = motion_source(still, &[movie("synth/spin", false)]).unwrap();
        assert_eq!(source, ClipSource::over_still("synth/spin", still, 1, 2));
        assert_eq!(millis, 1000);
    }

    #[test]
    fn several_loop_together_until_the_longest_has_played() {
        let still = ContentHash([3; 32]);
        let movies = [movie("synth/blink", false), movie("synth/spin", false)];
        let (source, millis) = motion_source(still, &movies).unwrap();
        assert_eq!(millis, 2000);
        assert_eq!(source.layers.len(), 2);
        // The second second of the 1 s loop starts where its first ended.
        let starts: Vec<u32> = source.layers[1]
            .parts
            .iter()
            .map(|p| p.start_millis)
            .collect();
        assert_eq!(starts, [0, 1000]);
        assert_eq!(source.layers_millis(millis_of), Some(2000));
        assert!(motion_source(still, &[]).is_none());
    }

    fn millis_of(movie: &str) -> Option<u32> {
        millis(movie)
    }
}
