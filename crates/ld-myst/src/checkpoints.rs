//! Counting the checkpoint states a save code has to tell apart: the long-term progress
//! of the variable catalogue (`Life::Progress`, and "Selenitic reachable" and
//! "Channelwood reachable"), at an arrival point. `docs/lowering.md` (Checkpoint states)
//! gives the numbers.
//!
//! The model:
//!
//! - Each of the ten age pages (a red and a blue one in the library and in each of the
//!   four ages) is in its place or in its brother's book; the books' "complete" bit
//!   follows from five pages in the book, and the fireplace bit from the ending.
//! - The player holds nothing, the white page, one of the two fireplace pages or one
//!   of the age pages that is not in a book.
//! - The ship is afloat or not, the clock tower's gears open or not, Selenitic and
//!   Channelwood reachable or not.
//! - The ending is undecided, or the good ending, after which every page is in both
//!   books and nothing is held. The other endings end the game, and the states in
//!   between are inside D'ni's scene, not at an arrival point.
//! - The arrival point is Myst Island's library, an age or D'ni; standing in an age
//!   needs its way there (Selenitic reachable, the ship afloat, the gears open,
//!   Channelwood reachable).

use std::collections::BTreeSet;

use ld_ir::{
    AtEnd, Checkpoints as IrCheckpoints, Condition, Effect, Kept, Life as IrLife, Region, Restore,
    SceneId, Variable as IrVariable, VariableId,
};

use crate::courtyard;
use crate::generator;
use crate::state::{BLUE_PAGES, BOOKS_GONE as GOOD_ENDING, ENDING, RED_PAGES};
use crate::tower::SHIP_AFLOAT;

/// The age pages: a red and a blue one for the library and each of four ages.
const AGE_PAGES: u32 = 10;
/// What can be held besides an age page: nothing, the white page and the two fireplace
/// pages.
const OTHER_HELD: u64 = 4;

/// Arrival points, with the way there that standing at them needs: a bit of the four
/// ways (ship afloat, gears open, Selenitic reachable, Channelwood reachable), or none.
const ARRIVALS: [(&str, Option<u32>); 6] = [
    ("Myst Island library", None),
    ("Stoneship", Some(0)),
    ("Mechanical", Some(1)),
    ("Selenitic", Some(2)),
    ("Channelwood", Some(3)),
    ("D'ni", None),
];
/// The ways to the other ages: ship afloat, gears open, Selenitic and Channelwood
/// reachable.
const WAYS: u32 = 4;

/// The checkpoint states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoints {
    /// The states of progress, without where the player stands.
    pub progress: u64,
    /// The states of progress together with the arrival point.
    pub with_arrival: u64,
}

impl Checkpoints {
    /// Counts the states of the model above.
    pub fn count() -> Self {
        // Pages and the hand, before the ending: for each set of pages in the books,
        // the hand holds one of the others or nothing, the white or a fireplace page.
        let mut pages: u64 = 0;
        for in_books in 0u32..1 << AGE_PAGES {
            pages += OTHER_HELD + u64::from(AGE_PAGES - in_books.count_ones());
        }
        // The good ending: every page in the books, nothing held.
        let pages = pages + 1;
        let ways: u64 = 1 << WAYS;
        let with_arrival = ARRIVALS
            .iter()
            .map(|(_, need)| match need {
                None => ways,
                Some(_) => ways / 2,
            })
            .sum::<u64>();
        Self {
            progress: pages * ways,
            with_arrival: pages * with_arrival,
        }
    }

    /// The bits of the smallest code that numbers every state with its arrival point.
    pub fn bits(&self) -> u32 {
        u64::BITS - (self.with_arrival - 1).leading_zeros()
    }
}

/// The cards a save code can put play in, by archive: where linking to each age
/// arrives (Myst Island at the library), in the order a code numbers them, with the
/// card its zoom out goes back to after a link, for a card that is zoomed into. Myst
/// Island's library arrival is a close view that eight cards zoom into; after a link,
/// its zoom out goes to card 4329, so the checkpoint is the copy zoomed into from 4329
/// (`docs/lowering.md`, Zoom).
pub const ARRIVAL_CARDS: [(&str, u16, Option<u16>); 6] = [
    ("myst", 4396, Some(4329)),
    ("stone", 2029, None),
    ("mechan", 6122, None),
    ("selen", 1282, None),
    ("channel", 3137, None),
    ("dunny", 5038, None),
];

