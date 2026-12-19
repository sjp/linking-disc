//! The movies the game plays once when a hotspot is used, ending on the look the hotspot
//! leaves: the rides (the library elevator, Channelwood's elevators, Mechanical's
//! elevator), doors, stairs and bridges, the fireplace and the bookcase, the clock
//! tower's gears, the imager's pictures, the chest and its key, the snake box.
//!
//! [`ONE_SHOTS`] says, for each hotspot that plays one, which clips its buttons play,
//! chosen by values the card reads before the press, and what each plays over: the look
//! of a card in the state the press leaves, or a picture the game's script draws first.
//! Where the clips, or the looks they end on, differ between states that one button is
//! shown in, the button becomes one copy per set of clips, each shown in its states, so
//! that every clip ends on the look the player then sees. A hotspot that changes nothing
//! (a box that only plays its movie) gets a button of its own that plays the clips and
//! shows the card again. A machine whose parts move together, each drawn by a movie
//! (the clock tower's gears and weight), has its clip worked out from its state before
//! and after the press instead ([`Composed`]): its movies played together, each where
//! it stands. The same machinery plays the story's movies
//! ([`story`](crate::story)), also on every button that arrives on a card whose movie
//! starts as it is shown ([`Arrival`]). The place, part and way of each movie are plain facts: the
//! places as `docs/media.md` (Movie positions) finds them, the parts of the movies that
//! hold two moves where their scripts give them (in the game's 600ths of a second) or
//! where their pictures turn back, as `docs/lowering.md` (One-shot clips) describes.

use std::collections::{BTreeMap, BTreeSet};

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Clip, Condition, ContentHash, Disc, Scene, SceneId,
    SourceRect, VariableId,
};

use crate::Stack;
use crate::clips::{ClipBackdrop, ClipLayer, ClipPlace, ClipSound, ClipSource, ClipSpan, millis};
use crate::gears;
use crate::lower_state::BUTTON_ID_STEP;
use crate::state::{Read, StateModel, Tri, factor, in_set};

/// The most combinations of values a button's clips may be chosen over.
const MAX_COMBINATIONS: usize = 1 << 16;

/// A hotspot that plays clips once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OneShot {
    /// The archive, by file name without `.dat`.
    pub stack: &'static str,
    /// The card.
    pub card: u16,
    /// The hotspot's position in the card's list as the archive gives it.
    pub hotspot: u16,
    /// Whether the hotspot gets a button of its own where none of its buttons is shown:
    /// for a hotspot that only plays a movie, which the lowering leaves without one.
    pub own_button: bool,
    /// What its buttons play: the first case that holds.
    pub cases: &'static [Case],
    /// What its buttons play, worked out from the state, in place of cases.
    pub composed: Option<Composed>,
}

/// The clips a hotspot's buttons play worked out from the values before and after the
/// press: for a machine whose parts the game draws with a movie each, the parts' movies
/// played together over the card's own picture, each where it stands; or a list of
/// movies and sounds that an engine's table gives by the state.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Composed {
    /// The catalogue numbers it is worked out from, read as the card reads them.
    pub numbers: &'static [u16],
    /// How the clips are worked out.
    pub made: Compose,
    /// Whether the button gets a copy for each state it plays clips in, rather than one
    /// for each set of clips: for clips that follow a state whose every value the card
    /// shows a look of its own for (the maze runner's position), where a condition on
    /// one value is far shorter than one on the scattered values that share clips.
    pub apart: bool,
}

/// How a [`Composed`] clip is worked out.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Compose {
    /// One clip of movies played together.
    Layers(ComposeLayers),
    /// Clips one after another.
    Pieces(ComposePieces),
}

/// The clips a [`Compose::Pieces`] plays, from the values before the press and after
/// it; none where the button plays nothing.
pub(crate) type ComposePieces = fn(Values<'_>, Values<'_>) -> Vec<Piece>;

/// One clip of a [`Compose::Pieces`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum Piece {
    /// A movie.
    Shot(Shot),
    /// A sound resource of the archive, by the ID scripts name it by, held over a look
    /// for as long as it plays.
    Sound {
        /// The sound.
        id: u16,
        /// What it plays over: a look.
        over: Over,
    },
}

/// The clips a button plays from the values of variables before the press and after
/// its effects ([`copies`]).
pub(crate) type ClipsIn<'a> =
    dyn FnMut(&dyn Fn(VariableId) -> u16, &dyn Fn(VariableId) -> u16) -> Vec<Clip> + 'a;

/// The values of catalogue numbers, as a composed clip reads them.
pub(crate) type Values<'a> = &'a dyn Fn(u16) -> u16;

/// The movies of a composed clip, from the values before the press and after it.
pub(crate) type ComposeLayers = fn(Values<'_>, Values<'_>) -> Option<Vec<ClipLayer>>;

/// The clips a hotspot's button plays when its case holds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Case {
    /// The catalogue numbers the card reads before the press, each with the value it
    /// must have.
    pub when: &'static [(u16, u16)],
    /// The card the button must go to, if it matters.
    pub to: Option<u16>,
    /// The clips, in order.
    pub shots: &'static [Shot],
}

/// One movie a button plays.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shot {
    /// The movie, as [`movie_name`](crate::movie_name) names it.
    pub movie: &'static str,
    /// The movie's top left corner on what it plays over.
    pub left: i32,
    /// The top edge.
    pub top: i32,
    /// What it plays over.
    pub over: Over,
    /// The part of the movie it plays, and which way.
    pub span: ClipSpan,
}

/// What a movie plays over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Over {
    /// The look of the button's own card, in the state the press leaves.
    Look,
    /// The look of another card, in the state the press leaves: the card the button
    /// goes to.
    LookOf(u16),
    /// An image of the archive, which the game's script draws before the movie.
    Image(u16),
    /// The picture the button's card shows by default, its own.
    Picture,
    /// The look of the scene the button arrives on (its own, if it stays), in the
    /// state the press leaves.
    Arrival,
}

pub(crate) const fn case(when: &'static [(u16, u16)], shots: &'static [Shot]) -> Case {
    Case {
        when,
        to: None,
        shots,
    }
}

const fn going(to: u16, shots: &'static [Shot]) -> Case {
    Case {
        when: &[],
        to: Some(to),
        shots,
    }
}

pub(crate) const fn shot(movie: &'static str, left: i32, top: i32, over: Over) -> Shot {
    Shot {
        movie,
        left,
        top,
        over,
        span: ClipSpan::WHOLE,
    }
}

impl Shot {
    /// The movie from `from` to `to` milliseconds (its end if `None`).
    pub(crate) const fn part(self, from: u32, to: Option<u32>) -> Shot {
        Shot {
            span: ClipSpan {
                from_millis: from,
                to_millis: to,
                backwards: self.span.backwards,
            },
            ..self
        }
    }

