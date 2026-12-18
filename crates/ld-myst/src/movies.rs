//! Where the movies go that no movie hotspot names.
//!
//! A movie hotspot names its movie and carries its place on the card
//! (`docs/formats/scripts.md`). The other movies are played by the engine itself: by an
//! age's handlers, on the cards that call them, and the opening and the fly-bys full
//! screen. The engine holds where each goes, so the archives do not; this table gives
//! it as plain facts in our own form, found by matching each movie's first and last
//! pictures against its card's stills (the `debug movie-positions` command), and
//! checked by eye. `docs/media.md` (Movie positions) describes how.

/// Where a movie plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoviePlace {
    /// Over a card's picture, with the movie's top left corner at `left`, `top` in the
    /// picture's pixels (which may be off the picture: the part outside is not seen).
    Card {
        /// The card it plays on: the card whose handler or script plays it.
        card: u16,
        /// The movie's left edge on the picture.
        left: i16,
        /// The movie's top edge on the picture.
        top: i16,
    },
    /// On the card, at a place the engine chooses each time, which the data does not
    /// give: see the entry's comment.
    Unsettled {
        /// The card it plays on.
        card: u16,
    },
    /// Full screen, centred on black, when the card is shown.
    FullScreen {
        /// The card that plays it.
        card: u16,
    },
    /// Full screen, centred on black, on linking into the age of the entry's stack.
    FlyBy,
}

/// One place a movie plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoviePosition {
    /// The movie: its path under `qtw/`, in lower case, without `.mov` (`myst/libelev`,
    /// `myst flyby`).
    pub movie: &'static str,
    /// The archive of the card it plays on, or of the age a fly-by leads into, by file
    /// name without `.dat`.
    pub stack: &'static str,
    /// Where it plays.
    pub place: MoviePlace,
}

/// The movie a path of a movie hotspot names, as [`MoviePosition::movie`] names it:
/// `/qtw/Myst/Flystone.mov` and `\qtw\myst\flystone` are both `myst/flystone`.
pub fn movie_name(path: &str) -> String {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("qtw/").unwrap_or(path);
    path.strip_suffix(".mov").unwrap_or(path).to_owned()
}

const fn at(
    movie: &'static str,
    stack: &'static str,
    card: u16,
    left: i16,
    top: i16,
) -> MoviePosition {
    MoviePosition {
        movie,
        stack,
        place: MoviePlace::Card { card, left, top },
    }
}

const fn unsettled(movie: &'static str, stack: &'static str, card: u16) -> MoviePosition {
    MoviePosition {
        movie,
        stack,
        place: MoviePlace::Unsettled { card },
    }
}

const fn full_screen(movie: &'static str, stack: &'static str, card: u16) -> MoviePosition {
    MoviePosition {
        movie,
        stack,
        place: MoviePlace::FullScreen { card },
    }
}

const fn fly_by(movie: &'static str, age: &'static str) -> MoviePosition {
    MoviePosition {
        movie,
        stack: age,
        place: MoviePlace::FlyBy,
    }
}

/// The Selenitic maze runner's window on the cockpit (card 1191), where every move's
/// movie plays: the image list that draws the window's view puts it here.
pub(crate) const MAZE_WINDOW: (i16, i16) = (200, 26);
const MAZE: u16 = 1191;

const fn maze(movie: &'static str) -> MoviePosition {
    at(movie, "selen", MAZE, MAZE_WINDOW.0, MAZE_WINDOW.1)
}

