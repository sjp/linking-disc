//! Selenitic's sound receiver as the disc carries it. In the game the receiver's card
//! (1245) has five buttons that pick a sound source, two arrows that turn the dish
//! round a full circle of 3,600 angles while held, faster the longer they are held, and
//! digits that show the picked source's angle; the engine keeps an angle for each
//! source, and the sound tells how near it is to the angle the engine holds for that
//! source: static, a "near" sound with the arrow that points towards it blinking, or
//! the source's own sound at the angle itself, but only while the source's emitter is
//! switched on.
//!
//! On the disc each arrow is a button that steps the angle to the next of a few stops:
//! every ten degrees round the circle, and, for each source, the angle the engine holds
//! and the two ends of the band around it where the near sound plays. The receiver's
//! card shows the first source, and each other source has a card of its own, a copy of
//! the receiver's card on which that source's button is lit, its angle's digits shown
//! and its angle stepped; a source's button shows its card. Until sound comes, the
//! arrows carry the hint: with the source's emitter on, the arrow pointing towards the
//! engine's angle is lit within the band, and both arrows at the angle itself. The
//! engine's angles are here as plain facts. `docs/puzzles.md` (Selenitic: the sound
//! receiver) describes the design.

use ld_mohawk::{Action, Opcode};

use crate::actions::{Band, Case, ControlButton, Write};
use crate::nav::NO_VARIABLE;
use crate::safe::with_copies;
use crate::{Hotspot, Stack};

/// The receiver's card, which shows the first source.
pub(crate) const RECEIVER: u16 = 1245;
/// The cards of the sources, in the order of the engine's sources: the receiver's own
/// card, then copies of it numbered as the card followed by the source's place.
pub(crate) const CARDS: [u16; 5] = [RECEIVER, 12451, 12452, 12453, 12454];
/// The angle of each source, by the engine's order of sources, catalogue numbers 1102
/// to 1106: the engine keeps tenths of a degree, the disc the stop.
pub(crate) const ANGLES: [u16; 5] = [1102, 1103, 1104, 1105, 1106];
/// The emitter whose sound each source carries: the water, the volcano, the clock, the
/// crystals and the wind.
const EMITTERS: [u16; 5] = [3, 1, 2, 4, 0];
/// The angle the engine holds for each source, in tenths of a degree.
const TARGETS: [u16; 5] = [1534, 1303, 556, 150, 2122];
/// The near sound plays from one tenth to `NEAR` − 1 tenths either side of the angle.
const NEAR: u16 = 50;
/// The tenths of a degree in a full circle, and between two stops round it.
const CIRCLE: u16 = 3600;
const STEP: u16 = 100;
/// The stops of each source: every [`STEP`] round the circle, the engine's angle and
/// the band's two ends.
pub(crate) const STOPS: u16 = CIRCLE / STEP + 3;

/// The first handler of the source buttons, the first source's; the others follow.
const SOURCE_HANDLER: u16 = 105;
/// The handler that plays the source's sound after its button, the sigma button's, and
/// the receiver's card entry.
const SOUND: u16 = 111;
pub(crate) const SIGMA: u16 = 102;
pub(crate) const RECEIVER_INIT: u16 = 203;
/// The arrows, by their mouse-down, drag and mouse-up handlers: right turns the angle
/// up, left down.
pub(crate) const RIGHT: [u16; 3] = [103, 116, 117];
pub(crate) const LEFT: [u16; 3] = [104, 116, 117];

/// The catalogue numbers of the image lists of the card: the arrows' lights, right and
/// left, and the angle's four digits, thousands first.
const RIGHT_LIGHT: u16 = 18;
const LEFT_LIGHT: u16 = 19;
const DIGITS: [u16; 4] = [14, 15, 16, 17];
/// The numbers that the cards' copies read in their place, for each source: the
/// digits from 1107 (four for each source), then the arrows' lights from 1127 (right
/// and left for each source).
const FIRST_DIGIT: u16 = 1107;
const FIRST_LIGHT: u16 = 1127;
/// An arrow's light: off, lit yellow (the near blink).
const NEAR_LIGHT: u16 = 2;

