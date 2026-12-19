//! Checks that a disc is well formed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use thiserror::Error;

use crate::{
    ButtonId, Checkpoints, Condition, Disc, Effect, Life, MediaKind, Pages, Scene, SceneId,
    Variable, VariableId, bits_for,
};

/// The most states of a scene's variables that [`Disc::validate`] tries when checking
/// that every state shows a button ([`Problem::NoWayOut`]).
pub const MAX_STATES_CHECKED: u64 = 1 << 16;

/// Where in a scene a condition or effect is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// The scene's `on_enter` effects.
    OnEnter(SceneId),
    /// The condition of a scene's variant.
    Variant {
        /// The scene.
        scene: SceneId,
        /// The variant's index in the scene's list, counted from 0.
        index: usize,
    },
    /// The condition that shows a button.
    When {
        /// The scene.
        scene: SceneId,
        /// The button.
        button: ButtonId,
    },
    /// The effects of a button's action.
    Action {
        /// The scene.
        scene: SceneId,
        /// The button.
        button: ButtonId,
    },
    /// One of the checkpoints' restore rules, by its index in the list, counted from 0.
    Restore(usize),
    /// The cue of one of a scene's looks.
    Cue(SceneId),
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Place::OnEnter(scene) => write!(f, "{scene}, on entry"),
            Place::Variant { scene, index } => write!(f, "{scene}, variant {index}"),
            Place::When { scene, button } => write!(f, "{scene}: {button}'s condition"),
            Place::Action { scene, button } => write!(f, "{scene}: {button}'s effects"),
            Place::Restore(index) => write!(f, "checkpoint restore rule {index}"),
            Place::Cue(scene) => write!(f, "{scene}, a look's cue"),
        }
    }
}

/// A list of variables and values, displayed as `variable 1 = 0, variable 4 = 2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values(pub Vec<(VariableId, u16)>);

impl fmt::Display for Values {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, (variable, value)) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{variable} = {value}")?;
        }
        Ok(())
    }
}

