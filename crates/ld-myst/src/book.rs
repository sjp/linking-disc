//! Myst Island's library books as the disc carries them: the combination book and the
//! four journals. In the game a page of the combination book is turned by holding the
//! mouse on the book's left or right page, faster the longer it is held, and a journal's
//! by clicking its left or right page. On the disc each page has three buttons, cut
//! across it: by one page, by five, and to the first or the last, back on the left and
//! forward on the right, each shown while it has somewhere to go. The page is the
//! card's own: it starts at the first each time the book is opened. `docs/puzzles.md`
//! (Myst Island: the combination book, the library journals) describes the design.

use std::collections::BTreeSet;
use std::ops::Range;

use ld_mohawk::Opcode;

use crate::actions::{Band, Case, ControlButton, Write};
use crate::stack::Card;

/// The handler a book card's `INIT` script opens the book with: its first argument is
/// the number of pages, its second the image of the first, the others following it.
pub(crate) const BOOK_INIT: u16 = 200;
/// The page shown, catalogue number 1130: 0 the first page (or spread of two). One
/// number serves every book, as one book is open at a time.
pub(crate) const BOOK_PAGE: u16 = 1130;
/// The combination book's spreads, as its `INIT` handler is told, which is also the
/// number of values of the page: no other book is as long.
const PAGES: u16 = 150;
/// How far the middle buttons turn: five pages, as the game turns the combination book
/// once a page has been held through five turns.
const FAST: u16 = 5;

/// The combination book's left and right pages' controls: their mouse-down, drag and
/// mouse-up handlers.
pub(crate) const LEFT_PAGE: [u16; 3] = [191, 100, 180];
pub(crate) const RIGHT_PAGE: [u16; 3] = [190, 100, 180];

/// The journals' left and right pages: the handlers their click scripts call.
pub(crate) const JOURNAL_BACK: u16 = 101;
pub(crate) const JOURNAL_FORWARD: u16 = 102;

/// The book cards, and where each draws the page shown over the card's picture: the
/// top-left corner of the page images, in source pixels. The combination book's
/// spreads go where the card's own picture shows the first; a journal's pages are
/// whole pictures, the first the card's own.
pub(crate) const BOOKS: [(u16, (i32, i32)); 5] = [
    (4059, (157, 113)),
    (4047, (0, 0)),
    (4060, (0, 0)),
    (4068, (0, 0)),
    (4080, (0, 0)),
];

/// The pages of a book card: the first argument of its `INIT` book handler, `None` if
/// it has none.
pub(crate) fn pages(card: &Card) -> Option<u16> {
    card.init
        .iter()
        .flat_map(|s| &s.entries)
        .find(|e| e.opcode == Opcode::Handler(BOOK_INIT))
        .and_then(|e| e.args.first().copied())
}

/// A case that writes `write` while the page is one of `pages`, `None` if there are
/// none.
fn case(pages: Range<u16>, write: Write) -> Option<Case> {
    let set: BTreeSet<u16> = pages.collect();
    (!set.is_empty()).then(|| Case::new(vec![(BOOK_PAGE, set)], vec![write]))
}

/// The buttons a page gives, from the top: by one, by five and to the end, each with
/// its cases.
fn bands(cases: [Vec<Option<Case>>; 3]) -> Vec<ControlButton> {
    (0..)
        .zip(cases)
        .map(|(index, cases)| ControlButton {
            band: Band { index, of: 3 },
            cases: cases.into_iter().flatten().collect(),
        })
        .collect()
}

/// The left page's buttons for a book of `pages` pages: back one page, back five
/// (stopping at the first) and to the first, shown unless the book is at the first.
pub(crate) fn back_buttons(pages: u16) -> Vec<ControlButton> {
    let away = 1..pages;
    bands([
        vec![case(away.clone(), Write::Subtract(BOOK_PAGE, 1))],
        vec![case(away.clone(), Write::Subtract(BOOK_PAGE, FAST))],
        vec![case(away, Write::Set(BOOK_PAGE, 0))],
    ])
}

