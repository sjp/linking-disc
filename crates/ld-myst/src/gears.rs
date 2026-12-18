//! The clock tower's gears and weight as the game draws them: with movies, held at the
//! picture of each gear's position and of the weight's step, and played in parts as a
//! lever turns them.
//!
//! The facts are the movies' own, found from their pictures (`docs/puzzles.md`, Myst
//! Island: the clock tower): each gear's movie turns its gear through its three
//! positions, a turn every half second (six pictures at twelve a second), and ends on
//! its first position again; the first picture is the position the gears start at
//! when wound up, which the disc numbers 0. The weight's movie lowers it from the top to
//! the floor in 36 pictures after its first, four for each of its nine steps. The
//! gate's movie opens the gears.
//!
//! A lever's or the reset lever's clip plays the movies together over the card's own
//! picture ([`lever_clip`], [`reset_clip`]), every gear and the weight drawn where it
//! stands, so that it starts on the look before the press and ends on the look after.

use crate::clips::{ClipLayer, ClipPart, ClipSpan};
use crate::clock::{
    ANSWER_GEARS, BOTTOM_GEAR, GEAR_VALUES, GEARS_OPEN, MIDDLE_GEAR, TOP_GEAR, WEIGHT,
    WEIGHT_BOTTOM,
};
use crate::{MOVIE_POSITIONS, MoviePlace};

/// The archive and card of the gears.
pub(crate) const STACK: &str = "myst";
pub(crate) const CARD: u16 = 4113;

/// The gears' movies, from the top.
pub(crate) const GEAR_MOVIES: [&str; 3] = ["myst/cl1wg1", "myst/cl1wg2", "myst/cl1wg3"];
/// The weight's movie.
pub(crate) const WEIGHT_MOVIE: &str = "myst/cl1wlfch";
/// The gate's movie, which opens the gears.
pub(crate) const GATE_MOVIE: &str = "myst/cl1wggat";

/// How long a gear's movie takes to turn it one position, in milliseconds.
pub(crate) const TURN: u32 = 500;

/// The picture of a gear at `position` (0 to 2), as a time in its movie.
pub(crate) const fn gear_millis(position: u16) -> u32 {
    TURN * position as u32
}

/// The picture of the weight `step` steps down (0 at the top to 9 on the floor), as a
/// time in its movie: the start of its picture `4 × step`, at twelve a second, rounded
/// up to the millisecond.
pub(crate) const fn weight_millis(step: u16) -> u32 {
    (1000 * step as u32).div_ceil(3)
}

/// The place of `movie` on the gears' card, as `MOVIE_POSITIONS` gives it.
pub(crate) fn place(movie: &str) -> (i32, i32) {
    MOVIE_POSITIONS
        .iter()
        .find_map(|p| match p.place {
            MoviePlace::Card { card, left, top } if p.movie == movie && card == CARD => {
                Some((left.into(), top.into()))
            }
            _ => None,
        })
        .expect("the gears' movies have their places")
}

/// A movie a still draws held at a picture chosen by a value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    /// The catalogue number whose value chooses the picture.
    pub number: u16,
    /// The movie.
    pub movie: &'static str,
    /// The picture for each value, as a time in the movie.
    pub millis: fn(u16) -> u32,
}

/// The movies the stills of `card` of `stack` draw held: on the gears' card, each gear
/// at its position and the weight at its step. They are drawn over the card's own
/// picture only, as the gears' open picture shows them where they open.
pub(crate) fn held(stack: &str, card: u16) -> Vec<Held> {
    if stack != STACK || card != CARD {
        return Vec::new();
    }
    let gear = |number, movie| Held {
        number,
        movie,
        millis: gear_millis,
    };
    vec![
        gear(TOP_GEAR, GEAR_MOVIES[0]),
        gear(MIDDLE_GEAR, GEAR_MOVIES[1]),
        gear(BOTTOM_GEAR, GEAR_MOVIES[2]),
        Held {
            number: WEIGHT,
            movie: WEIGHT_MOVIE,
            millis: weight_millis,
        },
    ]
}

/// A gear lever: the gear it turns with the middle one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lever {
    /// The left lever, which turns the top gear.
    Left,
    /// The right lever, which turns the bottom gear.
    Right,
}