/// One way in which a disc is not well formed.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Problem {
    /// The disc has no scenes.
    #[error("the disc has no scenes")]
    NoScenes,

    /// The entry scene does not exist.
    #[error("the entry {0} does not exist")]
    MissingEntry(SceneId),

    /// Two scenes have the same ID.
    #[error("{0} appears more than once")]
    DuplicateScene(SceneId),

    /// A scene comes after one with a higher ID.
    #[error("{0} comes after {1}; scenes must be in ID order")]
    ScenesOutOfOrder(SceneId, SceneId),

    /// A scene has an ID kept for the disc's own screens ([`SceneId::is_screen`]).
    #[error("scene {} has an ID kept for the disc's own screens", .0.0)]
    ScreenId(SceneId),

    /// A scene has no buttons, so play would stop there.
    #[error("{0} has no buttons")]
    EmptyScene(SceneId),

    /// A clip of a scene is not media of the clip kind, or lasts no time.
    #[error("{0} has a clip that is not one, or that lasts no time")]
    BadClip(SceneId),

    /// A sound held under a look of a scene is not media of the sound kind, lasts no
    /// time, or is under a look in motion.
    #[error("{0} has a look whose held sound is not one, lasts no time, or is under motion")]
    BadSound(SceneId),

    /// A clip of the disc's opening is not media of the clip kind, or lasts no time.
    #[error("the opening has a clip that is not one, or that lasts no time")]
    BadOpening,

    /// Two buttons of a scene have the same ID.
    #[error("{scene}: {button} appears more than once")]
    DuplicateButton {
        /// The scene.
        scene: SceneId,
        /// The repeated button ID.
        button: ButtonId,
    },

    /// A button comes after one with a higher ID in the same scene.
    #[error("{scene}: {button} comes after {after}; buttons must be in ID order")]
    ButtonsOutOfOrder {
        /// The scene.
        scene: SceneId,
        /// The button out of place.
        button: ButtonId,
        /// The button before it.
        after: ButtonId,
    },

    /// A button leads to a scene that does not exist.
    #[error("{scene}: {button} leads to {target}, which does not exist")]
    DanglingTarget {
        /// The scene.
        scene: SceneId,
        /// The button.
        button: ButtonId,
        /// The missing scene.
        target: SceneId,
    },

    /// A button's action has no effects, no clips and no target, so it does nothing.
    #[error("{scene}: {button} does nothing")]
    IdleButton {
        /// The scene.
        scene: SceneId,
        /// The button.
        button: ButtonId,
    },

    /// In some state no button of the scene is shown, so play would stop there. Checked
    /// only when every button has a condition and the variables those conditions read
    /// have at most [`MAX_STATES_CHECKED`] combinations of values; every combination
    /// counts, whether or not play can reach it.
    #[error("{scene} shows no button when {state}")]
    NoWayOut {
        /// The scene.
        scene: SceneId,
        /// The first such state, in variable order, with the values counted up from
        /// the last variable.
        state: Values,
    },

    /// Two variables have the same ID.
    #[error("{0} appears more than once")]
    DuplicateVariable(VariableId),

    /// A variable comes after one with a higher ID.
    #[error("{0} comes after {1}; variables must be in ID order")]
    VariablesOutOfOrder(VariableId, VariableId),

    /// A variable can hold no value.
    #[error("{0} has no values")]
    NoValues(VariableId),

    /// A variable's initial value is outside its range.
    #[error("{variable} starts at {initial}, but has only {values} values")]
    InitialOutOfRange {
        /// The variable.
        variable: VariableId,
        /// Its initial value.
        initial: u16,
        /// Its number of values.
        values: u16,
    },

    /// A variable's [`Life::Local`] lists no scene.
    #[error("{0} is local to no scene")]
    NoLocalScenes(VariableId),

    /// A variable's [`Life::Local`] lists a scene that does not exist.
    #[error("{variable} is local to {scene}, which does not exist")]
    UnknownLocalScene {
        /// The variable.
        variable: VariableId,
        /// The missing scene.
        scene: SceneId,
    },

    /// A condition or effect names a variable that does not exist.
    #[error("{place} names {variable}, which does not exist")]
    UnknownVariable {
        /// Where.
        place: Place,
        /// The missing variable.
        variable: VariableId,
    },

    /// A condition or effect uses a constant outside its variable's range.
    #[error("{place} uses {value} for {variable}, which has only {values} values")]
    ValueOutOfRange {
        /// Where.
        place: Place,
        /// The variable.
        variable: VariableId,
        /// The constant.
        value: u16,
        /// The variable's number of values.
        values: u16,
    },

    /// A bit test's mask is zero or has bits the variable's range never sets.
    #[error("{place} tests bits {mask:#x} of {variable}, which has {values} values")]
    BadMask {
        /// Where.
        place: Place,
        /// The variable.
        variable: VariableId,
        /// The mask.
        mask: u16,
        /// The variable's number of values.
        values: u16,
    },

    /// A flip of bits names a variable whose number of values is not a power of two,
    /// or its mask is zero or has bits at or above the number of values.
    #[error("{place} flips bits {mask:#x} of {variable}, which has {values} values")]
    BadFlip {
        /// Where.
        place: Place,
        /// The variable.
        variable: VariableId,
        /// The mask.
        mask: u16,
        /// The variable's number of values.
        values: u16,
    },

    /// A toggle names a variable that does not have exactly two values.
    #[error("{place} toggles {variable}, which has {values} values, not 2")]
    NotBinary {
        /// Where.
        place: Place,
        /// The variable.
        variable: VariableId,
        /// The variable's number of values.
        values: u16,
    },

    /// A step is zero, or not less than its variable's number of values.
    #[error("{place} steps {variable} by {amount}, but it has {values} values")]
    BadAmount {
        /// Where.
        place: Place,
        /// The variable.
        variable: VariableId,
        /// The amount.
        amount: u16,
        /// The variable's number of values.
        values: u16,
    },

    /// An `and` or `or` has nothing to combine.
    #[error("{0} has an empty `and` or `or`")]
    EmptyCondition(Place),

    /// The checkpoints list no scene.
    #[error("the checkpoints list no scene")]
    NoCheckpointScenes,

    /// A checkpoint scene does not exist.
    #[error("checkpoint {0} does not exist")]
    UnknownCheckpointScene(SceneId),

    /// A checkpoint scene is listed more than once.
    #[error("checkpoint {0} appears more than once")]
    DuplicateCheckpointScene(SceneId),

    /// A region's checkpoint is not one of the checkpoints.
    #[error("a region names {0}, which is not a checkpoint")]
    RegionNotCheckpoint(SceneId),

    /// A region lists a scene that does not exist.
    #[error("a region lists {0}, which does not exist")]
    UnknownRegionScene(SceneId),

    /// A scene is listed by more than one region, or twice by one.
    #[error("{0} is listed by more than one region")]
    DuplicateRegionScene(SceneId),

    /// The checkpoints keep bits of a variable that does not exist or is not progress.
    #[error("the checkpoints keep bits of {0}, which is not a progress variable")]
    KeptNotProgress(VariableId),

    /// The checkpoints list a variable's kept bits more than once.
    #[error("the checkpoints keep bits of {0} more than once")]
    DuplicateKept(VariableId),

    /// The checkpoints keep no bits of a variable, or bits its range never sets.
    #[error(
        "the checkpoints keep {width} bits from bit {low} of {variable}, which has {values} values"
    )]
    KeptOutOfRange {
        /// The variable.
        variable: VariableId,
        /// The lowest bit kept.
        low: u8,
        /// The number of bits kept.
        width: u8,
        /// The variable's number of values.
        values: u16,
    },

    /// A checkpoint restore rule changes a variable local to some scenes, which entering
    /// the checkpoint may reset.
    #[error("{place} changes {variable}, which is local to some scenes")]
    RestoreLocal {
        /// The rule.
        place: Place,
        /// The variable.
        variable: VariableId,
    },

    /// The pages screens read a variable that does not exist.
    #[error("the pages screens read {0}, which does not exist")]
    UnknownPagesVariable(VariableId),

    /// A page that can be carried is named by 0, by a value outside the range of the
    /// variable of the page carried, or by a value another page has.
    #[error(
        "a page carried is named by value {value} of {variable}, which is 0, out of range or named twice"
    )]
    BadPageValue {
        /// The variable of the page carried.
        variable: VariableId,
        /// The value.
        value: u16,
    },

    /// A book's page is not one bit within those its variable's range needs, or the
    /// bit of another of the book's pages.
    #[error(
        "a page of a book is bit mask {mask} of {variable}, which is not one bit of its own within range"
    )]
    BadPageMask {
        /// The book's variable.
        variable: VariableId,
        /// The mask.
        mask: u16,
    },

    /// A book lists no pages.
    #[error("the book {0:?} lists no pages")]
    EmptyBook(String),

    /// More books than the pages screens' IDs leave room for.
    #[error("{0} books; the pages screens leave room for {max}", max = SceneId::PAGE_SCREENS - 1)]
    TooManyBooks(usize),
}