/// The red and blue books' bits: the five age pages (bits 0 to 4), the fireplace page
/// and "complete".
const BOOK_PAGES: u8 = 5;
const FIREPLACE_PAGE: u16 = 1 << 5;
const COMPLETE: u16 = 1 << 6;

/// The checkpoints of a disc lowered from the archives `ages`, each with the IDs of
/// the scenes lowered from it, with the IR `variables`: the arrival card of each age
/// that has a scene for it, in the order of [`ARRIVAL_CARDS`], each the checkpoint of
/// a region of the age's scenes, and the progress variables. A book keeps only its
/// five age pages: loading a code gives back the "complete" bit when all five are in,
/// and the fireplace page with the good ending. Loading a code with the rocket powered
/// puts Myst Island's generator on buttons that power it, and one with the ship afloat
/// opens the courtyard boxes that raise it. `None` if no arrival card has a scene.
pub(crate) fn checkpoints(
    ages: &[(&str, BTreeSet<SceneId>)],
    variables: &[IrVariable],
) -> Option<IrCheckpoints> {
    let mut arrivals = Vec::new();
    let mut regions = Vec::new();
    for &(name, card, back) in &ARRIVAL_CARDS {
        let Some((_, scenes)) = ages.iter().find(|(age, _)| *age == name) else {
            continue;
        };
        let card = u32::from(card);
        let copy = back.map(|b| SceneId(u32::from(b) << 16 | card));
        let Some(arrival) = [Some(SceneId(card)), copy]
            .into_iter()
            .flatten()
            .find(|s| scenes.contains(s))
        else {
            continue;
        };
        arrivals.push(arrival);
        regions.push(Region {
            checkpoint: arrival,
            scenes: scenes.iter().copied().collect(),
        });
    }
    if arrivals.is_empty() {
        return None;
    }
    let has = |number: u16| {
        let id = VariableId(number.into());
        variables
            .iter()
            .any(|v| v.id == id && v.life == IrLife::Progress)
            .then_some(id)
    };
    let mut kept = Vec::new();
    let mut restore = Vec::new();
    for book in [RED_PAGES, BLUE_PAGES].into_iter().filter_map(has) {
        kept.push(Kept {
            variable: book,
            low: 0,
            width: BOOK_PAGES,
        });
        restore.push(Restore {
            when: Condition::equals(book, (1 << BOOK_PAGES) - 1),
            effect: Effect::Add {
                variable: book,
                amount: COMPLETE,
                at_end: AtEnd::Clamp,
            },
        });
        if let Some(ending) = has(ENDING) {
            restore.push(Restore {
                when: Condition::equals(ending, GOOD_ENDING),
                effect: Effect::Add {
                    variable: book,
                    amount: FIREPLACE_PAGE,
                    at_end: AtEnd::Clamp,
                },
            });
        }
    }
    // The generator's buttons and voltage, which the code does not keep, when it
    // keeps the rocket powered; no breaker is tripped at the start.
    let game = |number: u16| {
        let id = VariableId(number.into());
        variables
            .iter()
            .any(|v| v.id == id && v.life == IrLife::Game)
            .then_some(id)
    };
    if let Some(powered) = has(generator::POWERED) {
        let setting = [
            (generator::DOWN, generator::powering_buttons()),
            (generator::VOLTAGE, generator::RIGHT_VOLTAGE),
        ];
        for (number, value) in setting {
            if let Some(variable) = game(number) {
                restore.push(Restore {
                    when: Condition::equals(powered, 1),
                    effect: Effect::Set { variable, value },
                });
            }
        }
    }
    // The courtyard boxes, which the code does not keep, when it keeps the ship afloat.
    if let (Some(afloat), Some(variable)) = (has(SHIP_AFLOAT), game(courtyard::OPEN)) {
        restore.push(Restore {
            when: Condition::equals(afloat, 1),
            effect: Effect::Set {
                variable,
                value: courtyard::ANSWER,
            },
        });
    }
    Some(IrCheckpoints {
        scenes: arrivals,
        kept,
        restore,
        regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(number: u16, values: u16, life: IrLife) -> IrVariable {
        IrVariable {
            id: VariableId(number.into()),
            values,
            initial: 0,
            life,
        }
    }

    #[test]
    fn myst_island_checkpoints_at_the_library() {
        let library = SceneId(4329 << 16 | 4396);
        let scenes: BTreeSet<SceneId> = [SceneId(4134), library, SceneId(2029)].into();
        let variables = [
            variable(10, 2, IrLife::Progress),
            variable(ENDING, 5, IrLife::Progress),
            variable(RED_PAGES, 128, IrLife::Progress),
            variable(BLUE_PAGES, 128, IrLife::Game),
        ];
        let c = checkpoints(&[("myst", scenes.clone())], &variables).unwrap();
        assert_eq!(c.scenes, [library]);
        assert_eq!(c.regions.len(), 1);
        assert_eq!(c.regions[0].checkpoint, library);
        assert_eq!(c.regions[0].scenes.len(), 3);
        let red = VariableId(RED_PAGES.into());
        assert_eq!(
            c.kept,
            [Kept {
                variable: red,
                low: 0,
                width: 5
            }]
        );
        assert_eq!(c.restore.len(), 2);
        assert_eq!(c.restore[0].when, Condition::equals(red, 31));
        assert_eq!(
            c.restore[1].when,
            Condition::equals(VariableId(ENDING.into()), 4)
        );
        let dock = BTreeSet::from([SceneId(4134)]);
        assert!(checkpoints(&[("myst", dock)], &variables).is_none());
        assert!(checkpoints(&[("selen", scenes.clone())], &variables).is_none());
        let both = checkpoints(
            &[
                ("stone", BTreeSet::from([SceneId(2029), SceneId(2030)])),
                ("myst", scenes),
            ],
            &variables,
        )
        .unwrap();
        assert_eq!(both.scenes, [library, SceneId(2029)]);
        assert_eq!(both.named_in(SceneId(2030)), SceneId(2029));
        assert_eq!(both.named_in(SceneId(4134)), library);
    }

    #[test]
    fn a_code_with_the_rocket_powered_puts_the_generator_on_powering_buttons() {
        let scenes: BTreeSet<SceneId> = [SceneId(4396)].into();
        let variables = [
            variable(generator::POWERED, 2, IrLife::Progress),
            variable(generator::DOWN, 1024, IrLife::Game),
            variable(generator::VOLTAGE, 100, IrLife::Game),
            variable(generator::TRIPPED, 3, IrLife::Game),
        ];
        let c = checkpoints(&[("myst", scenes)], &variables).unwrap();
        let id = |n: u16| VariableId(n.into());
        let powered = Condition::equals(id(generator::POWERED), 1);
        let set = |n: u16, value| Restore {
            when: powered.clone(),
            effect: Effect::Set {
                variable: id(n),
                value,
            },
        };
        assert_eq!(
            c.restore,
            [
                set(generator::DOWN, generator::powering_buttons()),
                set(generator::VOLTAGE, generator::RIGHT_VOLTAGE),
            ]
        );
    }

    #[test]
    fn a_code_with_the_ship_afloat_opens_the_boxes_that_raise_it() {
        let scenes: BTreeSet<SceneId> = [SceneId(4396)].into();
        let variables = [
            variable(SHIP_AFLOAT, 2, IrLife::Progress),
            variable(courtyard::OPEN, 256, IrLife::Game),
        ];
        let c = checkpoints(&[("myst", scenes)], &variables).unwrap();
        assert_eq!(
            c.restore,
            [Restore {
                when: Condition::equals(VariableId(SHIP_AFLOAT.into()), 1),
                effect: Effect::Set {
                    variable: VariableId(courtyard::OPEN.into()),
                    value: courtyard::ANSWER,
                },
            }]
        );
    }
}