/// The values the gears' clips are chosen by, read before and after a press: the gears
/// open, the three gears and the weight.
pub(crate) const NUMBERS: &[u16] = &[GEARS_OPEN, TOP_GEAR, MIDDLE_GEAR, BOTTOM_GEAR, WEIGHT];

/// The gears and the weight as `value` gives them: open, the gears from the top, the
/// weight's step. Open gears stand at the engine's positions with the weight on the
/// floor, whatever the values the disc keeps for them.
fn machine(value: &dyn Fn(u16) -> u16) -> (bool, [u16; 3], u16) {
    if value(GEARS_OPEN) == 1 {
        return (true, ANSWER_GEARS, WEIGHT_BOTTOM);
    }
    let gears = [TOP_GEAR, MIDDLE_GEAR, BOTTOM_GEAR].map(|n| value(n) % GEAR_VALUES);
    (false, gears, value(WEIGHT).min(WEIGHT_BOTTOM))
}

/// A gear's part turning it on from `position`, starting at `start`.
fn turn(start: u32, position: u16) -> ClipPart {
    ClipPart {
        start_millis: start,
        span: ClipSpan {
            from_millis: gear_millis(position),
            to_millis: Some(gear_millis(position) + TURN),
            backwards: false,
        },
    }
}

/// A part that holds `movie`'s picture at `millis`.
fn hold(millis: u32) -> ClipPart {
    ClipPart {
        start_millis: 0,
        span: ClipSpan {
            from_millis: millis,
            to_millis: Some(millis),
            backwards: false,
        },
    }
}

/// A part of the weight's movie from step `from` down to `to` (the floor if none),
/// starting at `start`.
fn lower(start: u32, from: u16, to: Option<u16>) -> ClipPart {
    ClipPart {
        start_millis: start,
        span: ClipSpan {
            from_millis: weight_millis(from),
            to_millis: to.map(weight_millis),
            backwards: false,
        },
    }
}

fn layer(movie: &str, parts: Vec<ClipPart>) -> ClipLayer {
    let (left, top) = place(movie);
    ClipLayer {
        movie: movie.to_owned(),
        left,
        top,
        parts,
    }
}

/// The clip a pull of `lever` plays, from the values before the press and after it:
/// none if the press is not a pull of the lever (where its button is not shown).
///
/// The lever turns its gear and the middle one a position each and lets the weight
/// down a step, all at once; held, once those movies have played the middle gear turns
/// again and the weight goes down another step. If the gears are then at the engine's
/// positions, the weight drops to the floor and the gate opens, together. The gears
/// that do not turn, and the weight between its steps, hold their pictures.
pub(crate) fn lever_clip(
    lever: Lever,
    before: &dyn Fn(u16) -> u16,
    after: &dyn Fn(u16) -> u16,
) -> Option<Vec<ClipLayer>> {
    let (open, gears, weight) = machine(before);
    if open {
        return None;
    }
    let outer = match lever {
        Lever::Left => 0,
        Lever::Right => 2,
    };
    // The middle gear's turns: one for a pull, two for a pull held.
    let ends = |turns: u16| {
        let mut end = gears;
        end[outer] = (end[outer] + 1) % GEAR_VALUES;
        end[1] = (end[1] + turns) % GEAR_VALUES;
        let opens = end == ANSWER_GEARS;
        let weight = weight + turns;
        (opens, end, weight)
    };
    let (open_after, gears_after, weight_after) = machine(after);
    let turns = (1..=2).find(|&turns| {
        let (opens, end, down) = ends(turns);
        down <= WEIGHT_BOTTOM
            && if opens {
                open_after
            } else {
                !open_after && end == gears_after && down == weight_after
            }
    })?;
    let (opens, _, _) = ends(turns);
    let mut layers = Vec::new();
    for (g, movie) in GEAR_MOVIES.into_iter().enumerate() {
        let parts = if g == outer {
            vec![turn(0, gears[g])]
        } else if g == 1 {
            (0..turns)
                .map(|k| turn(TURN * u32::from(k), (gears[1] + k) % GEAR_VALUES))
                .collect()
        } else {
            vec![hold(gear_millis(gears[g]))]
        };
        layers.push(layer(movie, parts));
    }
    let mut steps: Vec<ClipPart> = (0..turns)
        .map(|k| lower(TURN * u32::from(k), weight + k, Some(weight + k + 1)))
        .collect();
    let done = TURN * u32::from(turns);
    if opens {
        steps.push(lower(done, weight + turns, None));
    }
    layers.push(layer(WEIGHT_MOVIE, steps));
    if opens {
        layers.push(layer(
            GATE_MOVIE,
            vec![ClipPart {
                start_millis: done,
                span: ClipSpan::WHOLE,
            }],
        ));
    }
    Some(layers)
}