    /// The movie backwards.
    const fn backwards(self) -> Shot {
        Shot {
            span: ClipSpan {
                backwards: true,
                ..self.span
            },
            ..self
        }
    }
}

pub(crate) const fn hotspot(
    stack: &'static str,
    card: u16,
    hotspot: u16,
    cases: &'static [Case],
) -> OneShot {
    OneShot {
        stack,
        card,
        hotspot,
        own_button: false,
        cases,
        composed: None,
    }
}

const fn composed(
    stack: &'static str,
    card: u16,
    hotspot: u16,
    numbers: &'static [u16],
    layers: ComposeLayers,
) -> OneShot {
    OneShot {
        stack,
        card,
        hotspot,
        own_button: false,
        cases: &[],
        composed: Some(Composed {
            numbers,
            made: Compose::Layers(layers),
            apart: false,
        }),
    }
}

/// A hotspot whose buttons play clips one after another worked out from `numbers`, a
/// copy for each state ([`Composed::apart`]); with a button of its own where none of its
/// buttons is shown, if `own_button`.
pub(crate) const fn pieces(
    stack: &'static str,
    card: u16,
    hotspot: u16,
    own_button: bool,
    numbers: &'static [u16],
    pieces: ComposePieces,
) -> OneShot {
    OneShot {
        stack,
        card,
        hotspot,
        own_button,
        cases: &[],
        composed: Some(Composed {
            numbers,
            made: Compose::Pieces(pieces),
            apart: true,
        }),
    }
}

const fn own(stack: &'static str, card: u16, hotspot: u16, cases: &'static [Case]) -> OneShot {
    OneShot {
        stack,
        card,
        hotspot,
        own_button: true,
        cases,
        composed: None,
    }
}

/// Where the bridge's movie (Channelwood) turns back: raised, then lowered again.
const BRIDGE_TURN: u32 = 5125;
/// Where the pipe bridge's movie turns back: extended, then drawn in again.
const PIPE_BRIDGE_TURN: u32 = 5083;
/// Where the fortress staircase's movie (Mechanical) turns back.
const STAIRCASE_TURN: u32 = 1400;
/// Where the Myst book's movie in the cabin (Stoneship) turns back: risen from the
/// table, then sunk into it; 3400 of the game's 600ths of a second.
const BOOK_TURN: u32 = 5667;

/// The elevator window's movie in Mechanical's fortress: the shaft passing by from the
/// top to the middle, the middle to the bottom (going down), and back up again; the
/// script gives 0, 1770, 3540, 5310 and 7080 of the game's 600ths of a second.
const SHAFT: [u32; 4] = [2950, 5900, 8850, 11800];
/// The outside view of the elevator, down from the fortress and back up; 960 600ths.
const ELEVATOR_TURN: u32 = 1600;

/// Every card whose movie the game plays once as the card is shown, besides the
/// story's: the buttons that arrive on it play it.
pub(crate) const ARRIVALS: &[Arrival] = &[
    // Myst Island's garden: the butterflies, which handler 206 plays from the card's
    // movie record (hotspot 5) the first time the card is shown; the disc plays them
    // on every arrival.
    Arrival {
        stack: "myst",
        card: 4256,
        cases: &[case(
            &[],
            &[shot("myst/gar4wbf2", 192, 155, Over::LookOf(4256))],
        )],
    },
    // Mechanical's fortress simulator: its start-up movie, as the card is shown. The
    // simulation it then runs changes nothing, and its levers have no button.
    Arrival {
        stack: "mechan",
        card: 6044,
        cases: &[case(
            &[],
            &[shot("mech/holoon", 208, 1, Over::LookOf(6044))],
        )],
    },
];

/// Where Achenar's hologram (Stoneship) has risen: 400 of the game's 600ths of a
/// second.
pub(crate) const HOLOGRAM_RISEN: u32 = 667;
/// How far the fortress's gears (Mechanical) turn from one direction to the next: 1,800
/// of the game's 600ths of a second.
pub(crate) const FORTRESS_TURN: u32 = 3000;

