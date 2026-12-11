//! The brothers' chests of drawers on Stoneship as the disc carries them. In the game
//! a click on one of Sirrus's six drawers (card 2197) or Achenar's seven (card 2004)
//! shuts the drawer open, if any, and slides the drawer open; a click on the open
//! drawer slides it shut. Which drawer is open is var 21 (0 none), kept while the card
//! is shown. The handler that slides a drawer open draws the image list of a hotspot
//! that is not drawn otherwise, its first argument. Sirrus's bottom drawer holds the
//! red page, and its list is drawn by var 35, which reads the drawer and the page
//! together (`age_pages.rs`); Achenar's bottom drawer holds a torn note, whose close-up
//! shuts it again (var 34).
//!
//! On the disc each drawer's script sets var 21 as in the game, the drawers' handlers
//! keep it, and the card draws the open drawer's list while var 21 names it.
//! `docs/puzzles.md` (Stoneship: the chests of drawers) describes the design.

use ld_mohawk::{Action as HotspotAction, Opcode};

use crate::Card;
use crate::actions::{Case, Write};

/// The drawer open: 0 none, or the drawer, top first.
pub(crate) const OPEN: u16 = 21;
/// The handlers that slide a drawer open, Sirrus's and Achenar's: the first argument is
/// the hotspot whose image list is the drawer open.
const SLIDE_OPEN: [u16; 2] = [103, 111];
/// The handlers that slide a drawer shut, and that shut the drawer open, if any.
const SLIDE_SHUT: u16 = 104;
const SHUT_OPEN: u16 = 125;
/// The entry of Achenar's chest, which shows his bottom drawer open on the way back
/// from the torn note's close-up.
const ACHENAR_INIT: u16 = 209;

/// The cases of the drawers' handlers: shutting a drawer, and shutting the one open,
/// leave none open; sliding one open only draws it, and Achenar's chest's entry only
/// switches hotspots, which the disc does by var 21. `None` for any other handler.
pub(crate) fn handler_cases(number: u16) -> Option<Vec<Case>> {
    match number {
        SLIDE_SHUT | SHUT_OPEN => Some(vec![Case::always(vec![Write::Set(OPEN, 0)])]),
        n if SLIDE_OPEN.contains(&n) || n == ACHENAR_INIT => Some(Vec::new()),
        _ => None,
    }
}

/// The drawers that the scripts of `card` open: each value of var 21 a script sets
/// with the hotspot whose image list the script's handler draws as that drawer open.
pub(crate) fn opened(card: &Card) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    for hotspot in &card.hotspots {
        let Ok(HotspotAction::Script(script)) = &hotspot.action else {
            continue;
        };
        let set = script.entries.iter().find_map(|e| {
            (e.opcode == Opcode::SetVariable && e.var == OPEN)
                .then(|| e.args.first().copied())
                .flatten()
        });
        let drawn = script.entries.iter().find_map(|e| match e.opcode {
            Opcode::Handler(n) if SLIDE_OPEN.contains(&n) => e.args.first().copied(),
            _ => None,
        });
        if let (Some(drawer), Some(list)) = (set, drawn)
            && drawer != 0
        {
            out.push((drawer, list));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutting_leaves_no_drawer_open() {
        for handler in [SLIDE_SHUT, SHUT_OPEN] {
            let cases = handler_cases(handler).unwrap();
            assert_eq!(cases[0].writes, [Write::Set(OPEN, 0)]);
        }
        assert_eq!(handler_cases(103), Some(Vec::new()));
        assert_eq!(handler_cases(105), None);
    }
}