/// The clip the reset lever plays, from the values before the press and after it: none
/// if it does not wind the weight up.
///
/// Each gear turns on to the position it starts at, the weight is wound up to the top
/// and, if the gears were open, the gate shuts, all at once (*likely*: the engine plays
/// the movies; which way the gears turn is not in the data).
pub(crate) fn reset_clip(
    before: &dyn Fn(u16) -> u16,
    after: &dyn Fn(u16) -> u16,
) -> Option<Vec<ClipLayer>> {
    let (open, gears, weight) = machine(before);
    let (open_after, gears_after, weight_after) = machine(after);
    if open_after || gears_after != [0; 3] || weight_after != 0 || (!open && weight == 0) {
        return None;
    }
    let mut layers: Vec<ClipLayer> = GEAR_MOVIES
        .into_iter()
        .zip(gears)
        .map(|(movie, position)| {
            let part = if position == 0 {
                hold(0)
            } else {
                ClipPart {
                    start_millis: 0,
                    span: ClipSpan {
                        from_millis: gear_millis(position),
                        to_millis: Some(gear_millis(GEAR_VALUES)),
                        backwards: false,
                    },
                }
            };
            layer(movie, vec![part])
        })
        .collect();
    let wound = ClipPart {
        start_millis: 0,
        span: ClipSpan {
            from_millis: 0,
            to_millis: (weight < WEIGHT_BOTTOM).then(|| weight_millis(weight)),
            backwards: true,
        },
    };
    layers.push(layer(WEIGHT_MOVIE, vec![wound]));
    if open {
        layers.push(layer(
            GATE_MOVIE,
            vec![ClipPart {
                start_millis: 0,
                span: ClipSpan {
                    backwards: true,
                    ..ClipSpan::WHOLE
                },
            }],
        ));
    }
    Some(layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_are_the_movies_rests() {
        // At twelve pictures a second: a gear's rests are pictures 0, 6 and 12, the
        // weight's every fourth.
        let picture = |millis: u32| millis * 12 / 1000;
        assert_eq!(
            (0..3).map(|p| picture(gear_millis(p))).collect::<Vec<_>>(),
            [0, 6, 12]
        );
        let steps: Vec<u32> = (0..=9).map(|s| picture(weight_millis(s))).collect();
        assert_eq!(steps, (0..=9).map(|s| 4 * s).collect::<Vec<_>>());
        for movie in GEAR_MOVIES.into_iter().chain([WEIGHT_MOVIE, GATE_MOVIE]) {
            place(movie);
        }
    }

    /// The values of the gears' numbers: open, the gears from the top, the weight.
    fn state(open: u16, gears: [u16; 3], weight: u16) -> impl Fn(u16) -> u16 {
        move |n| match n {
            GEARS_OPEN => open,
            TOP_GEAR => gears[0],
            MIDDLE_GEAR => gears[1],
            BOTTOM_GEAR => gears[2],
            WEIGHT => weight,
            _ => 0,
        }
    }

    /// Where a layer stops: the time of the picture its last part stops on.
    fn stop(layer: &ClipLayer) -> u32 {
        let span = layer.parts.last().unwrap().span;
        if span.backwards {
            span.from_millis
        } else {
            span.to_millis.unwrap_or(u32::MAX)
        }
    }

    #[test]
    fn a_pull_turns_its_gear_and_the_middle_one_and_lets_the_weight_down() {
        let before = state(0, [0, 1, 2], 3);
        let after = state(0, [1, 2, 2], 4);
        let layers = lever_clip(Lever::Left, &before, &after).unwrap();
        let movies: Vec<&str> = layers.iter().map(|l| l.movie.as_str()).collect();
        assert_eq!(
            movies,
            [GEAR_MOVIES[0], GEAR_MOVIES[1], GEAR_MOVIES[2], WEIGHT_MOVIE]
        );
        assert_eq!(layers[0].parts, [turn(0, 0)]);
        assert_eq!(layers[1].parts, [turn(0, 1)]);
        assert_eq!(layers[2].parts, [hold(gear_millis(2))]);
        assert_eq!(layers[3].parts, [lower(0, 3, Some(4))]);
        // Each stops where the still after the press draws it.
        assert_eq!(stop(&layers[0]), gear_millis(1));
        assert_eq!(stop(&layers[1]), gear_millis(2));
        assert_eq!(stop(&layers[2]), gear_millis(2));
        assert_eq!(stop(&layers[3]), weight_millis(4));
        assert_eq!((layers[0].left, layers[0].top), place(GEAR_MOVIES[0]));
        // Not the other lever's press, nor a press that does nothing.
        assert!(lever_clip(Lever::Right, &before, &after).is_none());
        assert!(lever_clip(Lever::Left, &before, &before).is_none());
    }

    #[test]
    fn a_pull_held_turns_the_middle_gear_again_and_may_open_the_gears() {
        // Held from the right: the middle gear turns twice, round past its last
        // position, and the weight goes down two steps.
        let before = state(0, [0, 2, 0], 1);
        let after = state(0, [0, 1, 1], 3);
        let layers = lever_clip(Lever::Right, &before, &after).unwrap();
        assert_eq!(layers[1].parts, [turn(0, 2), turn(TURN, 0)]);
        assert_eq!(layers[2].parts, [turn(0, 0)]);
        assert_eq!(
            layers[3].parts,
            [lower(0, 1, Some(2)), lower(TURN, 2, Some(3))]
        );
        assert_eq!(layers.len(), 4);
        // Held from the left at one turn short of the answer: once the movies have
        // played, the weight drops to the floor and the gate opens, together.
        let before = state(0, [1, 0, 1], 2);
        let opened = state(1, [0, 0, 0], 0);
        let layers = lever_clip(Lever::Left, &before, &opened).unwrap();
        assert_eq!(layers[0].parts, [turn(0, 1)]);
        assert_eq!(layers[1].parts, [turn(0, 0), turn(TURN, 1)]);
        assert_eq!(
            layers[3].parts,
            [
                lower(0, 2, Some(3)),
                lower(TURN, 3, Some(4)),
                lower(2 * TURN, 4, None)
            ]
        );
        assert_eq!(layers[4].movie, GATE_MOVIE);
        assert_eq!(
            layers[4].parts,
            [ClipPart {
                start_millis: 2 * TURN,
                span: ClipSpan::WHOLE
            }]
        );
        // The weight cannot go below the floor.
        let low = state(0, [0, 0, 0], 8);
        assert!(lever_clip(Lever::Left, &low, &state(0, [1, 2, 0], 10)).is_none());
    }

    #[test]
    fn the_reset_lever_winds_the_weight_up_and_turns_the_gears_back() {
        let start = state(0, [0, 0, 0], 0);
        let layers = reset_clip(&state(0, [2, 0, 1], 5), &start).unwrap();
        assert_eq!(layers.len(), 4);
        assert_eq!(layers[1].parts, [hold(0)]);
        assert_eq!(layers[0].parts[0].span.from_millis, gear_millis(2));
        assert_eq!(layers[0].parts[0].span.to_millis, Some(3 * TURN));
        assert_eq!(
            layers[3].parts[0].span,
            ClipSpan {
                from_millis: 0,
                to_millis: Some(weight_millis(5)),
                backwards: true
            }
        );
        // Open, from the engine's positions and the floor, shutting the gate.
        let layers = reset_clip(&state(1, [0, 0, 0], 0), &start).unwrap();
        assert_eq!(layers.len(), 5);
        assert_eq!(
            layers[2].parts[0].span.from_millis,
            gear_millis(ANSWER_GEARS[2])
        );
        assert_eq!(layers[3].parts[0].span.to_millis, None);
        assert!(layers[4].parts[0].span.backwards);
        // Nothing to wind up.
        assert!(reset_clip(&start, &start).is_none());
    }
}