/// Every problem found in a disc, in a fixed order: disc-wide problems first, then each
/// scene's in the order the scenes are listed.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub struct Invalid(pub Vec<Problem>);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid disc: ")?;
        for (i, problem) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{problem}")?;
        }
        Ok(())
    }
}

impl Disc {
    /// Sorts the scenes, the buttons of each scene, and the variables by ID. The sort is
    /// stable, so repeated IDs keep their order and are still reported by
    /// [`Disc::validate`].
    pub fn sort_by_id(&mut self) {
        self.scenes.sort_by_key(|s| s.id);
        self.variables.sort_by_key(|v| v.id);
        for scene in &mut self.scenes {
            scene.buttons.sort_by_key(|b| b.id);
        }
    }

    /// Checks that the disc is well formed: it has scenes, the entry exists, scene IDs
    /// are unique and in order, every scene has buttons, button IDs are unique and in
    /// order within their scene, every button does something and leads only to scenes
    /// that exist, variables are unique, in order and start within their ranges, every
    /// condition and effect names a variable that exists and stays within its range,
    /// no scene is left without a button in a state that can be checked
    /// ([`Problem::NoWayOut`]), the checkpoints, if any, name scenes that exist, keep
    /// only bits of progress variables and restore no variable local to scenes, and the
    /// pages screens, if any, read variables that exist, within their ranges.
    pub fn validate(&self) -> Result<(), Invalid> {
        let mut problems = Vec::new();
        if self
            .opening
            .iter()
            .any(|c| c.media.kind != MediaKind::Clip || c.millis == 0)
        {
            problems.push(Problem::BadOpening);
        }
        if self.scenes.is_empty() {
            problems.push(Problem::NoScenes);
        }
        let ids: BTreeSet<SceneId> = self.scenes.iter().map(|s| s.id).collect();
        if !ids.contains(&self.entry) {
            problems.push(Problem::MissingEntry(self.entry));
        }
        let variables = check_variables(&self.variables, &ids, &mut problems);
        let mut seen = BTreeSet::new();
        for (i, scene) in self.scenes.iter().enumerate() {
            if scene.id.is_screen() {
                problems.push(Problem::ScreenId(scene.id));
            }
            if !seen.insert(scene.id) {
                problems.push(Problem::DuplicateScene(scene.id));
            } else if let Some(prev) = i.checked_sub(1).map(|j| self.scenes[j].id)
                && prev > scene.id
            {
                problems.push(Problem::ScenesOutOfOrder(scene.id, prev));
            }
            let mut check = Checker {
                variables: &variables,
                problems: &mut problems,
            };
            for (index, variant) in scene.variants.iter().enumerate() {
                let place = Place::Variant {
                    scene: scene.id,
                    index,
                };
                check.condition(place, &variant.when);
            }
            check.effects(Place::OnEnter(scene.id), &scene.on_enter);
            for cue in scene.cues() {
                check.in_range(Place::Cue(scene.id), cue.variable, cue.music);
            }
            if scene.buttons.is_empty() {
                problems.push(Problem::EmptyScene(scene.id));
            }
            if scene
                .every_clip()
                .any(|c| c.media.kind != MediaKind::Clip || c.millis == 0)
            {
                problems.push(Problem::BadClip(scene.id));
            }
            let bad_sound = |sound: &Option<crate::HeldSound>, motion: &Option<crate::Clip>| {
                sound.is_some_and(|s| {
                    s.media.kind != MediaKind::Sound || s.millis == 0 || motion.is_some()
                })
            };
            if bad_sound(&scene.sound, &scene.motion)
                || scene
                    .variants
                    .iter()
                    .any(|v| bad_sound(&v.sound, &v.motion))
            {
                problems.push(Problem::BadSound(scene.id));
            }
            let mut seen_buttons = BTreeSet::new();
            for (j, button) in scene.buttons.iter().enumerate() {
                if !seen_buttons.insert(button.id) {
                    problems.push(Problem::DuplicateButton {
                        scene: scene.id,
                        button: button.id,
                    });
                } else if let Some(prev) = j.checked_sub(1).map(|k| scene.buttons[k].id)
                    && prev > button.id
                {
                    problems.push(Problem::ButtonsOutOfOrder {
                        scene: scene.id,
                        button: button.id,
                        after: prev,
                    });
                }
                let mut check = Checker {
                    variables: &variables,
                    problems: &mut problems,
                };
                if let Some(when) = &button.when {
                    let place = Place::When {
                        scene: scene.id,
                        button: button.id,
                    };
                    check.condition(place, when);
                }
                let place = Place::Action {
                    scene: scene.id,
                    button: button.id,
                };
                check.effects(place, &button.action.effects);
                if let Some(target) = button.action.target()
                    && !ids.contains(&target)
                {
                    problems.push(Problem::DanglingTarget {
                        scene: scene.id,
                        button: button.id,
                        target,
                    });
                }
                if button.action.effects.is_empty()
                    && button.action.go_to.is_none()
                    && button.action.clips.is_empty()
                {
                    problems.push(Problem::IdleButton {
                        scene: scene.id,
                        button: button.id,
                    });
                }
            }
            if let Some(state) = state_without_buttons(scene, &variables) {
                problems.push(Problem::NoWayOut {
                    scene: scene.id,
                    state,
                });
            }
        }
        if let Some(checkpoints) = &self.checkpoints {
            self.check_checkpoints(checkpoints, &ids, &variables, &mut problems);
        }
        if let Some(pages) = &self.pages {
            check_pages(pages, &variables, &mut problems);
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Invalid(problems))
        }
    }

    fn check_checkpoints(
        &self,
        checkpoints: &Checkpoints,
        ids: &BTreeSet<SceneId>,
        variables: &BTreeMap<VariableId, u16>,
        problems: &mut Vec<Problem>,
    ) {
        if checkpoints.scenes.is_empty() {
            problems.push(Problem::NoCheckpointScenes);
        }
        let mut seen = BTreeSet::new();
        for &scene in &checkpoints.scenes {
            if !ids.contains(&scene) {
                problems.push(Problem::UnknownCheckpointScene(scene));
            } else if !seen.insert(scene) {
                problems.push(Problem::DuplicateCheckpointScene(scene));
            }
        }
        let mut listed = BTreeSet::new();
        for region in &checkpoints.regions {
            if !checkpoints.scenes.contains(&region.checkpoint) {
                problems.push(Problem::RegionNotCheckpoint(region.checkpoint));
            }
            for &scene in &region.scenes {
                if !ids.contains(&scene) {
                    problems.push(Problem::UnknownRegionScene(scene));
                } else if !listed.insert(scene) {
                    problems.push(Problem::DuplicateRegionScene(scene));
                }
            }
        }
        let progress = |id: VariableId| self.variable(id).is_some_and(|v| v.life == Life::Progress);
        let mut kept = BTreeSet::new();
        for k in &checkpoints.kept {
            if !progress(k.variable) {
                problems.push(Problem::KeptNotProgress(k.variable));
                continue;
            }
            if !kept.insert(k.variable) {
                problems.push(Problem::DuplicateKept(k.variable));
            }
            let values = variables[&k.variable];
            if k.width == 0 || u32::from(k.low) + u32::from(k.width) > u32::from(bits_for(values)) {
                problems.push(Problem::KeptOutOfRange {
                    variable: k.variable,
                    low: k.low,
                    width: k.width,
                    values,
                });
            }
        }
        for (index, rule) in checkpoints.restore.iter().enumerate() {
            let place = Place::Restore(index);
            let mut check = Checker {
                variables,
                problems,
            };
            check.condition(place, &rule.when);
            check.effects(place, std::slice::from_ref(&rule.effect));
            let variable = rule.effect.variable();
            let local = self
                .variable(variable)
                .is_some_and(|v| matches!(v.life, Life::Local(_)));
            if local {
                problems.push(Problem::RestoreLocal { place, variable });
            }
        }
    }
}