/// Every hotspot that plays one-shot clips, by archive, card and hotspot.
pub(crate) const ONE_SHOTS: &[OneShot] = &[
    // Myst Island. The library elevator, up and down, over the pictures its scripts draw.
    hotspot(
        "myst",
        4379,
        1,
        &[case(&[], &[shot("myst/libup", 216, 78, Over::Image(4382))])],
    ),
    hotspot(
        "myst",
        4383,
        3,
        &[case(&[], &[shot("myst/libup", 216, 78, Over::Image(8383))])],
    ),
    hotspot(
        "myst",
        4451,
        1,
        &[case(
            &[],
            &[shot("myst/libdown", 216, 78, Over::Image(11160))],
        )],
    ),
    hotspot(
        "myst",
        4452,
        1,
        &[case(
            &[],
            &[shot("myst/libdown", 216, 78, Over::Image(7452))],
        )],
    ),
    // The fireplace turning into the hidden room, once its pattern is set, and back.
    hotspot(
        "myst",
        4162,
        48,
        &[going(4166, &[shot("myst/fpin", 167, 5, Over::Look)])],
    ),
    hotspot(
        "myst",
        4166,
        3,
        &[case(&[], &[shot("myst/fpout", 167, 5, Over::Image(4165))])],
    ),
    // The clock tower's button raising the gears bridge (var 12).
    hotspot(
        "myst",
        4006,
        0,
        &[case(&[(12, 0)], &[shot("myst/gears", 305, 34, Over::Look)])],
    ),
    // The gears in the clock tower: each lever turns its gear and the middle one and
    // lets the weight down, and the reset lever winds it up again, the movies of every
    // gear, the weight and the gate played together.
    composed(
        gears::STACK,
        gears::CARD,
        4,
        gears::NUMBERS,
        |before, after| gears::lever_clip(gears::Lever::Left, before, after),
    ),
    composed(
        gears::STACK,
        gears::CARD,
        3,
        gears::NUMBERS,
        |before, after| gears::lever_clip(gears::Lever::Right, before, after),
    ),
    composed(
        gears::STACK,
        gears::CARD,
        2,
        gears::NUMBERS,
        gears::reset_clip,
    ),
    // The imager's play button, by the recording selected (var 51: 0 none, 1 the
    // mountain, 2 the water, 3 Atrus's message, 4 the marker switches) and whether it is
    // on (var 1109): the mountain and the water appear as they are turned on.
    hotspot(
        "myst",
        4698,
        0,
        &[
            case(
                &[(51, 1), (1109, 0)],
                &[shot("myst/vltmntn", 159, 97, Over::Look)],
            ),
            case(
                &[(51, 2), (1109, 0)],
                &[shot("myst/vltwater", 153, 137, Over::Look)],
            ),
            case(&[(51, 3)], &[shot("myst/vltatrus", 153, 137, Over::Look)]),
            case(&[(51, 4)], &[shot("myst/vltmrkr", 162, 151, Over::Look)]),
            case(&[(51, 0)], &[shot("myst/vltblnk", 153, 137, Over::Look)]),
        ],
    ),
    // The bookcase turning (var 0), then the stairs moving as the library is seen again.
    hotspot(
        "myst",
        4366,
        0,
        &[case(
            &[(0, 1)],
            &[
                shot("myst/libtwist", 216, 92, Over::Look),
                shot("myst/lstrsdwn", 444, 148, Over::LookOf(4334)),
            ],
        )],
    ),
    hotspot(
        "myst",
        4373,
        0,
        &[case(
            &[(0, 0)],
            &[
                shot("myst/libtwirl", 209, 94, Over::Look),
                shot("myst/lstrsup", 0, 149, Over::LookOf(4348)),
            ],
        )],
    ),
    // Channelwood. The bridge by the pump (var 1), raised or lowered by its lever.
    hotspot(
        "channel",
        3161,
        1,
        &[
            case(
                &[(1, 0)],
                &[shot("channel/bridge", 292, 204, Over::Look).part(0, Some(BRIDGE_TURN))],
            ),
            case(
                &[(1, 1)],
                &[shot("channel/bridge", 292, 204, Over::Look).part(BRIDGE_TURN, None)],
            ),
        ],
    ),
    // The pipe bridge (var 6).
    hotspot(
        "channel",
        3225,
        0,
        &[
            case(
                &[(6, 0)],
                &[shot("channel/pipebrid", 267, 171, Over::Look).part(0, Some(PIPE_BRIDGE_TURN))],
            ),
            case(
                &[(6, 1)],
                &[shot("channel/pipebrid", 267, 171, Over::Look).part(PIPE_BRIDGE_TURN, None)],
            ),
        ],
    ),
    // The three elevators, up and down, each from its lever.
    hotspot(
        "channel",
        3246,
        0,
        &[case(&[], &[shot("channel/welev1dn", 214, 107, Over::Look)])],
    ),
    hotspot(
        "channel",
        3247,
        0,
        &[case(&[], &[shot("channel/welev1up", 214, 107, Over::Look)])],
    ),
    hotspot(
        "channel",
        3252,
        0,
        &[case(&[], &[shot("channel/welev2up", 215, 118, Over::Look)])],
    ),
    hotspot(
        "channel",
        3256,
        0,
        &[case(&[], &[shot("channel/welev2dn", 215, 118, Over::Look)])],
    ),
    hotspot(
        "channel",
        3259,
        0,
        &[case(&[], &[shot("channel/welev3up", 213, 99, Over::Look)])],
    ),
    hotspot(
        "channel",
        3262,
        0,
        &[case(&[], &[shot("channel/welev3dn", 213, 99, Over::Look)])],
    ),
    // The temple's pinwheel, which only moves.
    own(
        "channel",
        3338,
        1,
        &[case(&[], &[shot("channel/templalt", 135, 72, Over::Look)])],
    ),
    // The door to the stairs (var 16): its movie opens it, and backwards shuts it.
    hotspot(
        "channel",
        3385,
        1,
        &[
            case(
                &[(16, 0)],
                &[shot("channel/v19ndoor", 234, 120, Over::Look)],
            ),
            case(
                &[(16, 1)],
                &[shot("channel/v19ndoor", 234, 120, Over::Look).backwards()],
            ),
        ],
    ),
    // Stoneship. The chest in the lighthouse, by the lighthouse's picture (var 4: 0
    // flooded, 1 drained, 2 the chest floating, when its lid opens).
    own(
        "stone",
        2138,
        0,
        &[
            case(&[(4, 0)], &[shot("stone/key", 253, 250, Over::Look)]),
            case(&[(4, 1)], &[shot("stone/keydry", 253, 250, Over::Look)]),
            case(&[(4, 2)], &[shot("stone/keychest", 248, 253, Over::Look)]),
        ],
    ),
    // Sirrus's desk, which only moves.
    own(
        "stone",
        2194,
        0,
        &[case(&[], &[shot("stone/sirsdsk", 228, 0, Over::Look)])],
    ),
    // The Myst book in the cabin (var 20): risen from the table, or sunk into it.
    hotspot(
        "stone",
        2080,
        1,
        &[
            case(
                &[(20, 0)],
                &[shot("stone/bkroom", 159, 99, Over::Look).part(0, Some(BOOK_TURN))],
            ),
            case(
                &[(20, 1)],
                &[shot("stone/bkroom", 159, 99, Over::Look).part(BOOK_TURN, None)],
            ),
        ],
    ),
    hotspot(
        "stone",
        2080,
        2,
        &[case(
            &[(20, 1)],
            &[shot("stone/bkroom", 159, 99, Over::Look).part(BOOK_TURN, None)],
        )],
    ),
    // The chest's valve (var 6), opened, or shut with the movie backwards.
    hotspot(
        "stone",
        2132,
        0,
        &[
            case(&[(6, 0)], &[shot("stone/ligspig", 97, 267, Over::Look)]),
            case(
                &[(6, 1)],
                &[shot("stone/ligspig", 97, 267, Over::Look).backwards()],
            ),
        ],
    ),
    // The trapdoor's lock opening with the key.
    hotspot(
        "stone",
        2143,
        0,
        &[case(&[], &[shot("stone/openloc", 187, 72, Over::Look)])],
    ),
    // The tunnels' side doors.
    hotspot(
        "stone",
        2247,
        1,
        &[case(&[], &[shot("stone/tunadown", 218, 150, Over::Look)])],
    ),
    hotspot(
        "stone",
        2251,
        1,
        &[case(&[], &[shot("stone/tunaup", 149, 161, Over::Look)])],
    ),
    hotspot(
        "stone",
        2285,
        1,
        &[case(&[], &[shot("stone/tuncdown", 166, 150, Over::Look)])],
    ),
    hotspot(
        "stone",
        2289,
        1,
        &[case(&[], &[shot("stone/tuncup", 259, 161, Over::Look)])],
    ),
    // Achenar's hologram (card 2013): its button turns it on, playing it as far as
    // it rises (0 to 400 of the game's 600ths of a second), or off (1,800 to 2,000);
    // the slider that scrubs it while on has no button, so it stays where it rose.
    hotspot(
        "stone",
        2013,
        1,
        &[
            case(
                &[(29, 0)],
                &[shot("stone/achholo", 192, 7, Over::Look).part(0, Some(HOLOGRAM_RISEN))],
            ),
            case(
                &[(29, 1)],
                &[shot("stone/achholo", 192, 7, Over::Look).part(3000, Some(3333))],
            ),
        ],
    ),
    // The generator's handle, cranked once to charge the battery.
    hotspot(
        "stone",
        2161,
        0,
        &[case(&[], &[shot("stone/generatr", 233, 223, Over::Look)])],
    ),
    // Sirrus's cloud orbs, which spin while the pointer is over them.
    own(
        "stone",
        2205,
        0,
        &[case(&[], &[shot("stone/sirsphee", 220, 66, Over::Look)])],
    ),
    own(
        "stone",
        2207,
        0,
        &[case(&[], &[shot("stone/sirsphww", 216, 67, Over::Look)])],
    ),
    // Mechanical. The snake box, which only moves.
    own(
        "mechan",
        6043,
        2,
        &[case(&[], &[shot("mech/a_snake", 240, 132, Over::Look)])],
    ),
    // The elevator's window as it rides, over the pictures the scripts draw.
    hotspot(
        "mechan",
        6119,
        2,
        &[case(
            &[],
            &[shot("mech/ewindow", 253, 0, Over::Image(6117)).part(0, Some(SHAFT[1]))],
        )],
    ),
    hotspot(
        "mechan",
        6119,
        3,
        &[case(
            &[],
            &[shot("mech/ewindow", 253, 0, Over::Image(6117)).part(0, Some(SHAFT[0]))],
        )],
    ),
    hotspot(
        "mechan",
        6120,
        3,
        &[case(
            &[],
            &[shot("mech/ewindow", 253, 0, Over::Image(6118)).part(SHAFT[1], Some(SHAFT[3]))],
        )],
    ),
    hotspot(
        "mechan",
        6327,
        0,
        &[case(
            &[],
            &[shot("mech/ewindow", 253, 0, Over::Look).part(SHAFT[0], Some(SHAFT[1]))],
        )],
    ),
    hotspot(
        "mechan",
        6327,
        2,
        &[case(
            &[],
            &[shot("mech/ewindow", 253, 0, Over::Look).part(SHAFT[2], Some(SHAFT[3]))],
        )],
    ),
    // The elevator seen from outside, down from the fortress and back up.
    hotspot(
        "mechan",
        6156,
        3,
        &[case(
            &[],
            &[shot("mech/hcelev", 206, 39, Over::Image(6339)).part(0, Some(ELEVATOR_TURN))],
        )],
    ),
    hotspot(
        "mechan",
        6120,
        0,
        &[going(
            6151,
            &[shot("mech/hcelev", 206, 39, Over::Image(6335)).part(ELEVATOR_TURN, None)],
        )],
    ),
    // The fortress staircase (var 10).
    hotspot(
        "mechan",
        6159,
        1,
        &[
            case(
                &[(10, 0)],
                &[shot("mech/hhstairs", 174, 222, Over::Look).part(0, Some(STAIRCASE_TURN))],
            ),
            case(
                &[(10, 1)],
                &[shot("mech/hhstairs", 174, 222, Over::Look).part(STAIRCASE_TURN, None)],
            ),
        ],
    ),
    // The staircase opening from the code lock, over the staircase's picture.
    hotspot(
        "mechan",
        6267,
        4,
        &[going(
            6264,
            &[shot("mech/sstairs", 199, 109, Over::Image(6264))],
        )],
    ),
    // The elevator rotation's lever: the cog turns and runs down, and the elevator
    // turns a step.
    hotspot(
        "mechan",
        6180,
        1,
        &[case(&[], &[shot("mech/lwrgear2", 149, -2, Over::Look)])],
    ),
    // The fortress rotation's speed lever: the gears turn the fortress on to the next
    // direction. Their movie holds two directions, 3 s apart, and loops round.
    hotspot(
        "mechan",
        6156,
        1,
        &[
            case(
                &[(5, 0)],
                &[shot("mech/hcgears", 246, 0, Over::Look).part(0, Some(FORTRESS_TURN))],
            ),
            case(
                &[(5, 1)],
                &[shot("mech/hcgears", 246, 0, Over::Look)
                    .part(FORTRESS_TURN, Some(2 * FORTRESS_TURN))],
            ),
            case(
                &[(5, 2)],
                &[shot("mech/hcgears", 246, 0, Over::Look).part(0, Some(FORTRESS_TURN))],
            ),
            case(
                &[(5, 3)],
                &[shot("mech/hcgears", 246, 0, Over::Look)
                    .part(FORTRESS_TURN, Some(2 * FORTRESS_TURN))],
            ),
        ],
    ),
    // Sirrus's mechanical bird: the crank, turned once, then the bird's song.
    own(
        "mechan",
        6220,
        0,
        &[case(
            &[],
            &[
                shot("mech/birdcrnk", 254, 221, Over::Look),
                shot("mech/s_bird", 218, 26, Over::Look),
            ],
        )],
    ),
];

