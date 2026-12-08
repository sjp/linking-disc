//! Checks that a disc is well formed.

use std::collections::BTreeSet;
use std::fmt;

use thiserror::Error;

use crate::{ButtonId, Disc, SceneId};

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

    /// A scene has no buttons, so play would stop there.
    #[error("{0} has no buttons")]
    EmptyScene(SceneId),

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
    /// Sorts the scenes, and the buttons of each scene, by ID. The sort is stable, so
    /// repeated IDs keep their order and are still reported by [`Disc::validate`].
    pub fn sort_by_id(&mut self) {
        self.scenes.sort_by_key(|s| s.id);
        for scene in &mut self.scenes {
            scene.buttons.sort_by_key(|b| b.id);
        }
    }

    /// Checks that the disc is well formed: it has scenes, the entry exists, scene IDs
    /// are unique and in order, every scene has buttons, button IDs are unique and in
    /// order within their scene, and every button leads to a scene that exists.
    pub fn validate(&self) -> Result<(), Invalid> {
        let mut problems = Vec::new();
        if self.scenes.is_empty() {
            problems.push(Problem::NoScenes);
        }
        let ids: BTreeSet<SceneId> = self.scenes.iter().map(|s| s.id).collect();
        if !ids.contains(&self.entry) {
            problems.push(Problem::MissingEntry(self.entry));
        }
        let mut seen = BTreeSet::new();
        for (i, scene) in self.scenes.iter().enumerate() {
            if !seen.insert(scene.id) {
                problems.push(Problem::DuplicateScene(scene.id));
            } else if let Some(prev) = i.checked_sub(1).map(|j| self.scenes[j].id)
                && prev > scene.id
            {
                problems.push(Problem::ScenesOutOfOrder(scene.id, prev));
            }
            if scene.buttons.is_empty() {
                problems.push(Problem::EmptyScene(scene.id));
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
                if let Some(target) = button.action.target()
                    && !ids.contains(&target)
                {
                    problems.push(Problem::DanglingTarget {
                        scene: scene.id,
                        button: button.id,
                        target,
                    });
                }
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Invalid(problems))
        }
    }
}
