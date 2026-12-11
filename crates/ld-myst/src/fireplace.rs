//! Myst Island's fireplace grid as the disc carries it. In the game the player stands in
//! the library's fireplace, facing a panel of 48 buttons in six rows of eight (card
//! 4162): a click presses a button in or lets it out, and entering the card lets them
//! all out. The fireplace's own button, beside the panel, turns the fireplace round into
//! the hidden room behind it (4166) when the buttons pressed are a pattern the engine
//! holds, and otherwise turns it back out into the library.
//!
//! On the disc the grid is a panel of buttons as the cabin safe's dials are (`safe.rs`):
//! each button has a close-up, a copy of the grid's card that draws only that button,
//! pressed or not. A menu holds at most 36 buttons, so the panel is in two halves, the
//! top three rows and the bottom three, each a copy of the grid's card with only its own
//! 24 buttons and a button over the other half that shows it; the grid's card itself
//! shows a button over each half. On a half and on the close-ups of its buttons, a
//! button's hotspot presses it in or lets it out, flipping its bit of its row without
//! reading it, and then shows its close-up, unless it is already shown. The fireplace's
//! button compares the six rows with the pattern, which is here as a plain fact.
//! `docs/puzzles.md` (Myst Island: the fireplace) describes the design.

use ld_mohawk::{Action, Opcode, Rect, ScriptEntry};

use crate::actions::{Case, Write};
use crate::nav::NO_VARIABLE;
use crate::{Card, Hotspot, Stack};

/// The grid's card.
pub(crate) const GRID: u16 = 4162;
/// The handler that presses a button in or lets it out, named by its row (the variable
/// word, [`FIRST_ROW_WORD`] for the top row) and its column (the argument, a bitmask, 128
/// for the leftmost); and the card's `INIT` handler, which lets them all out.
pub(crate) const TOGGLE: u16 = 103;
pub(crate) const GRID_INIT: u16 = 211;
const FIRST_ROW_WORD: u16 = 17;
/// The rows, top to bottom, catalogue numbers 1101 to 1106: a bit for each button
/// pressed, 128 for the leftmost.
pub(crate) const ROWS: [u16; 6] = [1101, 1102, 1103, 1104, 1105, 1106];
const COLUMNS: u16 = 8;
const BUTTONS: u16 = 48;
/// The pattern the engine turns the fireplace round at, by row from the top, as the
/// rows hold it.
pub(crate) const PATTERN: [u16; 6] = [195, 107, 163, 147, 204, 250];
/// The pattern right, var 23, which the fireplace's button switches on.
pub(crate) const PATTERN_RIGHT: u16 = 23;
/// Whether each button is pressed, catalogue numbers 1143 to 1190, row by row from the
/// top, each row from the left. Not the engine's: the rows' bits, which the close-ups
/// draw.
const FIRST_DOWN: u16 = 1143;
/// The image of a button pressed: the last frame the engine plays as it presses one.
const PRESSED: u16 = 4795;
/// The close-ups of the buttons, from [`FIRST_CLOSE_UP`] in the order of their
/// catalogue numbers; and the two halves of the grid, the top three rows and the
/// bottom three.
const FIRST_CLOSE_UP: u16 = 41620;
const HALVES: [u16; 2] = [41680, 41681];

const DRAWS_IMAGES: u16 = 1;
const ENABLED: u16 = 2;

/// The row and the bit of the button whose pressed state is catalogue number `number`,
/// `None` for any other number.
pub(crate) fn bit_of(number: u16) -> Option<(u16, u16)> {
    let place = number.checked_sub(FIRST_DOWN).filter(|&p| p < BUTTONS)?;
    Some((
        ROWS[usize::from(place / COLUMNS)],
        column_bit(place % COLUMNS),
    ))
}

/// The bit of a row that is the button in column `column`, from the left.
fn column_bit(column: u16) -> u16 {
    1 << (COLUMNS - 1 - column)
}

/// The place of the button of the row's variable word `word` and the column's bitmask
/// `mask`, 0 for the top left and on along the row; `None` if they name no button.
fn place(word: u16, mask: u16) -> Option<u16> {
    let row = word
        .checked_sub(FIRST_ROW_WORD)
        .filter(|&r| usize::from(r) < ROWS.len())?;
    let column = (0..COLUMNS).find(|&c| column_bit(c) == mask)?;
    Some(row * COLUMNS + column)
}

