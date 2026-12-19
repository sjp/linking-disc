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
//! [`still`] gives the media reference of each still, numbered as above. [`Model`]
//! plays any disc with state by the IR's own semantics, for comparing a compiled
//! program against.

use std::collections::BTreeMap;

use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Checkpoints, Comparison, Condition, ContentHash,
    Disc, Effect, Kept, Life, MediaKind, MediaRef, Region, Restore, Scene, SceneId, SourceRect,
    SourceSize, Variable, VariableId, Variant,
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
            clips: Vec::new(),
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
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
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
        motion: None,
        cue: None,
        sound: None,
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
            motion: None,
            cue: None,
            sound: None,
        },
        Variant {
            when: Condition::AnyBits {
                variable: FLAGS,
                mask: 0b100,
            },
            still: still(22),
            motion: None,
            cue: None,
            sound: None,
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
        motion: None,
        cue: None,
        sound: None,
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
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

/// [`stateful_disc`] with save codes: the lever, the dial and the flags are progress,
/// the flags kept in their upper two bits only (the lowest given back when both are
/// set), and two checkpoints: the hall, which a code shown in the hall or the dial
/// room names, and the stair.
pub fn checkpointed_disc() -> Disc {
    let mut disc = stateful_disc();
    for v in &mut disc.variables {
        if [LEVER, DIAL, FLAGS].contains(&v.id) {
            v.life = Life::Progress;
        }
    }
    disc.checkpoints = Some(Checkpoints {
        scenes: vec![SceneId(10), SceneId(30)],
        kept: vec![Kept {
            variable: FLAGS,
            low: 1,
            width: 2,
        }],
        restore: vec![Restore {
            when: Condition::equals(FLAGS, 6),
            effect: Effect::Add {
                variable: FLAGS,
                amount: 1,
                at_end: AtEnd::Clamp,
            },
        }],
        regions: vec![Region {
            checkpoint: SceneId(10),
            scenes: vec![SceneId(10), SceneId(20)],
        }],
    });
    disc
}

/// The IR's own state of play on a disc: the scene play is in and each variable's
/// value, changed as the IR says entering scenes and pressing buttons do.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Model {
    /// The scene play is in.
    pub scene: SceneId,
    /// Each variable's value.
    pub values: BTreeMap<VariableId, u16>,
}

impl Model {
    /// The state once play has entered the entry scene of `disc`.
    pub fn start(disc: &Disc) -> Model {
        let mut m = Model {
            scene: disc.entry,
            values: disc.variables.iter().map(|v| (v.id, v.initial)).collect(),
        };
        m.enter(disc, disc.entry, None);
        m
    }

    /// The value of `variable`.
    pub fn value(&self, variable: VariableId) -> u16 {
        self.values[&variable]
    }

    /// Applies `effects` in order.
    pub fn apply(&mut self, disc: &Disc, effects: &[Effect]) {
        for e in effects {
            let v = disc
                .variable(e.variable())
                .expect("the disc has the variable");
            let now = self.values[&v.id];
            self.values.insert(v.id, e.apply(now, v.values));
        }
    }

    /// Enters scene `to` from scene `from` (none for the start of play): resets the
    /// local variables of `to` that `from` does not share, then runs its `on_enter`.
    pub fn enter(&mut self, disc: &Disc, to: SceneId, from: Option<SceneId>) {
        for v in &disc.variables {
            if let Life::Local(list) = &v.life
                && list.contains(&to)
                && !from.is_some_and(|f| list.contains(&f))
            {
                self.values.insert(v.id, v.initial);
            }
        }
        self.apply(
            disc,
            &disc.scene(to).expect("the disc has the scene").on_enter,
        );
        self.scene = to;
    }

    /// Presses `button` of the current scene.
    pub fn press(&mut self, disc: &Disc, button: &Button) {
        self.apply(disc, &button.action.effects);
        if let Some(to) = button.action.go_to {
            let here = self.scene;
            self.enter(disc, to, Some(here));
        }
    }

    /// The still the current scene shows.
    pub fn still(&self, disc: &Disc) -> MediaRef {
        let value = |v: VariableId| self.value(v);
        disc.scene(self.scene)
            .expect("the disc has the scene")
            .still_in(&value)
    }

    /// The buttons the current scene shows, in IR order.
    pub fn buttons<'a>(&self, disc: &'a Disc) -> Vec<&'a Button> {
        let value = |v: VariableId| self.value(v);
        disc.scene(self.scene)
            .expect("the disc has the scene")
            .buttons
            .iter()
            .filter(|b| b.shown_in(&value))
            .collect()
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