/// Each source's arrows' lights, as their numbers: what the receiver's `INIT` handler
/// draws, which the card does not draw itself.
pub(crate) const LIGHTS: [u16; 10] = {
    let mut lights = [0; 10];
    let mut i = 0;
    while i < 10 {
        lights[i] = FIRST_LIGHT + i as u16;
        i += 1;
    }
    lights
};

/// The angles of a source's stops, in tenths of a degree, from 0 up.
pub(crate) fn stops(source: usize) -> Vec<u16> {
    let target = TARGETS[source];
    let mut stops: Vec<u16> = (0..CIRCLE / STEP).map(|n| n * STEP).collect();
    stops.extend([target - (NEAR - 1), target, target + (NEAR - 1)]);
    stops.sort_unstable();
    stops.dedup();
    stops
}

/// The angle of a source's stop.
fn angle(source: usize, stop: u16) -> u16 {
    stops(source)[usize::from(stop)]
}

/// The digit of a source's angle at a stop, by its place from the thousands.
fn digit(source: usize, place: u32, stop: u16) -> u16 {
    angle(source, stop) / 10u16.pow(3 - place) % 10
}

/// The light of an arrow (`right` or left) for a source at a stop with its emitter on
/// or off: lit while the engine's angle is within the band on the arrow's side, and
/// both at the angle itself, as the near sound and the source's own would tell.
fn light(source: usize, right: bool, stop: u16, emitter: u16) -> u16 {
    let (at, target) = (angle(source, stop), TARGETS[source]);
    let towards = if right {
        target.checked_sub(at)
    } else {
        at.checked_sub(target)
    };
    match towards {
        _ if emitter == 0 => 0,
        Some(d) if d < NEAR => NEAR_LIGHT,
        _ => 0,
    }
}

/// A formula of the catalogue: the number, the numbers it is computed from and how.
type Formula = (u16, &'static [u16], fn(&[u16]) -> u16);

/// The numbers each source's card reads, by the source: its angle, and its angle and
/// its emitter.
const ANGLE_OF: [&[u16]; 5] = [&[1102], &[1103], &[1104], &[1105], &[1106]];
const ANGLE_AND_EMITTER: [&[u16]; 5] = [
    &[1102, EMITTERS[0]],
    &[1103, EMITTERS[1]],
    &[1104, EMITTERS[2]],
    &[1105, EMITTERS[3]],
    &[1106, EMITTERS[4]],
];

macro_rules! digits {
    ($($s:literal),*) => {
        [$([
            (FIRST_DIGIT + 4 * $s, ANGLE_OF[$s], |v: &[u16]| digit($s, 0, v[0])),
            (FIRST_DIGIT + 4 * $s + 1, ANGLE_OF[$s], |v: &[u16]| digit($s, 1, v[0])),
            (FIRST_DIGIT + 4 * $s + 2, ANGLE_OF[$s], |v: &[u16]| digit($s, 2, v[0])),
            (FIRST_DIGIT + 4 * $s + 3, ANGLE_OF[$s], |v: &[u16]| digit($s, 3, v[0])),
        ]),*]
    };
}

macro_rules! lights {
    ($($s:literal),*) => {
        [$([
            (FIRST_LIGHT + 2 * $s, ANGLE_AND_EMITTER[$s], |v: &[u16]| light($s, true, v[0], v[1])),
            (FIRST_LIGHT + 2 * $s + 1, ANGLE_AND_EMITTER[$s], |v: &[u16]| light($s, false, v[0], v[1])),
        ]),*]
    };
}

/// The computed numbers the cards of the sources read: each source's digits, from its
/// angle, and its arrows' lights, from its angle and its emitter.
pub(crate) const DIGIT_FORMULAS: [[Formula; 4]; 5] = digits!(0, 1, 2, 3, 4);
pub(crate) const LIGHT_FORMULAS: [[Formula; 2]; 5] = lights!(0, 1, 2, 3, 4);

/// The formula of a computed number of the receiver, if it is one.
pub(crate) fn formula(number: u16) -> Option<Formula> {
    DIGIT_FORMULAS
        .iter()
        .flatten()
        .chain(LIGHT_FORMULAS.iter().flatten())
        .find(|f| f.0 == number)
        .copied()
}

/// The source a card shows, if it is one of the receiver's.
fn source_of(card: u16) -> Option<usize> {
    CARDS.iter().position(|&c| c == card)
}

/// The state a card of the receiver keeps though it reads only its own source's angle:
/// every source's angle, so that going from one source's card to another keeps them.
pub(crate) fn kept_on(card: u16) -> &'static [u16] {
    match source_of(card) {
        Some(_) => &ANGLES,
        None => &[],
    }
}

