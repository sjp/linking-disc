//! A small IR disc with game state, for the stages after lowering.
//!
//! Three scenes of 544 × 333 pixels: a hall with a lever, a dial room and a stair.
//! Every kind of condition, effect and variable life appears at least once:
//!
//! - scene 10, the entry: the lever (button 0) flips variable 1 and shows the hall
//!   again; the still changes (to still 11) while the lever is up, and only then does
//!   the door (button 1) lead to the dial room. Button 2 goes to the stair and steps
//!   variable 4, a set of three flags, round by one;
//! - scene 20, the dial room: entering it steps the dial (variable 2) up by one, up to
//!   5; button 1 turns it back by two, round past 0. The still shows the dial at 5
//!   (still 21) or, failing that, the top flag of variable 4 (still 22). Button 2
//!   enters the room again (without leaving it) while the dial is below 2 or the lever
//!   is down; button 0 goes back to the hall;
//! - scene 30, the stair: variable 3 counts the steps climbed, from 0 each time the
//!   stair is entered from elsewhere, and one more on entering; button 1 climbs a step,
//!   up to 3, and button 2, shown at the top, enters the stair again. The still
//!   changes from the second step (still 31). Button 0 goes back to the hall.
//!
//! [`still`] gives the media reference of each still, numbered as above.

use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Comparison, Condition, ContentHash, Disc, Effect,
    Life, MediaKind, MediaRef, Scene, SceneId, SourceRect, SourceSize, Variable, VariableId,
    Variant,
};

/// The lever: 0 down, 1 up. Kept in save codes.
pub const LEVER: VariableId = VariableId(1);
/// The dial, 0 to 5, starting at 2.
pub const DIAL: VariableId = VariableId(2);
/// The steps climbed on the stair, 0 to 3, while on it.
pub const STEPS: VariableId = VariableId(3);
/// Three flags, as bits; stepped round as a number from 0 to 7.
pub const FLAGS: VariableId = VariableId(4);

/// The still numbered `n`.
pub fn still(n: u8) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind: MediaKind::Still,
    }
}

fn rect(left: i32, right: i32) -> SourceRect {
    SourceRect {
        left,
        top: 60,
        right,
        bottom: 280,
    }
}

fn button(
    id: u32,
    left: i32,
    hint: ButtonHint,
    effects: Vec<Effect>,
    go_to: Option<u32>,
) -> Button {
    Button {
        id: ButtonId(id),
        rect: rect(left, left + 120),
        action: Action {
            effects,
            go_to: go_to.map(SceneId),
        },
        hint,
        when: None,
    }
}

fn scene(id: u32, still_number: u8, buttons: Vec<Button>) -> Scene {
    Scene {
        id: SceneId(id),
        still: still(still_number),
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons,
        source_size: SourceSize {
            width: 544,
            height: 333,
        },
    }
}

fn step(variable: VariableId, add: bool, amount: u16, at_end: AtEnd) -> Effect {
    if add {
        Effect::Add {
            variable,
            amount,
            at_end,
        }
    } else {
        Effect::Subtract {
            variable,
            amount,
            at_end,
        }
    }
}

fn compare(variable: VariableId, op: Comparison, value: u16) -> Condition {
    Condition::Compare {
        variable,
        op,
        value,
    }
}

/// The disc described in the [module documentation](self).
pub fn stateful_disc() -> Disc {
    let mut hall = scene(
        10,
        10,
        vec![
            button(
                0,
                20,
                ButtonHint::Use,
                vec![Effect::Toggle { variable: LEVER }],
                None,
            ),
            button(1, 200, ButtonHint::Forward, Vec::new(), Some(20)),
            button(
                2,
                400,
                ButtonHint::Right,
                vec![step(FLAGS, true, 1, AtEnd::Wrap)],
                Some(30),
            ),
        ],
    );
    hall.variants = vec![Variant {
        when: Condition::equals(LEVER, 1),
        still: still(11),
    }];
    hall.buttons[1].when = Some(Condition::equals(LEVER, 1));

    let mut dial = scene(
        20,
        20,
        vec![
            button(0, 20, ButtonHint::Left, Vec::new(), Some(10)),
            button(
                1,
                200,
                ButtonHint::Use,
                vec![step(DIAL, false, 2, AtEnd::Wrap)],
                None,
            ),
            button(2, 400, ButtonHint::Forward, Vec::new(), Some(20)),
        ],
    );
    dial.on_enter = vec![step(DIAL, true, 1, AtEnd::Clamp)];
    dial.variants = vec![
        Variant {
            when: compare(DIAL, Comparison::Ge, 5),
            still: still(21),
        },
        Variant {
            when: Condition::AnyBits {
                variable: FLAGS,
                mask: 0b100,
            },
            still: still(22),
        },
    ];
    dial.buttons[2].when = Some(Condition::Or(vec![
        compare(DIAL, Comparison::Lt, 2),
        Condition::Not(Box::new(Condition::equals(LEVER, 1))),
    ]));

    let mut stair = scene(
        30,
        30,
        vec![
            button(0, 20, ButtonHint::Left, Vec::new(), Some(10)),
            button(
                1,
                200,
                ButtonHint::Use,
                vec![step(STEPS, true, 1, AtEnd::Clamp)],
                None,
            ),
            button(2, 400, ButtonHint::Forward, Vec::new(), Some(30)),
        ],
    );
    stair.on_enter = vec![step(STEPS, true, 1, AtEnd::Wrap)];
    stair.variants = vec![Variant {
        when: compare(STEPS, Comparison::Ge, 2),
        still: still(31),
    }];
    stair.buttons[2].when = Some(Condition::And(vec![
        Condition::equals(STEPS, 3),
        Condition::Not(Box::new(compare(DIAL, Comparison::Gt, 5))),
    ]));

    let variable = |id, values, initial, life| Variable {
        id,
        values,
        initial,
        life,
    };
    Disc {
        scenes: vec![hall, dial, stair],
        entry: SceneId(10),
        variables: vec![
            variable(LEVER, 2, 0, Life::Progress),
            variable(DIAL, 6, 2, Life::Game),
            variable(STEPS, 4, 0, Life::Local(vec![SceneId(30)])),
            variable(FLAGS, 8, 0, Life::Game),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disc_is_valid() {
        let disc = stateful_disc();
        disc.validate().unwrap();
        assert!(!disc.is_stateless());
    }
}
