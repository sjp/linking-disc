//! Myst Island's combination book as the disc carries it. In the game a page is turned
//! by holding the mouse on the book's left or right page, faster the longer it is held.
//! On the disc each page has three buttons, cut across it: by one page, by five, and to
//! the first or the last, back on the left and forward on the right, each shown while
//! it has somewhere to go. The page is the card's own: it starts at the first each time
//! the book is opened. `docs/puzzles.md` (Myst Island: the combination book) describes
//! the design.

use std::collections::BTreeSet;

use crate::actions::{Band, Case, ControlButton, Write};

/// The book's card, and the handler its `INIT` script opens it with.
pub(crate) const BOOK_CARD: u16 = 4059;
pub(crate) const BOOK_INIT: u16 = 200;
/// The page shown, catalogue number 1130: 0 the first spread of two pages.
pub(crate) const BOOK_PAGE: u16 = 1130;
/// The spreads, as the book's `INIT` handler is told.
const PAGES: u16 = 150;
/// How far the middle buttons turn: five pages, as the game turns them once a page has
/// been held through five turns.
const FAST: u16 = 5;

/// The left and right pages' controls: their mouse-down, drag and mouse-up handlers.
pub(crate) const LEFT_PAGE: [u16; 3] = [191, 100, 180];
pub(crate) const RIGHT_PAGE: [u16; 3] = [190, 100, 180];

/// Where the book's `INIT` handler draws the spread shown on the card's picture: the
/// top-left corner of the page images, in source pixels.
pub(crate) const SPREAD_AT: (i32, i32) = (157, 113);

/// The buttons a page gives, from the top: by one, by five and to the end, all shown
/// unless the page is already at `end`.
fn buttons(end: u16, step: fn(u16, u16) -> Write) -> Vec<ControlButton> {
    let away: BTreeSet<u16> = (0..PAGES).filter(|&p| p != end).collect();
    let writes = [
        step(BOOK_PAGE, 1),
        step(BOOK_PAGE, FAST),
        Write::Set(BOOK_PAGE, end),
    ];
    (0..)
        .zip(writes)
        .map(|(index, write)| ControlButton {
            band: Band { index, of: 3 },
            cases: vec![Case {
                when: vec![(BOOK_PAGE, away.clone())],
                writes: vec![write],
                to: None,
            }],
        })
        .collect()
}

/// The left page's buttons: back one page, back five, and to the first.
pub(crate) fn back_buttons() -> Vec<ControlButton> {
    buttons(0, Write::Subtract)
}

/// The right page's buttons: forward one page, forward five, and to the last.
pub(crate) fn forward_buttons() -> Vec<ControlButton> {
    buttons(PAGES - 1, Write::Add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// The page each of a page's buttons leads to from `from`, `None` where it is not
    /// shown, clamping as the disc's steps do.
    fn turn(buttons: &[ControlButton], from: u16) -> Vec<Option<u16>> {
        buttons
            .iter()
            .map(|b| {
                let [case] = b.cases.as_slice() else {
                    panic!("{b:?}")
                };
                case.when[0]
                    .1
                    .contains(&from)
                    .then(|| match case.writes[..] {
                        [Write::Add(_, n)] => (from + n).min(PAGES - 1),
                        [Write::Subtract(_, n)] => from.saturating_sub(n),
                        [Write::Set(_, v)] => v,
                        ref other => panic!("{other:?}"),
                    })
            })
            .collect()
    }

    #[test]
    fn the_buttons_turn_by_one_five_and_to_the_end() {
        let (back, forward) = (back_buttons(), forward_buttons());
        assert_eq!(turn(&forward, 0), [Some(1), Some(5), Some(149)]);
        assert_eq!(turn(&back, 0), [None, None, None]);
        assert_eq!(turn(&forward, 147), [Some(148), Some(149), Some(149)]);
        assert_eq!(turn(&back, 3), [Some(2), Some(0), Some(0)]);
        assert_eq!(turn(&forward, 149), [None, None, None]);
        assert_eq!(turn(&back, 149), [Some(148), Some(144), Some(0)]);
        let bands: Vec<Band> = forward.iter().map(|b| b.band).collect();
        assert_eq!(
            bands,
            (0..3)
                .map(|index| Band { index, of: 3 })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_pages_are_the_catalogue_s() {
        let page = lookup("myst", BOOK_PAGE).unwrap();
        assert_eq!((page.values, page.initial), (PAGES, 0));
    }
}