/// Checks what the pages screens read against the variables' ranges, `variables`.
fn check_pages(pages: &Pages, variables: &BTreeMap<VariableId, u16>, problems: &mut Vec<Problem>) {
    if let Some(&values) = variables.get(&pages.carried) {
        let mut seen = BTreeSet::new();
        for page in &pages.pages {
            if page.value == 0 || page.value >= values || !seen.insert(page.value) {
                problems.push(Problem::BadPageValue {
                    variable: pages.carried,
                    value: page.value,
                });
            }
        }
    } else {
        problems.push(Problem::UnknownPagesVariable(pages.carried));
    }
    if pages.books.len() >= SceneId::PAGE_SCREENS {
        problems.push(Problem::TooManyBooks(pages.books.len()));
    }
    for book in &pages.books {
        if book.pages.is_empty() {
            problems.push(Problem::EmptyBook(book.name.clone()));
        }
        let Some(&values) = variables.get(&book.variable) else {
            problems.push(Problem::UnknownPagesVariable(book.variable));
            continue;
        };
        let bits = bits_for(values);
        let mut seen = 0u16;
        for page in &book.pages {
            let mask = page.mask;
            if !mask.is_power_of_two()
                || mask.trailing_zeros() >= u32::from(bits)
                || seen & mask != 0
            {
                problems.push(Problem::BadPageMask {
                    variable: book.variable,
                    mask,
                });
            } else {
                seen |= mask;
            }
        }
    }
}