/// The right page's buttons for a book of `pages` pages: forward one page, forward five
/// (stopping at the last) and to the last, shown unless the book is at the last. The
/// page's own clamp stops at the combination book's last page; a shorter book's five
/// pages go to its last from the pages within five of it.
pub(crate) fn forward_buttons(pages: u16) -> Vec<ControlButton> {
    let last = pages.saturating_sub(1);
    let fast = if pages >= PAGES {
        vec![case(0..last, Write::Add(BOOK_PAGE, FAST))]
    } else {
        let near = pages.saturating_sub(FAST);
        vec![
            case(0..near, Write::Add(BOOK_PAGE, FAST)),
            case(near..last, Write::Set(BOOK_PAGE, last)),
        ]
    };
    bands([
        vec![case(0..last, Write::Add(BOOK_PAGE, 1))],
        fast,
        vec![case(0..last, Write::Set(BOOK_PAGE, last))],
    ])
}

/// The combination book's left page's buttons.
pub(crate) fn combination_back() -> Vec<ControlButton> {
    back_buttons(PAGES)
}

/// The combination book's right page's buttons.
pub(crate) fn combination_forward() -> Vec<ControlButton> {
    forward_buttons(PAGES)
}

/// The buttons of a journal's page whose click script `handler` turns a page on `card`,
/// `None` for any other handler or a card that opens no book.
pub(crate) fn journal_buttons(card: &Card, handler: u16) -> Option<Vec<ControlButton>> {
    let pages = pages(card).filter(|&p| p <= PAGES)?;
    match handler {
        JOURNAL_BACK => Some(back_buttons(pages)),
        JOURNAL_FORWARD => Some(forward_buttons(pages)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// The page each of a page's buttons leads to from `from`, `None` where it is not
    /// shown, clamping at `last` as the disc's steps do.
    fn turn(buttons: &[ControlButton], from: u16, last: u16) -> Vec<Option<u16>> {
        buttons
            .iter()
            .map(|b| {
                let mut cases = b.cases.iter().filter(|c| c.when[0].1.contains(&from));
                let case = cases.next()?;
                assert!(cases.next().is_none(), "{b:?}");
                Some(match case.writes[..] {
                    [Write::Add(_, n)] => {
                        assert!(from + n <= last || last == PAGES - 1, "{b:?}");
                        (from + n).min(PAGES - 1)
                    }
                    [Write::Subtract(_, n)] => from.saturating_sub(n),
                    [Write::Set(_, v)] => v,
                    ref other => panic!("{other:?}"),
                })
            })
            .collect()
    }

    #[test]
    fn the_buttons_turn_by_one_five_and_to_the_end() {
        let (back, forward) = (combination_back(), combination_forward());
        let last = PAGES - 1;
        assert_eq!(turn(&forward, 0, last), [Some(1), Some(5), Some(149)]);
        assert_eq!(turn(&back, 0, last), [None, None, None]);
        assert_eq!(turn(&forward, 147, last), [Some(148), Some(149), Some(149)]);
        assert_eq!(turn(&back, 3, last), [Some(2), Some(0), Some(0)]);
        assert_eq!(turn(&forward, 149, last), [None, None, None]);
        assert_eq!(turn(&back, 149, last), [Some(148), Some(144), Some(0)]);
        let bands: Vec<Band> = forward.iter().map(|b| b.band).collect();
        assert_eq!(
            bands,
            (0..3)
                .map(|index| Band { index, of: 3 })
                .collect::<Vec<_>>()
        );
        // The combination book's buttons have one case each.
        assert!(forward.iter().chain(&back).all(|b| b.cases.len() == 1));
    }

    #[test]
    fn a_shorter_book_stops_at_its_own_last_page() {
        let (back, forward) = (back_buttons(8), forward_buttons(8));
        assert_eq!(turn(&forward, 0, 7), [Some(1), Some(5), Some(7)]);
        assert_eq!(turn(&forward, 2, 7), [Some(3), Some(7), Some(7)]);
        assert_eq!(turn(&forward, 6, 7), [Some(7), Some(7), Some(7)]);
        assert_eq!(turn(&forward, 7, 7), [None, None, None]);
        assert_eq!(turn(&back, 7, 7), [Some(6), Some(2), Some(0)]);
        assert_eq!(turn(&back, 0, 7), [None, None, None]);
        // A book of a few pages turns five to its last at once.
        assert_eq!(turn(&forward_buttons(3), 0, 2), [Some(1), Some(2), Some(2)]);
        // A single page has nowhere to go.
        assert!(
            forward_buttons(1)
                .iter()
                .chain(&back_buttons(1))
                .all(|b| b.cases.is_empty())
        );
    }

    #[test]
    fn the_pages_are_the_catalogue_s() {
        let page = lookup("myst", BOOK_PAGE).unwrap();
        assert_eq!((page.values, page.initial), (PAGES, 0));
    }
}
