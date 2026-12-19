//! Hidden copies: a scene split, unseen by the player, into copies that each hold one
//! range of a variable's values.
//!
//! A scene whose looks multiply with one variable can be split by ranges of that
//! variable's values ([`Disc::split_scene`]). Each copy is a scene of its own, with only
//! the stills and buttons the scene can show while the variable is in the copy's range,
//! so each has fewer looks than the scene had. Every way into the scene goes to the
//! copy of the range the variable arrives with, a button that changes the variable
//! within the scene goes to the copy of its new range when it leaves its own, and play
//! is the same as with the one scene.
//!
//! Within a copy, every condition is written so that it reads the variable as if held
//! to the copy's range: a value below the range is read as the range's first value, one
//! above it as its last. A copy is only shown with the variable in its range, so this
//! changes nothing it shows, and every value the conditions can be tried with gives
//! one of the copy's own looks.
//!
//! A scene's `on_enter` effects move onto the ways in: each button that went to the
//! scene applies them after its own, and the copies have none, so that a button that
//! went nowhere goes to another copy without them. An effect on a variable that the
//! move into the scene resets ([`Life::Local`]) is left out, which is the same only if
//! the effects give the variable its initial value back; a scene for which they do not,
//! or that play can start in or a save code can put play in, is not split.

use std::collections::BTreeSet;

use thiserror::Error;

use crate::{
    Action, Button, ButtonId, Comparison, Condition, Disc, Effect, Life, Scene, SceneId, VariableId,
};

/// What a further part of a button, going to another copy, adds to the button's ID for
/// each copy: the part that goes to copy `k` (counted from 0) has the button's ID plus
/// `(k + 1)` times this, unless it is the button's first part, which keeps its ID.
pub const COPY_BUTTON_STEP: u32 = 10_000;

/// How to split a scene: by which variable, where each copy's range starts, and the IDs
/// of the copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The scene split. Its first copy keeps its ID.
    pub scene: SceneId,
    /// The variable whose values the copies divide.
    pub variable: VariableId,
    /// The first value of each copy after the first, in increasing order, each above 0
    /// and within the variable's range. The first copy holds the values from 0 up to
    /// the first of these.
    pub starts: Vec<u16>,
    /// The IDs of the copies after the first, one per start.
    pub copies: Vec<SceneId>,
}

/// Why a scene cannot be split.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SplitError {
    /// The scene does not exist.
    #[error("{0} does not exist")]
    NoScene(SceneId),
    /// The variable does not exist.
    #[error("{0} does not exist")]
    NoVariable(VariableId),
    /// The starts are not increasing, are 0, are out of the variable's range, or do not
    /// match the copies one for one.
    #[error("the ranges to split {0} into are not well formed")]
    Ranges(SceneId),
    /// A copy's ID is that of a scene that exists, or kept for the disc's own screens.
    #[error("{0} is not free for a copy")]
    Taken(SceneId),
    /// Play starts in the scene.
    #[error("play starts in {0}, which a split cannot choose a copy for")]
    Entry(SceneId),
    /// A save code can put play in the scene.
    #[error("{0} is a checkpoint, which a split cannot choose a copy for")]
    Checkpoint(SceneId),
    /// A way into the scene resets a variable that the scene's `on_enter` effects then
    /// change, which they would no longer do once moved before the reset.
    #[error("{scene}'s on_enter effects change {variable}, which the way in from {from} resets")]
    EnterAfterReset {
        /// The scene.
        scene: SceneId,
        /// The scene the way in is from.
        from: SceneId,
        /// The variable.
        variable: VariableId,
    },
    /// A part of a button would have the ID of another button of its scene.
    #[error("{scene}: a part of a button going to a copy would repeat {button}")]
    ButtonClash {
        /// The scene.
        scene: SceneId,
        /// The repeated ID.
        button: ButtonId,
    },
}

/// A condition, or that it always or never holds.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Tri {
    Never,
    Always,
    When(Condition),
}

impl Tri {
    fn not(self) -> Tri {
        match self {
            Tri::Never => Tri::Always,
            Tri::Always => Tri::Never,
            Tri::When(c) => Tri::When(match c {
                Condition::Not(inner) => *inner,
                c => Condition::Not(Box::new(c)),
            }),
        }
    }

    fn all(parts: impl IntoIterator<Item = Tri>) -> Tri {
        let mut list = Vec::new();
        for part in parts {
            match part {
                Tri::Never => return Tri::Never,
                Tri::Always => {}
                Tri::When(Condition::And(more)) => list.extend(more),
                Tri::When(c) => list.push(c),
            }
        }
        match list.len() {
            0 => Tri::Always,
            1 => Tri::When(list.pop().expect("one")),
            _ => Tri::When(Condition::And(list)),
        }
    }

