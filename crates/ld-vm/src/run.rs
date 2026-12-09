//! Scripted play: a sequence of key presses replayed from first play, with the state
//! after each.

use std::fs;
use std::io;
use std::path::Path;

use ld_ir::SceneId;
use serde::Serialize;
use thiserror::Error;

use crate::machine::{Fault, Key, State, Vm};

/// Why a script could not be played.
#[derive(Debug, Error)]
pub enum RunError {
    /// The script could not be read.
    #[error("cannot read the script: {0}")]
    Io(#[from] io::Error),
    /// A word of the script is not the name of a key.
    #[error("line {line}: unknown key `{word}`")]
    UnknownKey {
        /// The line, counted from 1.
        line: usize,
        /// The word.
        word: String,
    },
    /// The machine could not start.
    #[error("first play: {0}")]
    Start(Fault),
    /// A key press could not be played.
    #[error("press {press} ({key}): {fault}")]
    Press {
        /// The press, counted from 1.
        press: usize,
        /// The key.
        key: Key,
        /// What went wrong.
        fault: Fault,
    },
}

/// The keys of a script: key names as [`Key::name`] gives them, separated by white
/// space, with `#` starting a comment that runs to the end of the line.
pub fn parse_keys(script: &str) -> Result<Vec<Key>, RunError> {
    let mut keys = Vec::new();
    for (line, text) in (1..).zip(script.lines()) {
        let text = text.split('#').next().unwrap_or_default();
        for word in text.split_whitespace() {
            keys.push(word.parse().map_err(|_| RunError::UnknownKey {
                line,
                word: word.to_owned(),
            })?);
        }
    }
    Ok(keys)
}

/// One step of scripted play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    /// The key pressed, or none for first play.
    pub key: Option<Key>,
    /// The state after it.
    pub state: State,
    /// The scene of the menu shown.
    pub scene: SceneId,
}

/// The states scripted play goes through: first play, then one step per key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Trace {
    /// The steps, first play first.
    pub steps: Vec<Step>,
}

impl Trace {
    /// The last step: where play ends.
    pub fn last(&self) -> &Step {
        self.steps.last().expect("a trace has first play at least")
    }

    /// The trace as text, one step per line:
    /// `Enter: titleset 1 menu 2 (scene 20) button 1`.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for step in &self.steps {
            let key = step.key.map_or("(first play)", Key::name);
            text.push_str(&format!(
                "{key}: titleset {} menu {} ({}) button {}\n",
                step.state.menu.titleset, step.state.menu.menu, step.scene, step.state.button
            ));
        }
        text
    }
}

impl Vm<'_> {
    /// Plays `keys` from first play.
    pub fn replay(&self, keys: &[Key]) -> Result<Trace, RunError> {
        let step = |key, state: State| Step {
            key,
            state,
            scene: self
                .disc()
                .menu(state.menu)
                .expect("the machine only shows menus that exist")
                .scene,
        };
        let mut state = self.start().map_err(RunError::Start)?;
        let mut steps = vec![step(None, state)];
        for (press, &key) in (1..).zip(keys) {
            state =
                self.press(state, key)
                    .map_err(|fault| RunError::Press { press, key, fault })?;
            steps.push(step(Some(key), state));
        }
        Ok(Trace { steps })
    }

    /// Plays the script `script` (see [`parse_keys`]) from first play.
    pub fn run(&self, script: &str) -> Result<Trace, RunError> {
        self.replay(&parse_keys(script)?)
    }

    /// Plays the script in the file at `path` from first play.
    pub fn run_file(&self, path: &Path) -> Result<Trace, RunError> {
        self.run(&fs::read_to_string(path)?)
    }
}
