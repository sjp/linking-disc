//! The state machine: which menu is shown, which button is selected, and what each key
//! of the remote does.

use std::collections::BTreeSet;
use std::fmt;

use ld_compile::{Command, CompiledDisc, MenuRef};
use serde::Serialize;
use thiserror::Error;

/// A key of the remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// Select the button above.
    Up,
    /// Select the button below.
    Down,
    /// Select the button to the left.
    Left,
    /// Select the button to the right.
    Right,
    /// Activate the selected button.
    Enter,
    /// The Title key.
    Title,
    /// The Menu key.
    Menu,
    /// The Return key.
    Return,
}

impl Key {
    /// Every key, in the order the exploration tries them.
    pub const ALL: [Key; 8] = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Enter,
        Key::Title,
        Key::Menu,
        Key::Return,
    ];

    /// The four arrow keys.
    pub const ARROWS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];

    /// The key's name as printed on a remote.
    pub fn name(self) -> &'static str {
        match self {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::Left => "Left",
            Key::Right => "Right",
            Key::Enter => "Enter",
            Key::Title => "Title",
            Key::Menu => "Menu",
            Key::Return => "Return",
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Where the player is: the menu shown and the button selected on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct State {
    /// The menu shown.
    pub menu: MenuRef,
    /// The number of the selected button, or 0 on a menu without buttons.
    pub button: u32,
}

/// Why the machine cannot go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Fault {
    /// The first-play commands show no menu.
    #[error("the first-play commands show no menu")]
    NoStart,
    /// A command jumps to a menu the disc does not have.
    #[error("{0} does not exist")]
    NoSuchMenu(MenuRef),
    /// A menu has no button with the number the machine was to select.
    #[error("{menu} has no button {number}")]
    NoSuchButton {
        /// The menu.
        menu: MenuRef,
        /// The missing button's number.
        number: u32,
    },
    /// A chain of commands only ends without a jump, so there is nothing to show.
    #[error("{0} has no still, and its commands jump nowhere")]
    NoStill(MenuRef),
    /// The commands run on entering menus jump round in a circle, so none is ever shown.
    #[error("the commands run on entering {0} jump round in a circle")]
    JumpLoop(MenuRef),
}

/// Runs the menu program of a compiled disc, one key press at a time.
///
/// Entering a menu runs its pre commands; if one jumps, the jump is taken at once and
/// the menu is never shown. Otherwise the menu's still is shown with its default
/// button selected; a menu without buttons is shown with none selected, and only the
/// Title, Menu and Return keys do anything there. Stills never end, so post commands never run. Of a command list,
/// only the first jump matters: it leaves the program chain.
#[derive(Clone, Copy, Debug)]
pub struct Vm<'a> {
    disc: &'a CompiledDisc,
}

impl<'a> Vm<'a> {
    /// A machine for `disc`.
    pub fn new(disc: &'a CompiledDisc) -> Self {
        Vm { disc }
    }

    /// The disc the machine runs.
    pub fn disc(&self) -> &'a CompiledDisc {
        self.disc
    }

    /// The state after the disc is inserted: the first-play commands have run.
    pub fn start(&self) -> Result<State, Fault> {
        self.run(&self.disc.first_play)
            .unwrap_or(Err(Fault::NoStart))
    }

    /// The state after `key` is pressed in `state`. A key that does nothing leaves the
    /// state as it is.
    pub fn press(&self, state: State, key: Key) -> Result<State, Fault> {
        let menu = self
            .disc
            .menu(state.menu)
            .ok_or(Fault::NoSuchMenu(state.menu))?;
        let remote = |command: Option<Command>| {
            command.map_or(Ok(state), |c| self.run(&[c]).unwrap_or(Ok(state)))
        };
        match key {
            Key::Title => return remote(self.disc.remote.title),
            Key::Menu => return remote(self.disc.remote.menu),
            Key::Return => return remote(self.disc.remote.r#return),
            _ if menu.buttons.is_empty() => return Ok(state),
            _ => {}
        }
        let button = menu.button(state.button).ok_or(Fault::NoSuchButton {
            menu: state.menu,
            number: state.button,
        })?;
        let select = |number: u32| {
            menu.button(number)
                .map(|_| State {
                    menu: state.menu,
                    button: number,
                })
                .ok_or(Fault::NoSuchButton {
                    menu: state.menu,
                    number,
                })
        };
        match key {
            Key::Up => select(button.up),
            Key::Down => select(button.down),
            Key::Left => select(button.left),
            Key::Right => select(button.right),
            Key::Enter => self.run(&button.commands()).unwrap_or(Ok(state)),
            Key::Title | Key::Menu | Key::Return => unreachable!("remote keys are handled above"),
        }
    }

    /// The state after `commands` run, or `None` if they jump nowhere.
    pub fn execute(&self, commands: &[Command]) -> Option<Result<State, Fault>> {
        self.run(commands)
    }

    /// The state after jumping to the menu `at`: the menu its pre commands lead to,
    /// with that menu's default button selected.
    pub fn enter(&self, at: MenuRef) -> Result<State, Fault> {
        let mut seen = BTreeSet::from([at]);
        let mut current = at;
        loop {
            let menu = self.disc.menu(current).ok_or(Fault::NoSuchMenu(current))?;
            match first_jump(&menu.pre) {
                Some(next) => {
                    if !seen.insert(next) {
                        return Err(Fault::JumpLoop(at));
                    }
                    current = next;
                }
                None if menu.still.is_none() => return Err(Fault::NoStill(current)),
                None if menu.buttons.is_empty() => {
                    return Ok(State {
                        menu: current,
                        button: 0,
                    });
                }
                None => {
                    return menu
                        .button(menu.default_button)
                        .map(|_| State {
                            menu: current,
                            button: menu.default_button,
                        })
                        .ok_or(Fault::NoSuchButton {
                            menu: current,
                            number: menu.default_button,
                        });
                }
            }
        }
    }

    /// Runs `commands` in order: `None` if none of them jumps.
    fn run(&self, commands: &[Command]) -> Option<Result<State, Fault>> {
        first_jump(commands).map(|at| self.enter(at))
    }
}

/// The menu the first jump of `commands` leads to, if they have one. Registers are not
/// modelled: register arithmetic changes nothing, and the commands under a test are
/// never run.
fn first_jump(commands: &[Command]) -> Option<MenuRef> {
    let mut i = 0;
    while i < commands.len() {
        match commands[i] {
            Command::JumpMenu(at) => return Some(at),
            Command::Set(_) => {}
            Command::If { then, .. } => i += usize::from(then),
        }
        i += 1;
    }
    None
}