/// Every place of every movie that no movie hotspot names, by archive and movie.
pub const MOVIE_POSITIONS: &[MoviePosition] = &[
    // The opening, played full screen one after another by the intro's first card.
    full_screen("intro/cyanlogo", "intro", 1),
    full_screen("intro/broder", "intro", 1),
    full_screen("intro/intro", "intro", 1),
    // The fly-bys, played full screen on linking into their age (decision 0004).
    fly_by("myst flyby", "myst"),
    fly_by("channelwood flyby", "channel"),
    fly_by("selenitic flyby", "selen"),
    fly_by("stoneship flyby", "stone"),
    fly_by("mech age flyby", "mechan"),
    // Myst Island.
    at("myst/atrusbk1", "myst", 4168, 314, 77),
    at("myst/atrusbk2", "myst", 4168, 314, 77),
    // The gulls fly where the engine chooses at random (handlers 213 and 222), or in a
    // fixed place on the right that only the engine holds (215); their pictures are a
    // flat sky with a few birds, which matches nothing on the stills.
    unsettled("myst/birds1", "myst", 4524),
    unsettled("myst/birds2", "myst", 4134),
    unsettled("myst/birds3", "myst", 4141),
    at("myst/cabcgfar", "myst", 4097, 254, 137),
    at("myst/cabfire", "myst", 4098, 240, 279),
    at("myst/cabfirfr", "myst", 4097, 254, 244),
    at("myst/cabingau", "myst", 4098, 243, 97),
    at("myst/cl1wg1", "myst", 4113, 224, 50),
    at("myst/cl1wg2", "myst", 4113, 224, 82),
    at("myst/cl1wg3", "myst", 4113, 224, 109),
    at("myst/cl1wggat", "myst", 4113, 195, 226),
    at("myst/cl1wlfch", "myst", 4113, 124, 0),
    at("myst/fpin", "myst", 4162, 167, 5),
    at("myst/fpout", "myst", 4166, 167, 5),
    at("myst/gar4wbf1", "myst", 4256, 192, 155),
    at("myst/gears", "myst", 4006, 305, 34),
    // The library elevator's window. `libelev` is played by nothing in the archives,
    // and is taken to be unused; its first picture is the window at the bottom.
    at("myst/libelev", "myst", 4379, 216, 78),
    at("myst/libup", "myst", 4379, 216, 78),
    at("myst/libup", "myst", 4383, 216, 78),
    at("myst/libdown", "myst", 4451, 216, 78),
    at("myst/libdown", "myst", 4452, 216, 78),
    // The Selenitic fly-by in the rocket's porthole.
    at("myst/selenbok", "myst", 4530, 222, 49),
    at("myst/vltmntn", "myst", 4698, 159, 97),
    // Channelwood.
    at("channel/bridge", "channel", 3161, 292, 204),
    // The holograms, over the picture of the projector (3334) that the script draws
    // first.
    at("channel/holoalgh", "channel", 3531, 139, 65),
    at("channel/holoamth", "channel", 3531, 127, 74),
    at("channel/holoasir", "channel", 3531, 139, 65),
    at("channel/holosmsg", "channel", 3531, 127, 46),
    at("channel/monalgh", "channel", 3012, 227, 71),
    at("channel/monamth", "channel", 3012, 227, 71),
    at("channel/monasirs", "channel", 3012, 227, 71),
    at("channel/monsmsg", "channel", 3012, 226, 69),
    at("channel/pipebrid", "channel", 3225, 267, 171),
    at("channel/welev1dn", "channel", 3246, 214, 107),
    at("channel/welev1up", "channel", 3247, 214, 107),
    at("channel/welev2dn", "channel", 3256, 215, 118),
    at("channel/welev2up", "channel", 3252, 215, 118),
    at("channel/welev3dn", "channel", 3262, 213, 99),
    at("channel/welev3up", "channel", 3259, 213, 99),
    // Selenitic: the maze runner's moves.
    maze("selen/backa1"),
    maze("selen/backe1"),
    maze("selen/backf0"),
    maze("selen/backf1"),
    maze("selen/backl0"),
    maze("selen/backl1"),
    maze("selen/backo0"),
    maze("selen/backo1"),
    maze("selen/backp0"),
    maze("selen/backp1"),
    maze("selen/backr0"),
    maze("selen/backr1"),
    maze("selen/backs0"),
    maze("selen/backs1"),
    maze("selen/forwa1"),
    maze("selen/forwe0"),
    maze("selen/forwf0"),
    maze("selen/forwf1"),
    maze("selen/forwl0"),
    maze("selen/forwl1"),
    maze("selen/forwo0"),
    maze("selen/forwo1"),
    maze("selen/forwp0"),
    maze("selen/forwp1"),
    maze("selen/forwr0"),
    maze("selen/forwr1"),
    maze("selen/forws0"),
    maze("selen/forws1"),
    maze("selen/left00"),
    maze("selen/left01"),
    maze("selen/left10"),
    maze("selen/left11"),
    maze("selen/right00"),
    maze("selen/right01"),
    maze("selen/right10"),
    maze("selen/right11"),
    // Stoneship.
    at("stone/bkroom", "stone", 2080, 159, 99),
    at("stone/ligspig", "stone", 2132, 97, 267),
    at("stone/openloc", "stone", 2143, 187, 72),
    at("stone/tunadown", "stone", 2247, 218, 150),
    at("stone/tunaup", "stone", 2251, 149, 161),
    at("stone/tuncdown", "stone", 2285, 166, 150),
    at("stone/tuncup", "stone", 2289, 259, 161),
    // Mechanical. The elevator's window: the same place on the three cards.
    at("mech/ewindow", "mechan", 6119, 253, 0),
    at("mech/ewindow", "mechan", 6120, 253, 0),
    at("mech/ewindow", "mechan", 6327, 253, 0),
    // The ride down from the fortress, over the picture (6339) the script draws first.
    at("mech/hcelev", "mechan", 6156, 206, 39),
    at("mech/hhstairs", "mechan", 6159, 174, 222),
    // The elevator rotation's cog: two lines of the movie are above the picture.
    at("mech/lwrgear2", "mechan", 6180, 149, -2),
    at("mech/lwrgears", "mechan", 6180, 149, -2),
    // The staircase opening, played from the code lock (6267) over the picture of the
    // staircase (6264), the card it then goes to.
    at("mech/sstairs", "mechan", 6267, 199, 109),
    // D'ni: Atrus at his desk.
    at("dunny/atr1nopg", "dunny", 5014, 219, 78),
    at("dunny/atr1page", "dunny", 5014, 215, 77),
    at("dunny/atrus2", "dunny", 5014, 215, 78),
    at("dunny/atrwrite", "dunny", 5014, 215, 78),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn each_fly_by_plays_full_screen_on_linking_into_its_age() {
        let fly_bys: BTreeSet<(&str, &str)> = MOVIE_POSITIONS
            .iter()
            .filter(|e| e.place == MoviePlace::FlyBy)
            .map(|e| (e.movie, e.stack))
            .collect();
        assert_eq!(
            fly_bys,
            BTreeSet::from([
                ("channelwood flyby", "channel"),
                ("mech age flyby", "mechan"),
                ("myst flyby", "myst"),
                ("selenitic flyby", "selen"),
                ("stoneship flyby", "stone"),
            ])
        );
    }

    #[test]
    fn a_movie_has_one_place_per_card() {
        let mut seen = BTreeSet::new();
        for entry in MOVIE_POSITIONS {
            let card = match entry.place {
                MoviePlace::Card { card, .. }
                | MoviePlace::FullScreen { card }
                | MoviePlace::Unsettled { card } => Some(card),
                MoviePlace::FlyBy => None,
            };
            assert!(seen.insert((entry.movie, card)), "{} twice", entry.movie);
        }
    }

    #[test]
    fn the_maze_s_moves_all_play_in_the_window() {
        let moves = MOVIE_POSITIONS
            .iter()
            .filter(|e| e.movie.starts_with("selen/") && e.place == maze(e.movie).place)
            .count();
        assert_eq!(moves, 36);
    }

    #[test]
    fn hotspot_paths_name_movies_as_the_table_does() {
        assert_eq!(movie_name("/qtw/Myst/Flystone.mov"), "myst/flystone");
        assert_eq!(movie_name("\\qtw\\intro\\intro2"), "intro/intro2");
        assert_eq!(movie_name("qtw/myst flyby.mov"), "myst flyby");
    }
}