/// The cases of the grid's handlers: a button pressed in or let out; and the card's
/// entry, whose letting them all out the disc does by keeping the rows only on the
/// grid's cards. `None` for any other handler, or a button handler that names no
/// button.
pub(crate) fn handler_cases(number: u16, entry: &ScriptEntry) -> Option<Vec<Case>> {
    match number {
        TOGGLE => {
            let place = place(entry.var, *entry.args.first()?)?;
            let row = ROWS[usize::from(place / COLUMNS)];
            Some(vec![Case::new(
                Vec::new(),
                vec![Write::FlipBits(row, column_bit(place % COLUMNS))],
            )])
        }
        GRID_INIT => Some(Vec::new()),
        _ => None,
    }
}

/// The state a card of the grid keeps for the grid's other cards, though it may not
/// read it all: the rows, so that going from one half to the other keeps them.
pub(crate) fn kept_on(card: u16) -> &'static [u16] {
    let close_ups = FIRST_CLOSE_UP..FIRST_CLOSE_UP + BUTTONS;
    if card == GRID || HALVES.contains(&card) || close_ups.contains(&card) {
        &ROWS
    } else {
        &[]
    }
}

/// The place of the button a hotspot is: a script that calls [`TOGGLE`] with a row
/// and a column.
fn place_of(hotspot: &Hotspot) -> Option<u16> {
    let Ok(Action::Script(script)) = &hotspot.action else {
        return None;
    };
    let entry = script
        .entries
        .iter()
        .find(|e| e.opcode == Opcode::Handler(TOGGLE))?;
    place(entry.var, *entry.args.first()?)
}

/// The half of the grid a button is in.
fn half_of(place: u16) -> usize {
    usize::from(place >= BUTTONS / 2)
}

/// `stack` with the grid in halves and the close-ups of its buttons, if it has the grid:
/// the grid's card shows a button over each half; each half and each close-up of one
/// of its buttons is a copy of the grid's card with only the half's buttons and a
/// button over the other half. A button's hotspot presses it and shows its close-up,
/// where it is drawn pressed or not. `None` if the stack has no button of the grid.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let grid = stack.cards.get(&GRID)?;
    let places: Vec<u16> = grid.hotspots.iter().filter_map(place_of).collect();
    if places.is_empty() {
        return None;
    }
    let mut out = stack.clone();
    let mut panel = grid.clone();
    panel.hotspots.retain(|h| place_of(h).is_none());
    panel
        .hotspots
        .extend((0..HALVES.len()).filter_map(|half| half_hotspot(grid, half)));
    panel.hotspots.sort_by_key(Hotspot::index);
    out.cards.insert(GRID, panel);
    for (half, &id) in HALVES.iter().enumerate() {
        out.cards.insert(id, half_card(grid, half, None));
    }
    for place in places {
        out.cards.insert(
            FIRST_CLOSE_UP + place,
            half_card(grid, half_of(place), Some(place)),
        );
    }
    Some(out)
}

/// A copy of the grid's card with only the buttons of `half` and a button over the
/// other half: the half itself, or the close-up of the button at `shown`.
fn half_card(grid: &Card, half: usize, shown: Option<u16>) -> Card {
    let mut card = grid.clone();
    card.id = shown.map_or(HALVES[half], |p| FIRST_CLOSE_UP + p);
    card.hotspots
        .retain(|h| place_of(h).is_none_or(|p| half_of(p) == half));
    for hotspot in &mut card.hotspots {
        let Some(place) = place_of(hotspot) else {
            continue;
        };
        let Ok(Action::Script(script)) = &mut hotspot.action else {
            continue;
        };
        if Some(place) == shown {
            let rect = hotspot.record.rect;
            let size = |a: i16, b: i16| b.saturating_sub(a).cast_unsigned();
            let rest = vec![
                FIRST_DOWN + place,
                1,
                PRESSED,
                0,
                0,
                size(rect.left, rect.right),
                size(rect.top, rect.bottom),
            ];
            hotspot.record.kind = 8;
            hotspot.record.flags |= DRAWS_IMAGES;
            hotspot.action = Ok(Action::Switch {
                variable: NO_VARIABLE,
                branches: vec![Action::Script(script.clone())],
                rest,
            });
        } else {
            script.entries.push(ScriptEntry {
                target: None,
                opcode: Opcode::ChangeCard,
                var: 0,
                args: vec![FIRST_CLOSE_UP + place, 0],
                tail: None,
            });
        }
    }
    card.hotspots.extend(half_hotspot(grid, 1 - half));
    card.hotspots.sort_by_key(Hotspot::index);
    card
}