/// An arrow's buttons on `card`: the angle of the card's source a stop up (right) or
/// down, going round. `None` on any other card.
pub(crate) fn arrow_buttons(card: u16, right: bool) -> Option<Vec<ControlButton>> {
    let source = source_of(card)?;
    let by = if right { 1 } else { STOPS - 1 };
    Some(vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case::new(Vec::new(), vec![Write::Turn(ANGLES[source], by)])],
    }])
}

/// The cases of the receiver's handlers: a source's button, its sound, the sigma
/// button and the card's entry change nothing the disc keeps (the source is the card
/// shown, and the sounds come later). `None` for any other handler.
pub(crate) fn handler_cases(number: u16) -> Option<Vec<Case>> {
    let sources = SOURCE_HANDLER..SOURCE_HANDLER + 5;
    (sources.contains(&number) || [SOUND, SIGMA, RECEIVER_INIT].contains(&number)).then(Vec::new)
}

/// The source a hotspot picks, by the engine's order: a script that calls a source's
/// handler.
fn source_button(hotspot: &Hotspot) -> Option<usize> {
    let action = hotspot.action.as_ref().ok()?;
    action
        .scripts()
        .iter()
        .flat_map(|s| &s.entries)
        .find_map(|e| match e.opcode {
            Opcode::Handler(n) if (SOURCE_HANDLER..SOURCE_HANDLER + 5).contains(&n) => {
                Some(usize::from(n - SOURCE_HANDLER))
            }
            _ => None,
        })
}

/// `stack` with the cards of the sources, if it is Selenitic with the receiver: the
/// receiver's card shows the first source and each copy another. On each, a source's
/// button shows the source's card unless it is the one shown, which is lit and the
/// others not; the digits and the arrows' lights read the source's own numbers. `None`
/// if the stack has no source to pick.
pub(crate) fn with_cards(stack: &Stack) -> Option<Stack> {
    if stack.name != "selen" {
        return None;
    }
    let mut out = with_copies(stack, RECEIVER, &CARDS, source_button)?;
    for (source, id) in CARDS.iter().enumerate() {
        let card = out.cards.get_mut(id).expect("a card of the receiver");
        for hotspot in &mut card.hotspots {
            let picks = source_button(hotspot);
            let Ok(Action::Switch { rest, .. }) = &mut hotspot.action else {
                continue;
            };
            let Some(word) = rest.first_mut() else {
                continue;
            };
            match (picks, *word) {
                // The source shown is lit, as a list with no variable draws its second
                // image; the others are not drawn, which leaves them unlit.
                (Some(picked), _) if picked == source => *word = NO_VARIABLE,
                (Some(_), _) => hotspot.record.flags &= !DRAWS_IMAGES,
                (None, RIGHT_LIGHT) => *word = FIRST_LIGHT + 2 * source as u16,
                (None, LEFT_LIGHT) => *word = FIRST_LIGHT + 2 * source as u16 + 1,
                (None, n) if let Some(place) = DIGITS.iter().position(|&d| d == n) => {
                    *word = FIRST_DIGIT + 4 * source as u16 + place as u16;
                }
                _ => {}
            }
        }
    }
    Some(out)
}