/// The card of a scene: the lower 16 bits of its ID.
fn card_of(scene: SceneId) -> u16 {
    (scene.0 & 0xFFFF) as u16
}

/// Whether `condition` holds, if the values `value` knows settle it.
fn holds(condition: &Condition, value: &impl Fn(VariableId) -> Option<u16>) -> Option<bool> {
    match condition {
        Condition::Compare {
            variable,
            op,
            value: constant,
        } => value(*variable).map(|v| op.holds(v, *constant)),
        Condition::AnyBits { variable, mask } => value(*variable).map(|v| v & mask != 0),
        Condition::And(list) => {
            let mut all = Some(true);
            for c in list {
                match holds(c, value) {
                    Some(false) => return Some(false),
                    None => all = None,
                    Some(true) => {}
                }
            }
            all
        }
        Condition::Or(list) => {
            let mut any = Some(false);
            for c in list {
                match holds(c, value) {
                    Some(true) => return Some(true),
                    None => any = None,
                    Some(false) => {}
                }
            }
            any
        }
        Condition::Not(c) => holds(c, value).map(|h| !h),
    }
}

/// A card whose movie starts as the card is shown: every button that arrives on it from
/// another card plays the clips of the first case that holds before it is pressed,
/// over the look of the card (`Over::LookOf` the card) or an image.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arrival {
    /// The archive, by file name without `.dat`.
    pub stack: &'static str,
    /// The card arrived on.
    pub card: u16,
    /// What the buttons play: the first case that holds; its catalogue numbers are read
    /// as the card arrived on reads them.
    pub cases: &'static [Case],
}

/// Whether a button or an arrival of the tables plays `movie`: a movie the engine holds
/// paused as its card is shown, until a button plays it.
pub(crate) fn played_by_buttons(movie: &str) -> bool {
    ONE_SHOTS
        .iter()
        .chain(crate::story::STORY)
        .flat_map(|e| e.cases)
        .chain(
            crate::story::ARRIVALS
                .iter()
                .chain(ARRIVALS)
                .flat_map(|e| e.cases),
        )
        .flat_map(|c| c.shots)
        .any(|s| s.movie == movie)
}