/// A plain way to the half `half` over its buttons, with an index of its own after the
/// card's hotspots: 49 for the top half and 50 for the bottom one.
fn half_hotspot(grid: &Card, half: usize) -> Option<Hotspot> {
    let buttons: Vec<&Hotspot> = grid
        .hotspots
        .iter()
        .filter(|h| place_of(h).is_some_and(|p| half_of(p) == half))
        .collect();
    let first = buttons.first()?;
    let rects = || buttons.iter().map(|h| h.record.rect);
    let rect = Rect {
        left: rects().map(|r| r.left).min()?,
        top: rects().map(|r| r.top).min()?,
        right: rects().map(|r| r.right).max()?,
        bottom: rects().map(|r| r.bottom).max()?,
    };
    Some(Hotspot {
        record: ld_mohawk::Hotspot {
            index: BUTTONS + 1 + half as u16,
            kind: 0,
            flags: ENABLED,
            rect,
            destination: HALVES[half],
            payload: Vec::new(),
        },
        cursor: first.cursor.clone(),
        action: Ok(Action::None),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// The rows after pressing the button at `place` in `rows`.
    fn press(rows: &mut [u16; 6], place: u16) {
        let entry = ScriptEntry {
            target: None,
            opcode: Opcode::Handler(TOGGLE),
            var: FIRST_ROW_WORD + place / COLUMNS,
            args: vec![column_bit(place % COLUMNS)],
            tail: None,
        };
        let [case] = handler_cases(TOGGLE, &entry).unwrap().try_into().unwrap();
        assert!(case.when.is_empty());
        for write in case.writes {
            let Write::FlipBits(row, bits) = write else {
                panic!("{write:?}")
            };
            rows[ROWS.iter().position(|&r| r == row).unwrap()] ^= bits;
        }
    }

    /// Whether button `place` is pressed in `rows`, as its catalogue number reads.
    fn down(rows: &[u16; 6], place: u16) -> bool {
        let (row, bit) = bit_of(FIRST_DOWN + place).unwrap();
        rows[ROWS.iter().position(|&r| r == row).unwrap()] & bit != 0
    }

    #[test]
    fn each_button_flips_only_its_own_bit() {
        let mut rows = [0; 6];
        for place in 0..BUTTONS {
            press(&mut rows, place);
            assert!(
                (0..BUTTONS).all(|p| down(&rows, p) == (p <= place)),
                "{place}"
            );
        }
        assert_eq!(rows, [255; 6]);
        for place in (0..BUTTONS).rev() {
            press(&mut rows, place);
            assert!(
                (0..BUTTONS).all(|p| down(&rows, p) == (p < place)),
                "{place}"
            );
        }
        assert_eq!(rows, [0; 6]);
    }

    #[test]
    fn the_pattern_is_set_by_pressing_its_buttons() {
        let mut rows = [0; 6];
        for place in 0..BUTTONS {
            let row = usize::from(place / COLUMNS);
            if PATTERN[row] & column_bit(place % COLUMNS) != 0 {
                press(&mut rows, place);
            }
        }
        assert_eq!(rows, PATTERN);
    }

    #[test]
    fn each_button_is_named_by_its_row_and_column() {
        assert_eq!(place(17, 128), Some(0));
        assert_eq!(place(17, 1), Some(7));
        assert_eq!(place(22, 1), Some(47));
        assert_eq!(place(23, 1), None);
        assert_eq!(place(18, 3), None);
        assert_eq!(bit_of(1143), Some((1101, 128)));
        assert_eq!(bit_of(1190), Some((1106, 1)));
        assert_eq!(bit_of(1191), None);
        assert_eq!(half_of(23), 0);
        assert_eq!(half_of(24), 1);
    }

    #[test]
    fn the_state_is_the_catalogue_s() {
        for row in ROWS {
            let entry = lookup("myst", row).unwrap();
            assert_eq!((entry.values, entry.initial), (256, 0));
            assert_eq!(entry.life(), Some(crate::Life::Card));
        }
        for n in FIRST_DOWN..FIRST_DOWN + BUTTONS {
            let entry = lookup("myst", n).unwrap();
            assert_eq!((entry.values, entry.kind), (2, crate::Kind::Computed));
        }
        let right = lookup("myst", PATTERN_RIGHT).unwrap();
        assert_eq!((right.values, right.kind), (2, crate::Kind::Computed));
        assert_eq!(kept_on(GRID), ROWS);
        assert_eq!(kept_on(FIRST_CLOSE_UP + 47), ROWS);
        assert_eq!(kept_on(HALVES[1]), ROWS);
        assert!(kept_on(4166).is_empty());
    }
}
