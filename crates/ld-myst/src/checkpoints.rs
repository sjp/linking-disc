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