/// The variables that choose the clips of `stack`'s buttons and arrivals, as `model`
/// reads them: the lowering keeps the effects on them, so that the clips can be chosen
/// by them.
pub(crate) fn chosen_by(stack: &Stack, model: &mut StateModel<'_>) -> BTreeSet<VariableId> {
    let hotspots = ONE_SHOTS
        .iter()
        .chain(crate::story::STORY)
        .map(|e| (e.stack, e.card, e.cases));
    let arrivals = crate::story::ARRIVALS
        .iter()
        .chain(ARRIVALS)
        .map(|e| (e.stack, e.card, e.cases));
    let mut chosen = BTreeSet::new();
    for (name, card, cases) in hotspots.chain(arrivals) {
        let Some(card) = stack.cards.get(&card).filter(|_| name == stack.name) else {
            continue;
        };
        for &(n, _) in cases.iter().flat_map(|c| c.when) {
            let read = model.read(card, n);
            chosen.extend(model.sources_of(&read));
        }
    }
    let composed = ONE_SHOTS.iter().chain(&crate::maze::MAZE);
    for entry in composed.filter(|e| e.stack == stack.name) {
        let (Some(card), Some(composed)) = (stack.cards.get(&entry.card), entry.composed) else {
            continue;
        };
        for &n in composed.numbers {
            let read = model.read(card, n);
            chosen.extend(model.sources_of(&read));
        }
    }
    chosen
}

/// What the one-shot lowering made: how to make each clip, and the buttons that play
/// them.
#[derive(Debug, Default)]
pub(crate) struct OneShots {
    /// How the media stage makes each clip, by its hash.
    pub sources: BTreeMap<ContentHash, ClipSource>,
}

/// Gives the buttons of `disc`'s scenes, lowered from `stack` with `model`, the one-shot
/// clips [`ONE_SHOTS`] lists for them, the story's and the maze runner's moves'
/// ([`MAZE`](crate::maze::MAZE)). Movies whose length [`millis`] does not know are left
/// out, so that a stack without them plays none; `sounds` gives the sounds held over
/// looks, by the ID scripts name them by: the `MSND` resource each is and how many
/// milliseconds it plays. A sound it does not have is left out.
pub(crate) fn lower_one_shots(
    stack: &Stack,
    model: &mut StateModel<'_>,
    disc: &mut Disc,
    sounds: &BTreeMap<u16, (u16, u32)>,
) -> OneShots {
    let mut made = OneShots::default();
    let entries = ONE_SHOTS
        .iter()
        .chain(crate::story::STORY)
        .chain(&crate::maze::MAZE);
    for entry in entries.filter(|e| e.stack == stack.name) {
        let Some(card) = stack.cards.get(&entry.card) else {
            continue;
        };
        let Some(spot) = card
            .hotspots
            .iter()
            .find(|h| h.record.index == entry.hotspot)
        else {
            continue;
        };
        let numbers: BTreeSet<u16> = entry
            .cases
            .iter()
            .flat_map(|c| c.when.iter().map(|&(n, _)| n))
            .chain(
                entry
                    .composed
                    .iter()
                    .flat_map(|c| c.numbers.iter().copied()),
            )
            .collect();
        let reads: BTreeMap<u16, Read> = numbers
            .into_iter()
            .map(|n| (n, model.read(card, n)))
            .collect();
        let rect = SourceRect {
            left: spot.record.rect.left.into(),
            top: spot.record.rect.top.into(),
            right: spot.record.rect.right.into(),
            bottom: spot.record.rect.bottom.into(),
        };
        let scenes: Vec<SceneId> = disc
            .scenes
            .iter()
            .filter(|s| card_of(s.id) == entry.card)
            .map(|s| s.id)
            .collect();
        for scene in scenes {
            let index = disc
                .scenes
                .iter()
                .position(|s| s.id == scene)
                .expect("a scene of the disc");
            let hotspot = u32::from(entry.hotspot);
            let (mine, mut kept): (Vec<Button>, Vec<Button>) = disc.scenes[index]
                .buttons
                .iter()
                .cloned()
                .partition(|b| b.id.0 % BUTTON_ID_STEP == hotspot);
            let mut next = mine
                .iter()
                .map(|b| b.id.0 / BUTTON_ID_STEP + 1)
                .max()
                .unwrap_or(0);
            let mut fresh = || {
                let id = ButtonId(hotspot + next * BUTTON_ID_STEP);
                next += 1;
                id
            };
            let own = entry.own_button.then(|| {
                let shown = Tri::any(mine.iter().map(|b| match &b.when {
                    None => Tri::Always,
                    Some(c) => Tri::When(c.clone()),
                }));
                let when = match shown {
                    Tri::Always => None,
                    Tri::Never => Some(None),
                    Tri::When(c) => Some(Some(Condition::Not(Box::new(c)))),
                };
                when.map(|when| Button {
                    id: fresh(),
                    rect,
                    action: Action {
                        effects: Vec::new(),
                        go_to: None,
                        clips: Vec::new(),
                    },
                    hint: ButtonHint::Use,
                    when,
                })
            });
            for button in mine {
                // A button that only plays its click's sounds changes nothing, so the
                // hotspot's movie plays only if the hotspot is one that only moves.
                let idle = button.action.effects.is_empty() && button.action.go_to.is_none();
                if idle && !entry.own_button {
                    kept.push(button);
                    continue;
                }
                kept.extend(split(
                    stack, entry, &reads, model, disc, scene, button, &mut fresh, sounds, &mut made,
                ));
            }
            if let Some(Some(button)) = own {
                kept.extend(
                    split(
                        stack, entry, &reads, model, disc, scene, button, &mut fresh, sounds,
                        &mut made,
                    )
                    .into_iter()
                    .filter(|b| !b.action.clips.is_empty()),
                );
            }
            kept.sort_by_key(|b| b.id);
            disc.scenes[index].buttons = kept;
        }
    }
    for entry in crate::story::ARRIVALS
        .iter()
        .chain(ARRIVALS)
        .filter(|e| e.stack == stack.name)
    {
        arrive(stack, entry, model, disc, &mut made);
    }
    made
}

/// Gives every button of `disc` that arrives on `entry`'s card from another card the
/// clips of `entry`'s cases, as copies where they differ between the states it is shown
/// in.
fn arrive(
    stack: &Stack,
    entry: &Arrival,
    model: &mut StateModel<'_>,
    disc: &mut Disc,
    made: &mut OneShots,
) {
    let Some(card) = stack.cards.get(&entry.card) else {
        return;
    };
    let reads: BTreeMap<u16, Read> = entry
        .cases
        .iter()
        .flat_map(|c| c.when.iter().map(|&(n, _)| n))
        .collect::<BTreeSet<u16>>()
        .into_iter()
        .map(|n| (n, model.read(card, n)))
        .collect();
    let as_hotspot = OneShot {
        stack: entry.stack,
        card: entry.card,
        hotspot: 0,
        own_button: false,
        cases: entry.cases,
        composed: None,
    };
    for index in 0..disc.scenes.len() {
        let scene = disc.scenes[index].id;
        let arrives = |b: &Button| {
            card_of(scene) != entry.card && b.action.go_to.map(card_of) == Some(entry.card)
        };
        if !disc.scenes[index].buttons.iter().any(arrives) {
            continue;
        }
        let mut taken: BTreeSet<ButtonId> =
            disc.scenes[index].buttons.iter().map(|b| b.id).collect();
        let mut kept = Vec::new();
        for button in disc.scenes[index].buttons.clone() {
            if !arrives(&button) {
                kept.push(button);
                continue;
            }
            let hotspot = button.id.0 % BUTTON_ID_STEP;
            let mut fresh = || {
                let mut copy = 1;
                loop {
                    let id = ButtonId(hotspot + copy * BUTTON_ID_STEP);
                    if taken.insert(id) {
                        return id;
                    }
                    copy += 1;
                }
            };
            kept.extend(split(
                stack,
                &as_hotspot,
                &reads,
                model,
                disc,
                scene,
                button,
                &mut fresh,
                &BTreeMap::new(),
                made,
            ));
        }
        kept.sort_by_key(|b| b.id);
        disc.scenes[index].buttons = kept;
    }
}

