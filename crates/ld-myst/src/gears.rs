//! The clock tower's gears and weight as the game draws them: with movies, held at the
//! picture of each gear's position and of the weight's step, and played in parts as a
//! lever turns them.
//!
//! The facts are the movies' own, found from their pictures (`docs/puzzles.md`, Myst
//! Island: the clock tower): each gear's movie turns its gear through its three
//! positions, a turn every half second (six pictures at twelve a second), and ends on
//! its first position again; the first picture is the position the gears start at
//! when wound up, which the disc numbers 0. The weight's movie lowers it from the top to
//! the floor in 36 pictures after its first, four for each of its nine steps.

use crate::clock::{BOTTOM_GEAR, MIDDLE_GEAR, TOP_GEAR, WEIGHT};
use crate::{MOVIE_POSITIONS, MoviePlace};

/// The archive and card of the gears.
pub(crate) const STACK: &str = "myst";
pub(crate) const CARD: u16 = 4113;

/// The gears' movies, from the top.
pub(crate) const GEAR_MOVIES: [&str; 3] = ["myst/cl1wg1", "myst/cl1wg2", "myst/cl1wg3"];
/// The weight's movie.
pub(crate) const WEIGHT_MOVIE: &str = "myst/cl1wlfch";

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
        for movie in GEAR_MOVIES.into_iter().chain([WEIGHT_MOVIE]) {
            place(movie);
        }
    }
}
