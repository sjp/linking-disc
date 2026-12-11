//! The red and blue pages of the ages as the disc carries them. Every age but D'ni
//! holds a red page and a blue page, and the engine reads whether each is still in its
//! place (vars 102 and 103) from the page held and the brothers' books, as on Myst
//! Island. Three places hide a page under something that opens, and read the two
//! together: Sirrus's bed drawer in Channelwood (var 102), Achenar's crate in
//! Mechanical (var 2) and Sirrus's bottom drawer in Stoneship (var 35). Opcode 3 on a
//! page's place takes the page while it is there and puts it back while it is held.
//! `docs/puzzles.md` (The ages' pages) describes them.

use crate::state::{BLUE_PAGES, Formula, RED_PAGES};

/// A page's place hidden by something that opens: the stored number that says how it
/// is open, and what the engine reads from that number's value and whether the page
/// is there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cover {
    pub source: u16,
    pub read: fn(u16, bool) -> u16,
}

/// The red and blue page present (opcode 3 takes them).
const RED: u16 = 102;
const BLUE: u16 = 103;
/// The held page's value of the first red and the first blue page (the library's);
/// an age's are these plus its bit of a book.
const FIRST_RED: u16 = 7;
const FIRST_BLUE: u16 = 1;

/// Channelwood: Sirrus's bed drawer open (var 18), which a handler opens and his
/// room's cards' entry handler shuts.
pub(crate) const DRAWER_OPEN: u16 = 18;
pub(crate) const OPEN_DRAWER: u16 = 118;
pub(crate) const SHUT_DRAWER: u16 = 203;
/// The drawer shut, open without the page, open with it.
const BED_DRAWER: Cover = Cover {
    source: DRAWER_OPEN,
    read: |open, present| match (open, present) {
        (0, _) => 0,
        (_, false) => 1,
        (_, true) => 2,
    },
};
/// Mechanical: Achenar's crate open (var 3); shut with the page, shut without it, open
/// without it, open with it.
const CRATE: Cover = Cover {
    source: 3,
    read: |open, present| match (open, present) {
        (0, true) => 0,
        (0, false) => 1,
        (_, false) => 2,
        (_, true) => 3,
    },
};
/// Stoneship: the drawer open on Sirrus's chest of drawers (var 21), the bottom one
/// [`BOTTOM_DRAWER`]; the bottom drawer open without the page, open with it, shut.
pub(crate) const BOTTOM_DRAWER: u16 = 4;
const SIRRUS_DRAWERS: Cover = Cover {
    source: 21,
    read: |open, present| match (open, present) {
        (BOTTOM_DRAWER, present) => u16::from(present),
        _ => 2,
    },
};

/// An age's bit in the books, by archive.
fn bit(stack: &str) -> Option<u16> {
    Some(match stack {
        "selen" => 1,
        "mechan" => 2,
        "stone" => 3,
        "channel" => 4,
        _ => return None,
    })
}

/// How an age reads `number`, if it is one of its pages' places.
pub(crate) fn formula(stack: &str, number: u16) -> Option<Formula> {
    let bit = bit(stack)?;
    let red = |cover| Formula::PagePresent {
        book: RED_PAGES,
        mask: 1 << bit,
        page: FIRST_RED + bit,
        cover,
    };
    let blue = |cover| Formula::PagePresent {
        book: BLUE_PAGES,
        mask: 1 << bit,
        page: FIRST_BLUE + bit,
        cover,
    };
    Some(match (stack, number) {
        ("channel", RED) => red(Some(BED_DRAWER)),
        ("mechan", 2) => blue(Some(CRATE)),
        ("stone", 35) => red(Some(SIRRUS_DRAWERS)),
        (_, RED) => red(None),
        (_, BLUE) => blue(None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_age_s_pages_are_its_own_in_the_books() {
        let page = |stack, number| match formula(stack, number) {
            Some(Formula::PagePresent {
                book, mask, page, ..
            }) => (book, mask, page),
            _ => panic!("{stack} {number}"),
        };
        assert_eq!(page("selen", RED), (RED_PAGES, 2, 8));
        assert_eq!(page("mechan", BLUE), (BLUE_PAGES, 4, 3));
        assert_eq!(page("mechan", 2), (BLUE_PAGES, 4, 3));
        assert_eq!(page("stone", 35), (RED_PAGES, 8, 10));
        assert_eq!(page("channel", BLUE), (BLUE_PAGES, 16, 5));
        assert!(formula("myst", RED).is_none());
        assert!(formula("dunny", RED).is_none());
    }

    #[test]
    fn a_hidden_page_shows_only_with_its_cover_open() {
        assert_eq!((BED_DRAWER.read)(0, true), 0);
        assert_eq!((BED_DRAWER.read)(1, true), 2);
        assert_eq!((BED_DRAWER.read)(1, false), 1);
        assert_eq!((SIRRUS_DRAWERS.read)(3, true), 2);
        assert_eq!((SIRRUS_DRAWERS.read)(BOTTOM_DRAWER, true), 1);
        assert_eq!((CRATE.read)(0, true), 0);
        assert_eq!((CRATE.read)(1, true), 3);
    }
}