/// The button `button` of scene `scene`, as one or more copies that each play the clips
/// `entry`'s cases give in the states it is shown in.
#[allow(
    clippy::too_many_arguments,
    reason = "the lowering's state, passed down from one place"
)]
fn split(
    stack: &Stack,
    entry: &OneShot,
    reads: &BTreeMap<u16, Read>,
    model: &StateModel<'_>,
    disc: &Disc,
    scene: SceneId,
    button: Button,
    fresh: &mut impl FnMut() -> ButtonId,
    sounds: &BTreeMap<u16, (u16, u32)>,
    made: &mut OneShots,
) -> Vec<Button> {
    let go_to = button.action.go_to;
    // The scene whose look a movie plays over.
    let look_of = |over: Over| -> Option<&Scene> {
        match over {
            Over::Look => disc.scene(scene),
            Over::LookOf(card) => match go_to {
                Some(to) if card_of(to) == card => disc.scene(to),
                _ => disc.scene(SceneId(card.into())),
            },
            Over::Arrival => disc.scene(go_to.unwrap_or(scene)),
            Over::Image(_) | Over::Picture => None,
        }
    };
    let cases: Vec<&Case> = entry
        .cases
        .iter()
        .filter(|c| c.to.is_none_or(|to| Some(to) == go_to.map(card_of)))
        .filter(|c| {
            c.shots.iter().all(|s| {
                millis(s.movie).is_some()
                    && (matches!(s.over, Over::Image(_) | Over::Picture)
                        || look_of(s.over).is_some())
            })
        })
        .collect();
    if cases.is_empty() && entry.composed.is_none() {
        return vec![button];
    }
    // The values that choose the clips and the looks they end on.
    let mut chosen_by = BTreeSet::new();
    for read in reads.values() {
        chosen_by.extend(model.sources_of(read));
    }
    for case in &cases {
        for s in case.shots {
            if let Some(look) = look_of(s.over) {
                for v in &look.variants {
                    v.when.variables(&mut chosen_by);
                }
            }
        }
    }
    // Clips worked out one after another may play over the look play arrives on.
    if let Some(Composed {
        made: Compose::Pieces(_),
        ..
    }) = entry.composed
        && let Some(look) = look_of(Over::Arrival)
    {
        for v in &look.variants {
            v.when.variables(&mut chosen_by);
        }
    }
    let apart = entry.composed.is_some_and(|c| c.apart);
    let mut clips_in = |value: &dyn Fn(VariableId) -> u16,
                        after_value: &dyn Fn(VariableId) -> u16| {
        let case = cases.iter().find(|c| {
            c.when
                .iter()
                .all(|&(n, v)| model.eval_any(&reads[&n], &value) == v)
        });
        match entry.composed {
            Some(composed) => {
                let before = |n: u16| model.eval_any(&reads[&n], &value);
                let after = |n: u16| model.eval_any(&reads[&n], &after_value);
                match composed.made {
                    Compose::Layers(layers) => layers(&before, &after)
                        .map(|layers| layered(stack, entry.card, layers, made))
                        .into_iter()
                        .collect(),
                    Compose::Pieces(pieces) => pieces(&before, &after)
                        .iter()
                        .filter_map(|piece| match *piece {
                            Piece::Shot(s) => Some(clip(
                                stack,
                                entry.card,
                                &s,
                                look_of(s.over),
                                &after_value,
                                made,
                            )),
                            Piece::Sound { id, over } => {
                                held(stack, id, look_of(over)?, &after_value, sounds, made)
                            }
                        })
                        .collect(),
                }
            }
            None => case.map_or_else(Vec::new, |c| {
                c.shots
                    .iter()
                    .map(|s| clip(stack, entry.card, s, look_of(s.over), &after_value, made))
                    .collect()
            }),
        }
    };
    let fallback = button.clone();
    copies(
        stack,
        disc,
        scene,
        button,
        &chosen_by,
        apart,
        fresh,
        &mut clips_in,
    )
    .unwrap_or_else(|| vec![fallback])
}