/// Checks the variables, and returns each ID's number of values (the first, where an ID
/// repeats).
fn check_variables(
    variables: &[Variable],
    scenes: &BTreeSet<SceneId>,
    problems: &mut Vec<Problem>,
) -> BTreeMap<VariableId, u16> {
    let mut ranges = BTreeMap::new();
    for (i, variable) in variables.iter().enumerate() {
        let id = variable.id;
        if ranges.contains_key(&id) {
            problems.push(Problem::DuplicateVariable(id));
            continue;
        }
        ranges.insert(id, variable.values);
        if let Some(prev) = i.checked_sub(1).map(|j| variables[j].id)
            && prev > id
        {
            problems.push(Problem::VariablesOutOfOrder(id, prev));
        }
        if variable.values == 0 {
            problems.push(Problem::NoValues(id));
        } else if variable.initial >= variable.values {
            problems.push(Problem::InitialOutOfRange {
                variable: id,
                initial: variable.initial,
                values: variable.values,
            });
        }
        if let Life::Local(local) = &variable.life {
            if local.is_empty() {
                problems.push(Problem::NoLocalScenes(id));
            }
            for &scene in local {
                if !scenes.contains(&scene) {
                    problems.push(Problem::UnknownLocalScene {
                        variable: id,
                        scene,
                    });
                }
            }
        }
    }
    ranges
}