    fn any(parts: impl IntoIterator<Item = Tri>) -> Tri {
        let mut list = Vec::new();
        for part in parts {
            match part {
                Tri::Always => return Tri::Always,
                Tri::Never => {}
                Tri::When(Condition::Or(more)) => list.extend(more),
                Tri::When(c) => list.push(c),
            }
        }
        match list.len() {
            0 => Tri::Never,
            1 => Tri::When(list.pop().expect("one")),
            _ => Tri::When(Condition::Or(list)),
        }
    }

    fn of(when: Option<&Condition>) -> Tri {
        when.map_or(Tri::Always, |c| Tri::When(c.clone()))
    }
}

/// A variable and the values it is taken to hold, for rewriting conditions.
struct Held {
    variable: VariableId,
    values: u16,
    /// For each value, whether it is one of those held.
    domain: Vec<bool>,
}

impl Held {
    /// The value a condition reads in place of `u`: `u` if it is held, else the
    /// nearest held value below it, else the first held value.
    fn read_as(&self, u: u16) -> u16 {
        (0..=u)
            .rev()
            .find(|&w| self.domain[usize::from(w)])
            .or_else(|| (0..self.values).find(|&w| self.domain[usize::from(w)]))
            .expect("at least one value is held")
    }

    /// `c` with every test of the variable replaced by one that gives, for any value,
    /// what `c` gives for the value it is read as, and simplified where that always or
    /// never holds.
    fn restrict(&self, c: &Condition) -> Tri {
        match c {
            Condition::Compare { variable, .. } | Condition::AnyBits { variable, .. }
                if *variable == self.variable =>
            {
                let holds = |u: u16| c.holds(&|_| u);
                let held = (0..self.values).filter(|&u| self.domain[usize::from(u)]);
                if held.clone().all(holds) {
                    return Tri::Always;
                }
                if !held.clone().any(holds) {
                    return Tri::Never;
                }
                values_where(self.variable, self.values, |u| holds(self.read_as(u)))
            }
            Condition::Compare { .. } | Condition::AnyBits { .. } => Tri::When(c.clone()),
            Condition::And(list) => Tri::all(list.iter().map(|c| self.restrict(c))),
            Condition::Or(list) => Tri::any(list.iter().map(|c| self.restrict(c))),
            Condition::Not(c) => self.restrict(c).not(),
        }
    }

    fn restrict_tri(&self, t: Tri) -> Tri {
        match t {
            Tri::When(c) => self.restrict(&c),
            t => t,
        }
    }
}

/// The condition that `variable`, of `values` values, holds one of the values for
/// which `f` is true: comparisons for each stretch of such values, or for each stretch
/// of the others where there are fewer of those.
fn values_where(variable: VariableId, values: u16, f: impl Fn(u16) -> bool) -> Tri {
    let stretches = |want: bool| {
        let mut out: Vec<(u16, u16)> = Vec::new();
        for u in 0..values {
            if f(u) == want {
                match out.last_mut() {
                    Some((_, end)) if *end + 1 == u => *end = u,
                    _ => out.push((u, u)),
                }
            }
        }
        out
    };
    let compare = |op, value| {
        Tri::When(Condition::Compare {
            variable,
            op,
            value,
        })
    };
    let within = |list: Vec<(u16, u16)>| {
        Tri::any(list.into_iter().map(|(low, high)| {
            if low == high && low > 0 && high + 1 < values {
                return compare(Comparison::Eq, low);
            }
            let above = (low > 0).then(|| compare(Comparison::Ge, low));
            let below = (high + 1 < values).then(|| compare(Comparison::Le, high));
            Tri::all(above.into_iter().chain(below))
        }))
    };
    let (yes, no) = (stretches(true), stretches(false));
    if no.len() < yes.len() {
        within(no).not()
    } else {
        within(yes)
    }
}

/// The value effects leave in `variable`, of `values` values, that held `u`.
fn after(effects: &[Effect], variable: VariableId, values: u16, u: u16) -> u16 {
    effects
        .iter()
        .filter(|e| e.variable() == variable)
        .fold(u, |v, e| e.apply(v, values))
}

/// A part of a button: where it goes, with which effects, for which values of the
/// variable before it is pressed.
struct Part {
    copy: usize,
    go_to: Option<SceneId>,
    effects: Vec<Effect>,
    before: Vec<bool>,
}