/// The button `button` of scene `scene`, as one or more copies, each shown in the states
/// where `clips_in` gives the same clips, with those clips after its own. `clips_in`
/// takes the values of `chosen_by` before the press and after its effects (0 for any
/// other variable); the copies are told apart by those values alone. With `apart`, a
/// button that plays clips gets a copy for each state it plays them in
/// ([`Composed::apart`]). `None` where the values have too many combinations, or one of
/// them is not a variable of the disc.
#[allow(
    clippy::too_many_arguments,
    reason = "the lowering's state, passed down from one place"
)]
pub(crate) fn copies(
    stack: &Stack,
    disc: &Disc,
    scene: SceneId,
    mut button: Button,
    chosen_by: &BTreeSet<VariableId>,
    apart: bool,
    fresh: &mut impl FnMut() -> ButtonId,
    clips_in: &mut ClipsIn<'_>,
) -> Option<Vec<Button>> {
    let dims: Vec<(VariableId, u16)> = chosen_by
        .iter()
        .filter_map(|&id| disc.variable(id).map(|v| (id, v.values)))
        .collect();
    let total = dims
        .iter()
        .fold(1usize, |n, &(_, v)| n.saturating_mul(usize::from(v)));
    if dims.len() != chosen_by.len() || total > MAX_COMBINATIONS {
        return None;
    }
    // A copy of a scene split by its state is shown only in its range of the state.
    let range = crate::copies::range_of(&stack.name, scene)
        .map(|(n, range)| (crate::state::variable_id(&stack.name, n), range));
    // Every combination of the values, with the clips the button plays in it; those
    // the button is never shown in matter to none.
    let mut groups: Vec<(Vec<Clip>, BTreeSet<Vec<u16>>)> = Vec::new();
    let mut never = BTreeSet::new();
    let mut outside: Vec<(Vec<u16>, Vec<u16>)> = Vec::new();
    let mut row = vec![0u16; dims.len()];
    for _ in 0..total {
        let at = |id: VariableId| dims.iter().position(|&(d, _)| d == id);
        let before = |id: VariableId| at(id).map(|k| row[k]);
        let shown = button
            .when
            .as_ref()
            .map_or(Some(true), |c| holds(c, &before));
        // Outside its range a copy reads the state as the nearest value of its range
        // (`Disc::split_scene`), so it shows the button as for that value.
        let read_as = range.as_ref().and_then(|(v, range)| {
            let k = at(*v)?;
            let u = row[k];
            (!range.contains(&u)).then(|| {
                let mut inside = row.clone();
                inside[k] = u.clamp(range.start, range.end - 1);
                inside
            })
        });
        if apart && let Some(inside) = read_as {
            outside.push((row.clone(), inside));
        } else if shown == Some(false) {
            never.insert(row.clone());
        } else {
            let mut after = row.clone();
            for e in &button.action.effects {
                if let Some(k) = at(e.variable()) {
                    after[k] = e.apply(after[k], dims[k].1);
                }
            }
            let value = |id: VariableId| at(id).map_or(0, |k| row[k]);
            let after_value = |id: VariableId| at(id).map_or(0, |k| after[k]);
            let clips = clips_in(&value, &after_value);
            let found = if apart && !clips.is_empty() {
                None
            } else {
                groups.iter_mut().find(|(c, _)| *c == clips)
            };
            match found {
                Some((_, rows)) => {
                    rows.insert(row.clone());
                }
                None => groups.push((clips, BTreeSet::from([row.clone()]))),
            }
        }
        // The next combination, the last value fastest.
        for k in (0..row.len()).rev() {
            row[k] += 1;
            if row[k] < dims[k].1 {
                break;
            }
            row[k] = 0;
        }
    }
    if groups.len() <= 1 {
        if let Some((clips, _)) = groups.pop() {
            button.action.clips.extend(clips);
        }
        return Some(vec![button]);
    }
    // The states the button is never shown in go with the largest group, which keeps
    // the copies' conditions short; but a copy for one state where the button is
    // shown needs only to name the state.
    if !apart {
        let largest = (0..groups.len())
            .max_by_key(|&g| (groups[g].1.len(), std::cmp::Reverse(g)))
            .expect("groups");
        groups[largest].1.extend(never);
    }
    let alone: Vec<Option<Vec<u16>>> = groups
        .iter()
        .map(
            |(_, rows)| match rows.iter().collect::<Vec<_>>().as_slice() {
                [row] => Some((*row).clone()),
                _ => None,
            },
        )
        .collect();
    for (row, inside) in outside {
        if let Some((_, rows)) = groups.iter_mut().find(|(_, rows)| rows.contains(&inside)) {
            rows.insert(row);
        }
    }
    let domains: Vec<Vec<u16>> = dims.iter().map(|&(_, v)| (0..v).collect()).collect();
    let leaf = |d: usize, set: &BTreeSet<u16>| in_set(dims[d].0, dims[d].1, set);
    let mut copies = Vec::new();
    for (g, (clips, rows)) in groups.into_iter().enumerate() {
        let alone = alone[g].as_ref().is_some_and(|row| {
            let before = |id: VariableId| dims.iter().position(|&(d, _)| d == id).map(|k| row[k]);
            button
                .when
                .as_ref()
                .is_none_or(|c| holds(c, &before) == Some(true))
        });
        let shown = match &button.when {
            Some(c) if !alone => Tri::When(c.clone()),
            _ => Tri::Always,
        };
        let when = match Tri::all([shown, factor(&domains, &rows, &leaf)]) {
            Tri::Never => continue,
            Tri::Always => None,
            Tri::When(c) => Some(c),
        };
        let mut copy = button.clone();
        if g > 0 {
            copy.id = fresh();
        }
        copy.when = when;
        copy.action.clips.extend(clips);
        copies.push(copy);
    }
    Some(copies)
}

/// The clip that plays `shot`, of a hotspot of card `card`, over `look` (the scene
/// whose look it plays over, if it plays over one) in the state `value` gives.
fn clip(
    stack: &Stack,
    card: u16,
    shot: &Shot,
    look: Option<&Scene>,
    value: &impl Fn(VariableId) -> u16,
    made: &mut OneShots,
) -> Clip {
    let backdrop = match (shot.over, look) {
        (Over::Image(image), _) => ClipBackdrop::Image {
            stack: stack.name.clone(),
            image,
        },
        (Over::Picture, _) => ClipBackdrop::Image {
            stack: stack.name.clone(),
            image: stack
                .cards
                .get(&card)
                .and_then(crate::Card::default_image)
                .expect("a card of the stack has a picture"),
        },
        (_, scene) => ClipBackdrop::Still(
            scene
                .expect("a movie over a look has its scene")
                .still_in(value)
                .hash,
        ),
    };
    let source = ClipSource {
        movie: Some(shot.movie.to_owned()),
        backdrop,
        place: ClipPlace::At {
            left: shot.left,
            top: shot.top,
        },
        sound: None,
        span: shot.span,
        layers: Vec::new(),
        mixed: Vec::new(),
        cut: None,
    };
    let whole = millis(shot.movie).expect("the movie's length is known");
    let to = shot.span.to_millis.unwrap_or(whole).min(whole);
    let clip = source.clip(to.saturating_sub(shot.span.from_millis).max(1));
    made.sources.insert(clip.media.hash, source);
    clip
}

/// The clip that holds `look`, in the state `value` gives, for as long as sound `id` of
/// `stack` plays, if `sounds` has it: by the ID scripts name it by, the `MSND` resource
/// it is and how many milliseconds it plays.
fn held(
    stack: &Stack,
    id: u16,
    look: &Scene,
    value: &impl Fn(VariableId) -> u16,
    sounds: &BTreeMap<u16, (u16, u32)>,
    made: &mut OneShots,
) -> Option<Clip> {
    let &(resource, millis) = sounds.get(&id)?;
    let source = ClipSource {
        movie: None,
        backdrop: ClipBackdrop::Still(look.still_in(value).hash),
        place: ClipPlace::Centred,
        sound: Some(ClipSound {
            stack: stack.name.clone(),
            id: resource,
        }),
        span: ClipSpan::WHOLE,
        layers: Vec::new(),
        mixed: Vec::new(),
        cut: None,
    };
    let clip = source.clip(millis.max(1));
    made.sources.insert(clip.media.hash, source);
    Some(clip)
}

