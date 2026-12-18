//! The scenes split, unseen, into copies by a range of their state, so that no scene
//! has more looks than one titleset of a DVD built with dvdauthor holds
//! (`docs/dvd-limits.md`, Scenes split into copies). Each copy holds only the looks of
//! its range; every way in goes to the right copy, and the copies show exactly what the
//! scene showed ([`Disc::split_scene`]).

use ld_ir::{Disc, SceneId, Split, VariableId};

use crate::Error;
use crate::book::BOOK_PAGE;
use crate::generator::{GENERATOR, VOLTAGE};
use crate::imager::SELECTION;
use crate::maze::POSITION;
use crate::rocket::CLOSE_UPS;
use crate::state::variable_id;
use crate::tower::TOWER;
use crate::variants::SCRATCH;

/// The state a scene is split by.
#[derive(Clone, Copy, Debug)]
enum By {
    /// A catalogued number of the stack.
    Number(u16),
    /// The scene's card's own scratch value.
    Scratch,
}

/// The scenes split, by archive and card: the state, and the first value of each copy
/// after the first. The split points leave each copy well under 98 menus on the real
/// disc (`docs/dvd-limits.md` gives the counts).
const SPLITS: &[(&str, u16, By, &[u16])] = &[
    // The maze runner's cockpit, by the car's position (8 headings at each place, the
    // two stations last): nine places each, so that a turn stays in its copy.
    ("selen", 1191, By::Number(POSITION), &[72, 144, 216]),
    // The generator room, by the voltage on the dials.
    ("myst", GENERATOR, By::Number(VOLTAGE), &[40]),
    // The combination book, by the spread. The book always opens at its first spread,
    // so the way in needs no choice.
    ("myst", 4059, By::Number(BOOK_PAGE), &[75]),
    // The dock imager's panel, by the selection.
    ("myst", 4709, By::Number(SELECTION), &[34, 67]),
    // The tower map, by the tower's position.
    ("myst", 4378, By::Number(TOWER), &[2, 4]),
    // The rocket's slider close-ups, by the book on the panel: put away, or shown or
    // open. Every way in puts it away, so it needs no choice.
    ("myst", CLOSE_UPS[0], By::Scratch, &[1]),
    ("myst", CLOSE_UPS[1], By::Scratch, &[1]),
    ("myst", CLOSE_UPS[2], By::Scratch, &[1]),
    ("myst", CLOSE_UPS[3], By::Scratch, &[1]),
    ("myst", CLOSE_UPS[4], By::Scratch, &[1]),
];

/// The values of the state a scene split by a catalogued number is shown in, if it is
/// one such scene or a copy of one: the number, and the range of its values (the
/// scene itself keeps the first). Play is in the scene only while the number is in it.
pub(crate) fn range_of(stack: &str, scene: SceneId) -> Option<(u16, std::ops::Range<u16>)> {
    let card = (scene.0 & 0xFFFF) as u16;
    let copy = if scene.0 & 0x8000_0000 != 0 && !scene.is_screen() {
        usize::from((scene.0 >> 16 & 0x7FFF) as u16)
    } else {
        0
    };
    let &(_, _, by, starts) = SPLITS.iter().find(|s| s.0 == stack && s.1 == card)?;
    let By::Number(number) = by else {
        return None;
    };
    let low = copy
        .checked_sub(1)
        .map_or(Some(0), |k| starts.get(k).copied())?;
    let high = starts.get(copy).copied().unwrap_or(u16::MAX);
    Some((number, low..high))
}

/// The ID of copy `copy` (counted from 1) of card `card`'s scene: the card in the lower
/// 16 bits, as for every scene, and above it a mark no card zoomed into from has.
pub(crate) fn copy_id(card: u16, copy: u16) -> SceneId {
    SceneId(0x8000_0000 | u32::from(copy) << 16 | u32::from(card))
}

/// The scene a scene is a hidden copy of, or the scene itself if it is none: the
/// scene the player sees it as.
pub fn original_scene(scene: SceneId) -> SceneId {
    if scene.0 & 0x8000_0000 != 0 && !scene.is_screen() {
        SceneId(scene.0 & 0xFFFF)
    } else {
        scene
    }
}

/// Splits the scenes of stack `stack` that [`SPLITS`] lists and the disc has, by state
/// the disc has. Gives the number of copies added.
pub(crate) fn split_scenes(stack: &str, disc: &mut Disc) -> Result<usize, Error> {
    let mut added = 0;
    for &(name, card, by, starts) in SPLITS {
        let scene = SceneId(card.into());
        let variable = match by {
            By::Number(n) => variable_id(name, n),
            By::Scratch => VariableId(u32::from(card) << 16 | u32::from(SCRATCH)),
        };
        let Some(values) = disc.variable(variable).map(|v| v.values) else {
            continue;
        };
        // A disc made for a test may hold fewer values than the game.
        let starts: Vec<u16> = starts.iter().copied().filter(|&s| s < values).collect();
        if name != stack || disc.scene(scene).is_none() || starts.is_empty() {
            continue;
        }
        let copies: Vec<SceneId> = (1..=starts.len())
            .map(|k| copy_id(card, u16::try_from(k).expect("few copies")))
            .collect();
        let count = starts.len();
        disc.split_scene(&Split {
            scene,
            variable,
            starts,
            copies,
        })?;
        added += count;
    }
    Ok(added)
}