/// Checks conditions and effects against the variables' ranges.
struct Checker<'a> {
    variables: &'a BTreeMap<VariableId, u16>,
    problems: &'a mut Vec<Problem>,
}

impl Checker<'_> {
    /// The number of values of `variable`, or `None` (with a problem) if it does not
    /// exist.
    fn values(&mut self, place: Place, variable: VariableId) -> Option<u16> {
        let values = self.variables.get(&variable).copied();
        if values.is_none() {
            self.problems
                .push(Problem::UnknownVariable { place, variable });
        }
        values
    }

    fn in_range(&mut self, place: Place, variable: VariableId, value: u16) {
        if let Some(values) = self.values(place, variable)
            && value >= values
        {
            self.problems.push(Problem::ValueOutOfRange {
                place,
                variable,
                value,
                values,
            });
        }
    }

    fn condition(&mut self, place: Place, condition: &Condition) {
        match condition {
            Condition::Compare {
                variable, value, ..
            } => self.in_range(place, *variable, *value),
            &Condition::AnyBits { variable, mask } => {
                if let Some(values) = self.values(place, variable) {
                    let top = values.saturating_sub(1);
                    let settable = u16::MAX.checked_shr(top.leading_zeros()).unwrap_or(0);
                    if mask == 0 || mask & !settable != 0 {
                        self.problems.push(Problem::BadMask {
                            place,
                            variable,
                            mask,
                            values,
                        });
                    }
                }
            }
            Condition::And(list) | Condition::Or(list) => {
                if list.is_empty() {
                    self.problems.push(Problem::EmptyCondition(place));
                }
                for c in list {
                    self.condition(place, c);
                }
            }
            Condition::Not(c) => self.condition(place, c),
        }
    }

    fn effects(&mut self, place: Place, effects: &[Effect]) {
        for effect in effects {
            match *effect {
                Effect::Set { variable, value } => self.in_range(place, variable, value),
                Effect::Toggle { variable } => {
                    if let Some(values) = self.values(place, variable)
                        && values != 2
                    {
                        self.problems.push(Problem::NotBinary {
                            place,
                            variable,
                            values,
                        });
                    }
                }
                Effect::FlipBits { variable, mask } => {
                    if let Some(values) = self.values(place, variable)
                        && (!values.is_power_of_two() || mask == 0 || mask >= values)
                    {
                        self.problems.push(Problem::BadFlip {
                            place,
                            variable,
                            mask,
                            values,
                        });
                    }
                }
                Effect::Add {
                    variable, amount, ..
                }
                | Effect::Subtract {
                    variable, amount, ..
                } => {
                    if let Some(values) = self.values(place, variable)
                        && (amount == 0 || amount >= values)
                    {
                        self.problems.push(Problem::BadAmount {
                            place,
                            variable,
                            amount,
                            values,
                        });
                    }
                }
            }
        }
    }
}

/// The first state in which `scene` shows no button, if every button has a condition
/// and the states are few enough to try them all.
fn state_without_buttons(scene: &Scene, ranges: &BTreeMap<VariableId, u16>) -> Option<Values> {
    if scene.buttons.is_empty() {
        return None;
    }
    let mut read = BTreeSet::new();
    for button in &scene.buttons {
        button.when.as_ref()?.variables(&mut read);
    }
    let mut vars = Vec::new();
    let mut states: u64 = 1;
    for variable in read {
        let values = *ranges.get(&variable)?;
        states = states.saturating_mul(u64::from(values));
        vars.push((variable, values));
    }
    if states == 0 || states > MAX_STATES_CHECKED {
        return None;
    }
    let mut state = vec![0u16; vars.len()];
    loop {
        let value = |v: VariableId| {
            vars.iter()
                .position(|&(id, _)| id == v)
                .map_or(0, |i| state[i])
        };
        if !scene.buttons.iter().any(|b| b.shown_in(&value)) {
            let pairs = vars.iter().map(|&(id, _)| id).zip(state.iter().copied());
            return Some(Values(pairs.collect()));
        }
        // Count up, the last variable fastest.
        let mut i = vars.len();
        loop {
            if i == 0 {
                return None;
            }
            i -= 1;
            state[i] += 1;
            if state[i] < vars[i].1 {
                break;
            }
            state[i] = 0;
        }
    }
}
