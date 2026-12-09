//! What the pages screens show on a disc lowered with state: the page the player
//! carries (the held page) and the age pages put in the red and blue books.
//!
//! A page is listed only if the disc can put it in the hand: some effect of the
//! lowering sets the held page to it. A book lists the age pages of its colour that
//! are listed, so a disc of one age shows only that age's pages. The fireplace pages
//! are never listed in a book: putting one in ends the game.

use std::collections::BTreeSet;

use ld_ir::{Book, BookPage, Effect, Page, Pages, Scene, Variable as IrVariable, VariableId};

use crate::state::{BLUE_PAGES, HELD_PAGE, RED_PAGES, WHITE_PAGE};

/// Where each page of a colour is found, in the order of the held page's values (1 to
/// 6 the blue pages, 7 to 12 the red ones) and of the books' bits.
const PLACES: [&str; 6] = [
    "library",
    "Selenitic",
    "Mechanical",
    "Stoneship",
    "Channelwood",
    "fireplace",
];
/// The age pages of a colour: the first five places.
const AGE_PAGES: u16 = 5;

/// The books: the variable, the name, and the held page's value for its library page.
const BOOKS: [(u16, &str, u16); 2] = [(RED_PAGES, "Red book", 7), (BLUE_PAGES, "Blue book", 1)];

/// The name of the page the held page's `value` is.
fn page_name(value: u16) -> String {
    if value == WHITE_PAGE {
        return "White page".to_owned();
    }
    let (colour, first) = if value >= 7 { ("Red", 7) } else { ("Blue", 1) };
    format!("{colour} {} page", PLACES[usize::from(value - first)])
}

/// The pages screens of a disc of `scenes` and `variables`, or `None` if it has no
/// held page or nothing ever puts a page in the hand.
pub(crate) fn pages(scenes: &[Scene], variables: &[IrVariable]) -> Option<Pages> {
    let id = |number: u16| VariableId(number.into());
    let has = |number: u16| variables.iter().any(|v| v.id == id(number));
    if !has(HELD_PAGE) {
        return None;
    }
    let effects = scenes.iter().flat_map(|s| {
        let buttons = s.buttons.iter().flat_map(|b| &b.action.effects);
        s.on_enter.iter().chain(buttons)
    });
    let carried: BTreeSet<u16> = effects
        .filter_map(|e| match *e {
            Effect::Set { variable, value } if variable == id(HELD_PAGE) && value != 0 => {
                Some(value)
            }
            _ => None,
        })
        .collect();
    if carried.is_empty() {
        return None;
    }
    let books = BOOKS
        .iter()
        .filter(|&&(number, ..)| has(number))
        .filter_map(|&(number, name, library)| {
            let pages: Vec<BookPage> = (0..AGE_PAGES)
                .filter(|&bit| carried.contains(&(library + bit)))
                .map(|bit| BookPage {
                    mask: 1 << bit,
                    name: capitalised(PLACES[usize::from(bit)]),
                })
                .collect();
            (!pages.is_empty()).then(|| Book {
                name: name.to_owned(),
                variable: id(number),
                pages,
            })
        })
        .collect();
    Some(Pages {
        carried: id(HELD_PAGE),
        pages: carried
            .into_iter()
            .map(|value| Page {
                value,
                name: page_name(value),
            })
            .collect(),
        books,
    })
}

fn capitalised(place: &str) -> String {
    let mut chars = place.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_named_by_colour_and_place() {
        let names: Vec<String> = [1, 6, 7, 10, 12, 13].map(page_name).to_vec();
        assert_eq!(
            names,
            [
                "Blue library page",
                "Blue fireplace page",
                "Red library page",
                "Red Stoneship page",
                "Red fireplace page",
                "White page",
            ]
        );
        assert_eq!(capitalised("library"), "Library");
    }
}