/// The flag bit of a hotspot whose image list is drawn.
const DRAWS_IMAGES: u16 = 1;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    #[test]
    fn each_source_has_its_stops_round_the_circle() {
        for (source, target) in TARGETS.into_iter().enumerate() {
            let stops = stops(source);
            assert_eq!(stops.len(), usize::from(STOPS), "{source}");
            assert_eq!(stops[0], 0);
            assert!(stops.windows(2).all(|w| w[0] < w[1]));
            assert!(stops.contains(&target));
            assert!(stops.iter().all(|&a| a < CIRCLE));
        }
    }

    #[test]
    fn the_arrows_light_only_near_the_engine_s_angle_with_the_emitter_on() {
        for (source, target) in TARGETS.into_iter().enumerate() {
            for stop in 0..STOPS {
                let at = angle(source, stop);
                let (right, left) = (light(source, true, stop, 1), light(source, false, stop, 1));
                let near = at.abs_diff(target) < NEAR;
                assert_eq!(right == NEAR_LIGHT, near && at <= target, "{source} {at}");
                assert_eq!(left == NEAR_LIGHT, near && at >= target, "{source} {at}");
                assert_eq!(light(source, true, stop, 0), 0);
                assert_eq!(light(source, false, stop, 0), 0);
            }
            // Both lit at the engine's angle alone.
            let both: Vec<u16> = (0..STOPS)
                .filter(|&s| light(source, true, s, 1) != 0 && light(source, false, s, 1) != 0)
                .map(|s| angle(source, s))
                .collect();
            assert_eq!(both, vec![target]);
        }
    }

    #[test]
    fn the_digits_show_the_angle() {
        let stop = stops(0).iter().position(|&a| a == TARGETS[0]).unwrap();
        let stop = u16::try_from(stop).unwrap();
        let shown: Vec<u16> = DIGIT_FORMULAS[0].iter().map(|f| (f.2)(&[stop])).collect();
        let at = TARGETS[0];
        assert_eq!(shown, vec![at / 1000, at / 100 % 10, at / 10 % 10, at % 10]);
    }

    #[test]
    fn an_arrow_steps_the_card_s_own_source_round() {
        let [right] = arrow_buttons(12452, true).unwrap().try_into().unwrap();
        assert_eq!(right.cases[0].writes, vec![Write::Turn(1104, 1)]);
        let [left] = arrow_buttons(RECEIVER, false).unwrap().try_into().unwrap();
        assert_eq!(left.cases[0].writes, vec![Write::Turn(1102, STOPS - 1)]);
        assert!(arrow_buttons(1244, true).is_none());
    }

    #[test]
    fn the_numbers_are_the_catalogue_s() {
        for angle in ANGLES {
            let entry = lookup("selen", angle).unwrap();
            assert_eq!(
                (entry.values, entry.life()),
                (CIRCLE, Some(crate::Life::Card))
            );
        }
        for (number, _, _) in DIGIT_FORMULAS.iter().flatten() {
            let entry = lookup("selen", *number).unwrap();
            assert_eq!((entry.kind, entry.values), (crate::Kind::Computed, 10));
        }
        for (number, _, _) in LIGHT_FORMULAS.iter().flatten() {
            let entry = lookup("selen", *number).unwrap();
            assert_eq!((entry.kind, entry.values), (crate::Kind::Computed, 3));
        }
        for emitter in EMITTERS {
            assert!(lookup("selen", emitter).unwrap().name.contains("emitter"));
        }
    }
}