/// The clip that plays `layers` together over the picture `card` of `stack` shows by
/// default, its own.
fn layered(stack: &Stack, card: u16, layers: Vec<ClipLayer>, made: &mut OneShots) -> Clip {
    let image = stack
        .cards
        .get(&card)
        .and_then(crate::Card::default_image)
        .expect("a card of the stack has a picture");
    let source = ClipSource {
        movie: None,
        backdrop: ClipBackdrop::Image {
            stack: stack.name.clone(),
            image,
        },
        place: ClipPlace::At { left: 0, top: 0 },
        sound: None,
        span: ClipSpan::WHOLE,
        layers,
        mixed: Vec::new(),
        cut: None,
    };
    let length = source
        .layers_millis(millis)
        .expect("the layers' movies' lengths are known");
    let clip = source.clip(length.max(1));
    made.sources.insert(clip.media.hash, source);
    clip
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MOVIE_POSITIONS;
    use crate::MoviePlace;

    #[test]
    fn every_movie_has_its_length_and_handler_movies_their_place() {
        for entry in ONE_SHOTS {
            for case in entry.cases {
                for s in case.shots {
                    assert!(millis(s.movie).is_some(), "{} has no length", s.movie);
                    let places: Vec<(i32, i32)> = MOVIE_POSITIONS
                        .iter()
                        .filter(|p| p.movie == s.movie)
                        .filter_map(|p| match p.place {
                            MoviePlace::Card { left, top, .. } => Some((left.into(), top.into())),
                            _ => None,
                        })
                        .collect();
                    if !places.is_empty() {
                        assert!(places.contains(&(s.left, s.top)), "{}", s.movie);
                    }
                    if let Some(to) = s.span.to_millis {
                        assert!(s.span.from_millis < to, "{}", s.movie);
                    }
                }
            }
        }
    }

    fn media(n: u8, kind: ld_ir::MediaKind) -> ld_ir::MediaRef {
        ld_ir::MediaRef {
            hash: ContentHash([n; 32]),
            kind,
        }
    }

    /// A disc of one scene, card 7, whose look shows the door (variable 1) open or shut
    /// and the light (variable 2) on or off, with a button that opens and shuts the
    /// door.
    fn door() -> Disc {
        use ld_ir::{Effect, Life, MediaKind, SourceSize, Variable, Variant};
        let variable = |id| Variable {
            id: VariableId(id),
            values: 2,
            initial: 0,
            life: Life::Game,
        };
        let open = Condition::equals(VariableId(1), 1);
        let lit = Condition::equals(VariableId(2), 1);
        Disc {
            scenes: vec![Scene {
                id: SceneId(7),
                still: media(1, MediaKind::Still),
                variants: vec![
                    Variant {
                        when: Condition::And(vec![open.clone(), lit.clone()]),
                        still: media(2, MediaKind::Still),
                        motion: None,
                        cue: None,
                        sound: None,
                    },
                    Variant {
                        when: open,
                        still: media(3, MediaKind::Still),
                        motion: None,
                        cue: None,
                        sound: None,
                    },
                    Variant {
                        when: lit,
                        still: media(4, MediaKind::Still),
                        motion: None,
                        cue: None,
                        sound: None,
                    },
                ],
                on_enter: Vec::new(),
                buttons: vec![Button {
                    id: ButtonId(5),
                    rect: SourceRect {
                        left: 10,
                        top: 10,
                        right: 50,
                        bottom: 50,
                    },
                    action: Action {
                        effects: vec![Effect::Toggle {
                            variable: VariableId(1),
                        }],
                        go_to: None,
                        clips: Vec::new(),
                    },
                    hint: ButtonHint::Use,
                    when: Some(Condition::equals(VariableId(2), 1)),
                }],
                source_size: SourceSize {
                    width: 544,
                    height: 333,
                },
                clips: Vec::new(),
                motion: None,
                cue: None,
                sound: None,
            }],
            entry: SceneId(7),
            variables: vec![variable(1), variable(2)],
            checkpoints: None,
            pages: None,
            opening: Vec::new(),
        }
    }

    #[test]
    fn a_button_is_copied_for_each_look_its_clip_ends_on() {
        let stack = Stack {
            name: "stone".to_owned(),
            cards: BTreeMap::new(),
        };
        let model = StateModel::new(&stack);
        let disc = door();
        const CASES: &[Case] = &[case(&[], &[shot("stone/openloc", 20, 30, Over::Look)])];
        let entry = OneShot {
            stack: "stone",
            card: 7,
            hotspot: 5,
            own_button: false,
            cases: CASES,
            composed: None,
        };
        let mut next = 1;
        let mut fresh = || {
            let id = ButtonId(5 + next * BUTTON_ID_STEP);
            next += 1;
            id
        };
        let mut made = OneShots::default();
        let button = disc.scenes[0].buttons[0].clone();
        let copies = split(
            &stack,
            &entry,
            &BTreeMap::new(),
            &model,
            &disc,
            SceneId(7),
            button.clone(),
            &mut fresh,
            &BTreeMap::new(),
            &mut made,
        );
        // The light is on wherever the button is shown, so the door's movie ends on the
        // look of the door open or shut, by the door before the press.
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0].id, ButtonId(5));
        assert_eq!(copies[1].id, ButtonId(105));
        for copy in &copies {
            assert_eq!(copy.action.effects, button.action.effects);
            assert_eq!(copy.action.go_to, None);
            assert_eq!(copy.rect, button.rect);
            assert_eq!(copy.action.clips.len(), 1);
        }
        let mut ends = BTreeSet::new();
        for (door, light) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let value = |id: VariableId| Some(if id == VariableId(1) { door } else { light });
            let shown: Vec<&Button> = copies
                .iter()
                .filter(|b| {
                    b.when
                        .as_ref()
                        .is_none_or(|c| holds(c, &value) == Some(true))
                })
                .collect();
            // Exactly where the button was shown, one copy is.
            assert_eq!(shown.len(), usize::from(light == 1), "{door} {light}");
            if let Some(copy) = shown.first() {
                let source = &made.sources[&copy.action.clips[0].media.hash];
                // The door ends opened if it was shut, and shut if it was open.
                let end = if door == 0 { 2 } else { 4 };
                assert_eq!(source.backdrop, ClipBackdrop::Still(ContentHash([end; 32])));
                assert_eq!(source.place, ClipPlace::At { left: 20, top: 30 });
                ends.insert(end);
            }
        }
        assert_eq!(ends.len(), 2);
    }

    #[test]
    fn a_condition_holds_only_where_the_values_known_settle_it() {
        let a = VariableId(1);
        let b = VariableId(2);
        let both = Condition::And(vec![Condition::equals(a, 1), Condition::equals(b, 1)]);
        let only_a = |id: VariableId| (id == a).then_some(1);
        assert_eq!(holds(&both, &only_a), None);
        let a_zero = |id: VariableId| (id == a).then_some(0);
        assert_eq!(holds(&both, &a_zero), Some(false));
        let either = Condition::Or(vec![Condition::equals(a, 1), Condition::equals(b, 1)]);
        assert_eq!(holds(&either, &only_a), Some(true));
        assert_eq!(
            holds(&Condition::Not(Box::new(either)), &only_a),
            Some(false)
        );
    }
}