impl Disc {
    /// Splits a scene into copies by ranges of a variable, as the [module](self)
    /// describes: the first copy keeps the scene's ID, the others take those of
    /// `split.copies`, and each holds the values from its start up to the next copy's.
    /// Every variable local to the scene is local to every copy, and every region of the
    /// checkpoints that lists the scene lists every copy.
    ///
    /// Each button that goes to the scene becomes one part for each copy the variable
    /// can arrive in, shown only for the values that arrive there, and each button of a
    /// copy that goes nowhere one part for its copy and one for each other copy its
    /// change to the variable can take it to. A part keeps the button's ID, or adds
    /// [`COPY_BUTTON_STEP`] times one more than its copy's number if another part
    /// keeps it.
    ///
    /// The disc must be sorted by ID; it is again afterwards.
    pub fn split_scene(&mut self, split: &Split) -> Result<(), SplitError> {
        let Split {
            scene: id,
            variable,
            ref starts,
            ref copies,
        } = *split;
        let at = self
            .scenes
            .iter()
            .position(|s| s.id == id)
            .ok_or(SplitError::NoScene(id))?;
        let var = self
            .variable(variable)
            .ok_or(SplitError::NoVariable(variable))?
            .clone();
        let values = var.values;
        let increasing = starts.windows(2).all(|w| w[0] < w[1]);
        if starts.is_empty()
            || starts.len() != copies.len()
            || !increasing
            || starts[0] == 0
            || *starts.last().expect("not empty") >= values
        {
            return Err(SplitError::Ranges(id));
        }
        let existing: BTreeSet<SceneId> = self.scenes.iter().map(|s| s.id).collect();
        let mut fresh = BTreeSet::new();
        for &copy in copies {
            if existing.contains(&copy) || copy.is_screen() || !fresh.insert(copy) {
                return Err(SplitError::Taken(copy));
            }
        }
        if self.entry == id {
            return Err(SplitError::Entry(id));
        }
        if let Some(checkpoints) = &self.checkpoints
            && checkpoints.scenes.contains(&id)
        {
            return Err(SplitError::Checkpoint(id));
        }

        let ids: Vec<SceneId> = std::iter::once(id).chain(copies.iter().copied()).collect();
        let copy_of = |u: u16| starts.iter().filter(|&&s| s <= u).count();
        let ranges: Vec<Vec<bool>> = (0..ids.len())
            .map(|k| (0..values).map(|u| copy_of(u) == k).collect())
            .collect();
        let resets = |v: &crate::Variable, from: SceneId| match &v.life {
            Life::Local(list) => list.contains(&id) && !list.contains(&from),
            _ => false,
        };
        let original = self.scenes[at].clone();
        let enter = original.on_enter.clone();
        // The effects a way in from `from` applies after its own: the scene's `on_enter`
        // effects, but for those on variables the move resets, which must give them
        // their initial value back.
        let enter_from = |from: SceneId| -> Result<Vec<Effect>, SplitError> {
            let mut kept = Vec::new();
            for e in &enter {
                let v = self
                    .variable(e.variable())
                    .ok_or(SplitError::NoVariable(e.variable()))?;
                if resets(v, from) {
                    if after(&enter, v.id, v.values, v.initial) != v.initial {
                        return Err(SplitError::EnterAfterReset {
                            scene: id,
                            from,
                            variable: v.id,
                        });
                    }
                } else {
                    kept.push(*e);
                }
            }
            Ok(kept)
        };
        // The parts of a button of scene `from` that goes to the scene.
        let way_in = |b: &Button, from: SceneId| -> Result<Vec<Part>, SplitError> {
            let mut effects = b.action.effects.clone();
            effects.extend(enter_from(from)?);
            let arrive = |u: u16| {
                if resets(&var, from) {
                    var.initial
                } else {
                    after(&effects, variable, values, u)
                }
            };
            Ok((0..ids.len())
                .map(|k| Part {
                    copy: k,
                    go_to: Some(ids[k]),
                    effects: effects.clone(),
                    before: (0..values).map(|u| copy_of(arrive(u)) == k).collect(),
                })
                .collect())
        };
        let full = Held {
            variable,
            values,
            domain: vec![true; usize::from(values)],
        };
        let parts_of = |b: &Button, parts: Vec<Part>, held: &Held, out: &mut Vec<Button>| {
            let mut first = true;
            for part in parts {
                let when = Tri::all([
                    Tri::of(b.when.as_ref()),
                    values_where(variable, values, |u| part.before[usize::from(u)]),
                ]);
                let when = match held.restrict_tri(when) {
                    Tri::Never => continue,
                    Tri::Always => None,
                    Tri::When(c) => Some(c),
                };
                let part_id = if first {
                    b.id
                } else {
                    let copy = u32::try_from(part.copy).expect("few copies");
                    ButtonId(b.id.0 + COPY_BUTTON_STEP * (copy + 1))
                };
                first = false;
                out.push(Button {
                    id: part_id,
                    rect: b.rect,
                    action: Action {
                        effects: part.effects,
                        go_to: part.go_to,
                        clips: b.action.clips.clone(),
                    },
                    hint: b.hint,
                    when,
                });
            }
        };

        // The ways in from other scenes.
        let mut rebuilt: Vec<(usize, Vec<Button>)> = Vec::new();
        for (i, scene) in self.scenes.iter().enumerate() {
            if scene.id == id || !scene.buttons.iter().any(|b| b.action.go_to == Some(id)) {
                continue;
            }
            let mut list = Vec::new();
            for b in &scene.buttons {
                if b.action.go_to == Some(id) {
                    parts_of(b, way_in(b, scene.id)?, &full, &mut list);
                } else {
                    list.push(b.clone());
                }
            }
            rebuilt.push((i, list));
        }

        // The copies.
        let mut made = Vec::new();
        for (k, &copy_id) in ids.iter().enumerate() {
            let held = Held {
                variable,
                values,
                domain: ranges[k].clone(),
            };
            // The first variant that holds is shown: one that always holds in the copy
            // stands for the scene's own still, and those after it are never shown.
            let mut still = original.still;
            let mut motion = original.motion;
            let mut cue = original.cue;
            let mut sound = original.sound;
            let mut variants = Vec::new();
            for v in &original.variants {
                match held.restrict(&v.when) {
                    Tri::Never => {}
                    Tri::Always => {
                        still = v.still;
                        motion = v.motion;
                        cue = v.cue;
                        sound = v.sound;
                        break;
                    }
                    Tri::When(when) => variants.push(crate::Variant {
                        when,
                        still: v.still,
                        motion: v.motion,
                        cue: v.cue,
                        sound: v.sound,
                    }),
                }
            }
            let mut buttons = Vec::new();
            for b in &original.buttons {
                match b.action.go_to {
                    Some(to) if to == id => {
                        parts_of(b, way_in(b, id)?, &held, &mut buttons);
                    }
                    None => {
                        // The part that stays comes first, so that it keeps the ID.
                        let order = std::iter::once(k).chain((0..ids.len()).filter(|&j| j != k));
                        let parts = order
                            .map(|j| Part {
                                copy: j,
                                go_to: (j != k).then_some(ids[j]),
                                effects: b.action.effects.clone(),
                                before: (0..values)
                                    .map(|u| {
                                        let next = after(&b.action.effects, variable, values, u);
                                        ranges[k][usize::from(u)] && copy_of(next) == j
                                    })
                                    .collect(),
                            })
                            .collect();
                        parts_of(b, parts, &held, &mut buttons);
                    }
                    Some(_) => {
                        let when = match held.restrict_tri(Tri::of(b.when.as_ref())) {
                            Tri::Never => continue,
                            Tri::Always => None,
                            Tri::When(c) => Some(c),
                        };
                        buttons.push(Button { when, ..b.clone() });
                    }
                }
            }
            made.push(Scene {
                id: copy_id,
                still,
                variants,
                on_enter: Vec::new(),
                buttons,
                source_size: original.source_size,
                clips: original.clips.clone(),
                motion,
                cue,
                sound,
            });
        }

        let lists = rebuilt
            .iter()
            .map(|(i, list)| (self.scenes[*i].id, list))
            .chain(made.iter().map(|s| (s.id, &s.buttons)));
        for (scene, list) in lists {
            let mut seen = BTreeSet::new();
            for b in list {
                if !seen.insert(b.id) {
                    return Err(SplitError::ButtonClash {
                        scene,
                        button: b.id,
                    });
                }
            }
        }
        for (i, list) in rebuilt {
            self.scenes[i].buttons = list;
        }
        self.scenes.remove(at);
        self.scenes.extend(made);
        for v in &mut self.variables {
            if let Life::Local(list) = &mut v.life
                && list.contains(&id)
            {
                list.extend(copies.iter().copied());
                list.sort_unstable();
                list.dedup();
            }
        }
        if let Some(checkpoints) = &mut self.checkpoints {
            for region in &mut checkpoints.regions {
                if region.scenes.contains(&id) {
                    region.scenes.extend(copies.iter().copied());
                    region.scenes.sort_unstable();
                    region.scenes.dedup();
                }
            }
        }
        self.sort_by_id();
        Ok(())
    }
}
