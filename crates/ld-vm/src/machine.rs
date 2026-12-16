//! The state machine: which menu is shown, which button is selected, what the general
//! parameter registers hold, and what each key of the remote does.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use ld_compile::{
    Command, CompiledDisc, GPRMS, MenuRef, Operand, ProgramRegister, Set, SetOp, Test,
};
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
    /// No key: the clips of the menu shown play to their end, and its post commands
    /// run. On a menu without clips it does nothing.
    Wait,
}

impl Key {
    /// Every key, and waiting for the clips to end, in the order the exploration tries
    /// them.
    pub const ALL: [Key; 9] = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Enter,
        Key::Title,
        Key::Menu,
        Key::Return,
        Key::Wait,
    ];

    /// The keys of the remote: every key but [`Key::Wait`].
    pub const REMOTE: [Key; 8] = [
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
            Key::Wait => "Wait",
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A word that is not the name of a [`Key`].
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("unknown key `{0}`")]
pub struct ParseKeyError(pub String);

impl FromStr for Key {
    type Err = ParseKeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Key::ALL
            .into_iter()
            .find(|k| k.name() == s)
            .ok_or_else(|| ParseKeyError(s.to_owned()))
    }
}

/// The general parameter registers (GPRMs) of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Registers {
    /// The value of each register, `g0` first.
    pub gprms: [u16; GPRMS as usize],
    /// The registers that hold a value the program gave them, as bits (bit `n` for
    /// `gn`): those written since play started, and those it keeps game state in,
    /// which start at 0 by design.
    pub written: u16,
}

impl Registers {
    /// The value of register `gprm`.
    pub fn get(&self, gprm: u8) -> u16 {
        self.gprms[usize::from(gprm)]
    }

    fn is_written(&self, gprm: u8) -> bool {
        self.written & (1 << gprm) != 0
    }
}

/// Where the player is: the menu shown, the button selected on it, and the registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct State {
    /// The menu shown.
    pub menu: MenuRef,
    /// The number of the selected button, or 0 on a menu without buttons.
    pub button: u32,
    /// The registers.
    pub registers: Registers,
}

/// Where a command is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Origin {
    /// The first-play commands.
    FirstPlay,
    /// A key of the remote that works everywhere.
    Remote {
        /// The key.
        key: Key,
    },
    /// The commands run on entering a menu.
    Pre {
        /// The menu.
        menu: MenuRef,
    },
    /// The commands run after a menu's still ends.
    Post {
        /// The menu.
        menu: MenuRef,
    },
    /// A button's commands.
    Button {
        /// The menu.
        menu: MenuRef,
        /// The button's number.
        button: u32,
    },
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Origin::FirstPlay => f.write_str("first play"),
            Origin::Remote { key } => write!(f, "the {key} key"),
            Origin::Pre { menu } => write!(f, "the pre commands of {menu}"),
            Origin::Post { menu } => write!(f, "the post commands of {menu}"),
            Origin::Button { menu, button } => write!(f, "button {button} of {menu}"),
        }
    }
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
    /// The pre commands of a chain of commands only run past its end without a jump,
    /// so there is nothing to show.
    #[error("{0} has no still, and its commands run past its end without a jump")]
    NoStill(MenuRef),
    /// The commands run on entering menus jump round in a circle, registers and all,
    /// so none is ever shown.
    #[error("the commands run on entering {0} jump round in a circle")]
    JumpLoop(MenuRef),
}

/// Something the machine saw while running commands that does not stop it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Note {
    /// A command read a register the program never gave a value.
    UnwrittenRead {
        from: Origin,
        command: usize,
        gprm: u8,
    },
    /// Register arithmetic left the range 0 to `0xffff`, or divided by 0.
    Overflow {
        from: Origin,
        command: usize,
        gprm: u8,
    },
    /// The machine entered a menu, shown or not.
    Entered(MenuRef),
}

/// The most menus entered one after another by pre commands before the machine gives
/// up on them as a loop.
const MAX_CHAIN: usize = 1 << 16;

/// Runs the menu program of a compiled disc, one key press at a time.
///
/// The player starts with every register at 0 (the DVD-Video specification gives
/// general parameters the value 0 when play starts). Entering a menu runs its pre
/// commands; if one jumps, the jump is taken at once and the menu is never shown.
/// Otherwise the menu's still is shown with its default button selected; a menu
/// without buttons is shown with none selected, and only the Title, Menu and Return
/// keys do anything there. Stills never end; a menu's clips end when the machine is
/// told to wait for them ([`Key::Wait`]), and then its post commands run: a chain of
/// clips goes on, and a look's motion starts again. A list of
/// commands runs in order until a jump leaves the program chain; one that ends without
/// a jump leaves the menu shown, with whatever its register commands changed.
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

    /// The registers when the disc is inserted: every one 0, and those the program
    /// keeps game state in counted as written, as the program relies on them starting
    /// at 0.
    pub fn power_on(&self) -> Registers {
        let program = ProgramRegister::all();
        let written = self
            .disc
            .gprms_used
            .iter()
            .filter(|&&g| !program.contains(g))
            .fold(0, |bits, &g| bits | 1 << g);
        Registers {
            gprms: [0; GPRMS as usize],
            written,
        }
    }

    /// The state after the disc is inserted: the first-play commands have run.
    pub fn start(&self) -> Result<State, Fault> {
        self.start_noting(&mut |_| {})
    }

    pub(crate) fn start_noting(&self, note: &mut dyn FnMut(Note)) -> Result<State, Fault> {
        let mut registers = self.power_on();
        match self.execute(
            Origin::FirstPlay,
            &self.disc.first_play,
            &mut registers,
            note,
            &mut (),
        ) {
            Some(at) => self.enter_noting(registers, at, note),
            None => Err(Fault::NoStart),
        }
    }

    /// The state after `key` is pressed in `state`. A key that does nothing leaves the
    /// state as it is.
    pub fn press(&self, state: State, key: Key) -> Result<State, Fault> {
        self.press_noting(state, key, &mut |_| {})
    }

    pub(crate) fn press_noting(
        &self,
        state: State,
        key: Key,
        note: &mut dyn FnMut(Note),
    ) -> Result<State, Fault> {
        self.press_shadowed(state, key, note, &mut ())
    }

    /// The state after `key` is pressed in `state`, as [`Vm::press`] gives it, with
    /// what the commands run did with the bits `taint` starts with.
    pub(crate) fn press_tainted(
        &self,
        state: State,
        key: Key,
        note: &mut dyn FnMut(Note),
        taint: &mut Taint,
    ) -> Result<State, Fault> {
        self.press_shadowed(state, key, note, taint)
    }

    /// The state after `key` is pressed in `state`, as [`Vm::press`] gives it, with
    /// where each bit of the registers it leaves came from.
    pub(crate) fn press_traced(
        &self,
        state: State,
        key: Key,
        note: &mut dyn FnMut(Note),
        provenance: &mut Provenance,
    ) -> Result<State, Fault> {
        self.press_shadowed(state, key, note, provenance)
    }

    /// The state after `key` is pressed in `state`, as [`Vm::press`] gives it, taking
    /// from `recall` where the jumps it makes led before.
    pub(crate) fn press_recalling(
        &self,
        state: State,
        key: Key,
        note: &mut dyn FnMut(Note),
        recall: &mut Recall,
    ) -> Result<State, Fault> {
        self.press_shadowed(state, key, note, recall)
    }

    fn press_shadowed(
        &self,
        state: State,
        key: Key,
        note: &mut dyn FnMut(Note),
        shadow: &mut impl Shadow,
    ) -> Result<State, Fault> {
        let menu = self
            .disc
            .menu(state.menu)
            .ok_or(Fault::NoSuchMenu(state.menu))?;
        let mut remote = |command: Option<Command>, note: &mut dyn FnMut(Note)| match command {
            Some(c) => self.follow(state, Origin::Remote { key }, &[c], note, shadow),
            None => Ok(state),
        };
        match key {
            Key::Title => return remote(self.disc.remote.title, note),
            Key::Menu => return remote(self.disc.remote.menu, note),
            Key::Return => return remote(self.disc.remote.r#return, note),
            Key::Wait if menu.clips.is_empty() => return Ok(state),
            Key::Wait => {
                let from = Origin::Post { menu: state.menu };
                return self.follow(state, from, &menu.post, note, shadow);
            }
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
                    button: number,
                    ..state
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
            Key::Enter => {
                let from = Origin::Button {
                    menu: state.menu,
                    button: state.button,
                };
                self.follow(state, from, &button.commands(), note, shadow)
            }
            Key::Title | Key::Menu | Key::Return | Key::Wait => {
                unreachable!("remote keys and waiting are handled above")
            }
        }
    }

    /// Runs `commands` from `from` in `state`: the menu their jump leads to, or `state`
    /// with the registers they changed if they end without one.
    fn follow(
        &self,
        state: State,
        from: Origin,
        commands: &[Command],
        note: &mut dyn FnMut(Note),
        shadow: &mut impl Shadow,
    ) -> Result<State, Fault> {
        let mut registers = state.registers;
        match self.execute(from, commands, &mut registers, note, shadow) {
            Some(at) => {
                shadow.jumping(at, &registers);
                if let Some(entered) = shadow.recall(at, &registers) {
                    return entered;
                }
                let entered = self.enter_shadowed(registers, at, note, shadow);
                shadow.remember(at, registers, entered);
                entered
            }
            None => Ok(State { registers, ..state }),
        }
    }

    /// The state after jumping to the menu `at` with `registers`: the menu its pre
    /// commands lead to, with that menu's default button selected.
    pub fn enter(&self, registers: Registers, at: MenuRef) -> Result<State, Fault> {
        self.enter_noting(registers, at, &mut |_| {})
    }

    pub(crate) fn enter_noting(
        &self,
        registers: Registers,
        at: MenuRef,
        note: &mut dyn FnMut(Note),
    ) -> Result<State, Fault> {
        self.enter_shadowed(registers, at, note, &mut ())
    }

    fn enter_shadowed(
        &self,
        mut registers: Registers,
        at: MenuRef,
        note: &mut dyn FnMut(Note),
        shadow: &mut impl Shadow,
    ) -> Result<State, Fault> {
        // A chain may come back to a menu with other values in the registers (to count
        // something round, say); only the same menu with the same registers is a loop.
        let mut seen = BTreeSet::new();
        let mut current = at;
        loop {
            if !seen.insert((current, registers)) || seen.len() > MAX_CHAIN {
                return Err(Fault::JumpLoop(at));
            }
            let menu = self.disc.menu(current).ok_or(Fault::NoSuchMenu(current))?;
            note(Note::Entered(current));
            let from = Origin::Pre { menu: current };
            match self.execute(from, &menu.pre, &mut registers, note, shadow) {
                Some(next) => current = next,
                None if !menu.is_shown() => return Err(Fault::NoStill(current)),
                None if menu.buttons.is_empty() => {
                    return Ok(State {
                        menu: current,
                        button: 0,
                        registers,
                    });
                }
                None => {
                    return menu
                        .button(menu.default_button)
                        .map(|_| State {
                            menu: current,
                            button: menu.default_button,
                            registers,
                        })
                        .ok_or(Fault::NoSuchButton {
                            menu: current,
                            number: menu.default_button,
                        });
                }
            }
        }
    }

    /// Runs `commands` from `from` on `registers` until one jumps: the menu it jumps
    /// to, or `None` if they run to the end without a jump.
    fn execute(
        &self,
        from: Origin,
        commands: &[Command],
        registers: &mut Registers,
        note: &mut dyn FnMut(Note),
        shadow: &mut impl Shadow,
    ) -> Option<MenuRef> {
        let mut i = 0;
        while i < commands.len() {
            let command = i + 1;
            match commands[i] {
                Command::JumpMenu(at) => return Some(at),
                Command::Set(set) => {
                    for gprm in reads(set) {
                        if !registers.is_written(gprm) {
                            note(Note::UnwrittenRead {
                                from,
                                command,
                                gprm,
                            });
                        }
                    }
                    if overflows(set, &registers.gprms) {
                        note(Note::Overflow {
                            from,
                            command,
                            gprm: set.gprm,
                        });
                    }
                    shadow.set(set, &registers.gprms);
                    set.apply(&mut registers.gprms);
                    registers.written |= 1 << set.gprm;
                    if let (SetOp::Swap, Operand::Gprm(g)) = (set.op, set.operand) {
                        registers.written |= 1 << g;
                    }
                }
                Command::If { test, then } => {
                    // A compare-and-skip block: the comparison of a register with a
                    // constant, and when it fails the commands it guards are skipped
                    // (as many as are left, if fewer).
                    if !registers.is_written(test.gprm) {
                        note(Note::UnwrittenRead {
                            from,
                            command,
                            gprm: test.gprm,
                        });
                    }
                    shadow.test(test, &registers.gprms);
                    if !test.holds(&registers.gprms) {
                        i += usize::from(then);
                    }
                }
            }
            i += 1;
        }
        None
    }
}

/// Bits of the registers, one mask per register, `g0` first.
pub type Bits = [u16; GPRMS as usize];

/// What follows the values of some register bits through the commands run, alongside
/// the machine.
trait Shadow {
    /// `set` is about to run on registers holding `gprms`.
    fn set(&mut self, set: Set, gprms: &[u16; GPRMS as usize]);
    /// `test` is about to be made on registers holding `gprms`.
    fn test(&mut self, test: Test, gprms: &[u16; GPRMS as usize]);
    /// What jumping to `at` with `registers` led to before, if it is known.
    fn recall(&self, _at: MenuRef, _registers: &Registers) -> Option<Result<State, Fault>> {
        None
    }
    /// Jumping to `at` with `registers` led to `entered`.
    fn remember(&mut self, _at: MenuRef, _registers: Registers, _entered: Result<State, Fault>) {}
    /// The commands of a key press jump to `at` with `registers`.
    fn jumping(&mut self, _at: MenuRef, _registers: &Registers) {}
}

/// Follows nothing.
impl Shadow for () {
    fn set(&mut self, _: Set, _: &[u16; GPRMS as usize]) {}
    fn test(&mut self, _: Test, _: &[u16; GPRMS as usize]) {}
}

/// Remembers where jumps led, for key presses that make the same jumps with the same
/// registers: their notes are made only the first time.
#[derive(Debug, Default)]
pub(crate) struct Recall {
    jumps: Vec<(MenuRef, Registers, Result<State, Fault>)>,
}

impl Recall {
    /// Forgets every jump.
    pub fn clear(&mut self) {
        self.jumps.clear();
    }
}

impl Shadow for Recall {
    fn set(&mut self, _: Set, _: &[u16; GPRMS as usize]) {}
    fn test(&mut self, _: Test, _: &[u16; GPRMS as usize]) {}
    fn recall(&self, at: MenuRef, registers: &Registers) -> Option<Result<State, Fault>> {
        self.jumps
            .iter()
            .find(|(a, r, _)| *a == at && r == registers)
            .map(|&(_, _, entered)| entered)
    }
    fn remember(&mut self, at: MenuRef, registers: Registers, entered: Result<State, Fault>) {
        // A few jumps are all a key press's ways out make again.
        if self.jumps.len() >= 64 {
            self.jumps.clear();
        }
        self.jumps.push((at, registers, entered));
    }
}

/// Where the values of two sets of register bits go as commands run: the *frame*,
/// bits whose values the exploration does not tell states apart by but keeps, and the
/// *dead* bits, whose values it takes no play to read.
///
/// The machine runs with the bits' actual values; the taint tells whether other
/// values would have run the same way and where they would have ended up. It is
/// conservative: anything it cannot follow bit by bit counts as a read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Taint {
    /// The frame bits still holding their own value, in their own place.
    pub kept: Bits,
    /// The bits whose value was made from frame bits some other way.
    pub derived: Bits,
    /// The bits whose value comes from dead bits.
    pub dead: Bits,
    /// Whether a test or arithmetic depended on frame bits.
    pub reads_frame: bool,
    /// Whether a test or arithmetic depended on dead bits.
    pub reads_dead: bool,
    /// The frame bits a test or arithmetic depended on while still in their own
    /// place.
    pub read_kept: Bits,
    /// Whether a test or arithmetic depended on a value made from frame bits.
    pub read_derived: bool,
    /// The frame the taint started with.
    frame: Bits,
    /// The first jump the commands of the key made, with the registers then, if the
    /// frame was kept as it was until then.
    pub jump: Option<(MenuRef, Registers)>,
    /// Whether the first jump was made.
    jumped: bool,
}

impl Taint {
    /// A taint of the bits of `frame`, and of the bits of `dead` outside it.
    pub fn new(frame: &Bits, dead: &Bits) -> Self {
        Taint {
            kept: *frame,
            derived: [0; GPRMS as usize],
            dead: std::array::from_fn(|g| dead[g] & !frame[g]),
            reads_frame: false,
            reads_dead: false,
            read_kept: [0; GPRMS as usize],
            read_derived: false,
            frame: *frame,
            jump: None,
            jumped: false,
        }
    }

    /// Whether the run kept the frame `frame` as it was, and nothing else depends on
    /// it: then any values of it would have run the same way and been kept.
    pub fn keeps(&self, frame: &Bits) -> bool {
        !self.reads_frame && self.derived == [0; GPRMS as usize] && self.kept == *frame
    }

    /// Whether nothing in the result outside `dead` depends on the frame: any values
    /// of it would have given the same result, but for those bits.
    pub fn forgets(&self, dead: &Bits) -> bool {
        !self.reads_frame
            && (0..GPRMS as usize).all(|g| (self.kept[g] | self.derived[g]) & !dead[g] == 0)
    }

    /// Whether the run read dead bits, or left their values outside `dead`.
    pub fn uses_dead(&self, dead: &Bits) -> bool {
        self.reads_dead || (0..GPRMS as usize).any(|g| self.dead[g] & !dead[g] != 0)
    }

    fn frame(&self, g: usize) -> u16 {
        self.kept[g] | self.derived[g]
    }

    /// Notes a read of register `g`'s bits `bits`.
    fn read(&mut self, g: usize, bits: u16) {
        if self.frame(g) & bits != 0 {
            self.reads_frame = true;
        }
        self.read_kept[g] |= self.kept[g] & bits;
        if self.derived[g] & bits != 0 {
            self.read_derived = true;
        }
        if self.dead[g] & bits != 0 {
            self.reads_dead = true;
        }
    }

    /// Register `g` now holds a value made from everything it held and `extra`.
    fn mix(&mut self, g: usize, extra: (u16, u16)) {
        let frame = self.frame(g) | extra.0;
        self.derived[g] = if frame == 0 { 0 } else { u16::MAX };
        self.kept[g] = 0;
        self.dead[g] = if self.dead[g] | extra.1 == 0 {
            0
        } else {
            u16::MAX
        };
    }
}

impl Shadow for Taint {
    fn set(&mut self, set: Set, gprms: &[u16; GPRMS as usize]) {
        let d = usize::from(set.gprm);
        // A register operand whose value depends on no tainted bit is a constant.
        let operand = match set.operand {
            Operand::Constant(c) => Ok(c),
            Operand::Gprm(g) => {
                let g = usize::from(g);
                if self.frame(g) | self.dead[g] == 0 {
                    Ok(gprms[g])
                } else {
                    Err(g)
                }
            }
        };
        match (set.op, operand) {
            (SetOp::Mov, Ok(_)) => {
                self.kept[d] = 0;
                self.derived[d] = 0;
                self.dead[d] = 0;
            }
            (SetOp::Mov, Err(g)) if g == d => {}
            (SetOp::Mov, Err(g)) => {
                self.derived[d] = self.frame(g);
                self.kept[d] = 0;
                self.dead[d] = self.dead[g];
            }
            (SetOp::Swap, Ok(_)) => {
                // A swap with a register whose value depends on nothing tainted.
                let g = match set.operand {
                    Operand::Gprm(g) => usize::from(g),
                    Operand::Constant(_) => d,
                };
                let moved = (self.frame(d), self.dead[d]);
                self.kept[d] = 0;
                self.derived[d] = 0;
                self.dead[d] = 0;
                if g != d {
                    self.kept[g] = 0;
                    self.derived[g] = moved.0;
                    self.dead[g] = moved.1;
                }
            }
            (SetOp::Swap, Err(g)) => {
                if g != d {
                    let ours = (self.frame(d), self.dead[d]);
                    self.derived[d] = self.frame(g);
                    self.dead[d] = self.dead[g];
                    self.kept[d] = 0;
                    self.derived[g] = ours.0;
                    self.dead[g] = ours.1;
                    self.kept[g] = 0;
                }
            }
            (SetOp::And, Ok(c)) => {
                self.kept[d] &= c;
                self.derived[d] &= c;
                self.dead[d] &= c;
            }
            (SetOp::Or, Ok(c)) => {
                self.kept[d] &= !c;
                self.derived[d] &= !c;
                self.dead[d] &= !c;
            }
            (SetOp::Xor, Ok(c)) => {
                self.derived[d] |= self.kept[d] & c;
                self.kept[d] &= !c;
            }
            (SetOp::And | SetOp::Or | SetOp::Xor, Err(g)) => {
                // Bit by bit: each bit of the result is made from the same bit of both.
                let extra = (self.frame(g), self.dead[g]);
                self.derived[d] |= self.kept[d] | extra.0;
                self.kept[d] = 0;
                self.dead[d] |= extra.1;
            }
            (SetOp::Add | SetOp::Sub, Ok(c)) => {
                let tainted = self.frame(d) | self.dead[d];
                if tainted == 0 {
                    return;
                }
                // The bits from the lowest tainted one up are left alone when the
                // constant has none of them and nothing carries or borrows into them.
                let low = (1u16 << tainted.trailing_zeros()) - 1;
                let (a, b) = (gprms[d] & low, c & low);
                let alone = c & !low == 0
                    && match set.op {
                        SetOp::Add => u32::from(a) + u32::from(b) <= u32::from(low),
                        _ => a >= b,
                    };
                // Or they all lie below the constant's lowest bit, which neither change
                // nor carry, and the rest does not pass either end of the range.
                let below = (1u16 << c.trailing_zeros().min(15)) - 1;
                let high = gprms[d] & !below;
                let under = c != 0
                    && tainted & !below == 0
                    && match set.op {
                        SetOp::Add => u32::from(high) + u32::from(c) <= 0xffff,
                        _ => high >= c,
                    };
                if !alone && !under {
                    self.read(d, u16::MAX);
                    self.mix(d, (0, 0));
                }
            }
            (SetOp::Mul | SetOp::Div, Ok(1)) => {}
            (SetOp::Div, Ok(c)) if c.is_power_of_two() => {
                // A shift down: the bits below the divisor's are dropped, the others
                // moved.
                let k = c.trailing_zeros();
                self.derived[d] = self.frame(d) >> k;
                self.kept[d] = 0;
                self.dead[d] >>= k;
            }
            (SetOp::Mul, Ok(c))
                if c.is_power_of_two()
                    && u32::from(gprms[d] | self.frame(d) | self.dead[d]) << c.trailing_zeros()
                        <= 0xffff =>
            {
                // A shift up that no value of the tainted bits takes past the range.
                let k = c.trailing_zeros();
                self.derived[d] = self.frame(d) << k;
                self.kept[d] = 0;
                self.dead[d] <<= k;
            }
            (_, operand) => {
                // Multiplication and division, or addition of tainted values.
                let extra = match operand {
                    Ok(_) => (0, 0),
                    Err(g) => {
                        self.read(g, u16::MAX);
                        (self.frame(g), self.dead[g])
                    }
                };
                self.read(d, u16::MAX);
                if self.frame(d) | self.dead[d] | extra.0 | extra.1 != 0 {
                    self.mix(d, extra);
                }
            }
        }
    }

    fn test(&mut self, test: Test, _: &[u16; GPRMS as usize]) {
        self.read(usize::from(test.gprm), u16::MAX);
    }

    fn recall(&self, _: MenuRef, _: &Registers) -> Option<Result<State, Fault>> {
        None
    }

    fn remember(&mut self, _: MenuRef, _: Registers, _: Result<State, Fault>) {}

    fn jumping(&mut self, at: MenuRef, registers: &Registers) {
        if !self.jumped {
            self.jumped = true;
            if self.keeps(&self.frame.clone()) {
                self.jump = Some((at, *registers));
            }
        }
    }
}

/// Where the values in the registers come from as a key press runs, bit by bit. The
/// *original* bits are those the registers held when the press began.
///
/// Each bit of a register holds a constant, an original bit of one register in its
/// own place (flipped or not), or a value made some other way from some original bits.
/// Tests, and arithmetic whose result would leave the range for some values of the
/// bits it is made from, are *decisions*: each is noted with the original bits it
/// depends on and which way it went. A run from other original bits that makes every
/// decision the same way runs the same commands, leaves the same constants and makes
/// each other bit from the same original bits in the same way. Each register also has
/// a number that its value is at most in every such run: the bits above it hold 0.
#[derive(Clone, Debug)]
pub(crate) struct Provenance {
    /// For each register, the register whose original bits its `same` bits hold.
    from: [u8; GPRMS as usize],
    /// The bits holding an original bit of `from` in the same place.
    same: [u16; GPRMS as usize],
    /// The `same` bits that hold it flipped.
    flip: [u16; GPRMS as usize],
    /// The bits made some other way, from the original bits `mixed`.
    made: [u16; GPRMS as usize],
    mixed: [Bits; GPRMS as usize],
    /// For each register, a number its value is at most in every run that makes each
    /// decision the same way.
    top: [u16; GPRMS as usize],
    /// The original bits the decisions depended on.
    pub read: Bits,
    /// The decisions that depended on original bits, in the order made: the bits, and
    /// whether the test held (or the arithmetic stayed within the range).
    pub decisions: Vec<(Bits, bool)>,
    /// The original bits a decision had better depend on, where it may depend on some
    /// or others: a test that a register differs from a constant depends on any one of
    /// the bits that differ, and one made from these is taken first.
    pub prefer: Bits,
}

const NO_BITS: Bits = [0; GPRMS as usize];

fn or_bits(a: &Bits, b: &Bits) -> Bits {
    std::array::from_fn(|g| a[g] | b[g])
}

/// The bits up to the highest one of `x`.
fn up_to(x: u32) -> u16 {
    if x > 0xffff {
        u16::MAX
    } else if x == 0 {
        0
    } else {
        u16::MAX >> (x as u16).leading_zeros()
    }
}

impl Default for Provenance {
    fn default() -> Self {
        Provenance {
            from: std::array::from_fn(|g| g as u8),
            same: [u16::MAX; GPRMS as usize],
            flip: [0; GPRMS as usize],
            made: [0; GPRMS as usize],
            mixed: [NO_BITS; GPRMS as usize],
            top: [u16::MAX; GPRMS as usize],
            read: NO_BITS,
            decisions: Vec::new(),
            prefer: NO_BITS,
        }
    }
}

impl Provenance {
    /// The original bits that bits `bits` of register `g` are made from.
    pub fn sources(&self, g: usize, bits: u16) -> Bits {
        let mut out = if self.made[g] & bits != 0 {
            self.mixed[g]
        } else {
            NO_BITS
        };
        out[usize::from(self.from[g])] |= self.same[g] & bits;
        out
    }

    /// The bits of register `g` that hold its own original bits in place, and those of
    /// them flipped.
    pub fn kept(&self, g: usize) -> (u16, u16) {
        if usize::from(self.from[g]) == g {
            (self.same[g], self.flip[g])
        } else {
            (0, 0)
        }
    }

    /// The bits of register `g` that do not hold a constant.
    pub fn dependent(&self, g: usize) -> u16 {
        self.same[g] | self.made[g]
    }

    /// Bits `bits` of register `d` now hold constants.
    fn clear(&mut self, d: usize, bits: u16) {
        self.same[d] &= !bits;
        self.flip[d] &= !bits;
        self.made[d] &= !bits;
        if self.made[d] == 0 {
            self.mixed[d] = NO_BITS;
        }
    }

    /// Bits `bits` of register `d` are now made from the original bits `sources`.
    fn make(&mut self, d: usize, bits: u16, sources: Bits) {
        self.clear(d, bits);
        if bits == 0 || sources == NO_BITS {
            return;
        }
        self.made[d] |= bits;
        self.mixed[d] = or_bits(&self.mixed[d], &sources);
    }

    fn copy(&mut self, d: usize, g: usize) {
        self.top[d] = self.top[g];
        self.from[d] = self.from[g];
        self.same[d] = self.same[g];
        self.flip[d] = self.flip[g];
        self.made[d] = self.made[g];
        self.mixed[d] = self.mixed[g];
    }

    /// The original bits that decide that register `g` differs from a constant in the
    /// bits `diff`: those of one bit that differs, as any run with the same original
    /// bits makes that bit the same and so differs too. None if a bit that holds a
    /// constant differs; else those of a bit made from [`Provenance::prefer`] alone if
    /// there is one, or from the fewest original bits.
    fn differing(&self, g: usize, diff: u16) -> Bits {
        if diff & !self.dependent(g) != 0 {
            return NO_BITS;
        }
        let mut best: Option<(bool, u32, Bits)> = None;
        for j in 0..16 {
            if diff & 1 << j == 0 {
                continue;
            }
            let sources = self.sources(g, 1 << j);
            let preferred = (0..GPRMS as usize).all(|r| sources[r] & !self.prefer[r] == 0);
            let count: u32 = sources.iter().map(|b| b.count_ones()).sum();
            let rank = (!preferred, count);
            if best.is_none_or(|(p, c, _)| rank < (p, c)) {
                best = Some((rank.0, rank.1, sources));
            }
        }
        best.map_or(NO_BITS, |(_, _, sources)| sources)
    }

    /// Register `d`, which now holds `value`, is at most `top` in every run that makes
    /// each decision the same way: so are the constants and the other bits at their
    /// highest, and the bits above that hold 0.
    fn bound(&mut self, d: usize, value: u16, top: u32) {
        let top = top.min(u32::from(value | self.dependent(d))) as u16;
        self.top[d] = top;
        self.clear(d, !up_to(u32::from(top)));
    }

    /// The highest value of `set` with operand `b` (register `r`) on register `d`, in
    /// every run that makes each decision the same way, where it stays within the
    /// range; past the range, the result is a constant and its own value bounds it.
    fn highest(&self, set: Set, d: usize, b: u16, r: Option<usize>) -> u32 {
        let top_a = u32::from(self.top[d]);
        let (top_b, low_b) = match r {
            Some(g) => (u32::from(self.top[g]), u32::from(b & !self.dependent(g))),
            None => (u32::from(b), u32::from(b)),
        };
        match set.op {
            SetOp::Mov => top_b,
            SetOp::Swap => match r {
                Some(_) => top_b,
                None => u32::from(b),
            },
            SetOp::And => top_a.min(top_b),
            SetOp::Or | SetOp::Xor => u32::from(up_to(top_a.max(top_b))),
            SetOp::Add => top_a + top_b,
            // At least the operand's constant bits are taken away, where the value
            // stays at least 0.
            SetOp::Sub => top_a.saturating_sub(low_b),
            SetOp::Mul => top_a * top_b,
            SetOp::Div => top_a / low_b.max(1),
            SetOp::Mod => top_a.min(top_b.saturating_sub(1)),
        }
    }

    /// Notes a decision on the original bits `sources` that went the way `held` says.
    fn decide(&mut self, sources: Bits, held: bool) {
        if sources != NO_BITS {
            self.read = or_bits(&self.read, &sources);
            self.decisions.push((sources, held));
        }
    }

    /// `op` with operand register `r` (or a constant) on register `d`, bit by bit.
    fn bitwise(&mut self, op: SetOp, d: usize, (a, b): (u16, u16), r: Option<usize>) {
        if r == Some(d) {
            if op == SetOp::Xor {
                self.clear(d, u16::MAX);
            }
            return;
        }
        let ca = !self.dependent(d);
        let cb = !r.map_or(0, |g| self.dependent(g));
        // The bits whose result is a constant, the bits that are `d`'s own bit (the
        // other a constant that leaves it), the bits that are the operand's, and the
        // others, made from both.
        let constant = match op {
            SetOp::And => (ca & cb) | (ca & !a) | (cb & !b),
            SetOp::Or => (ca & cb) | (ca & a) | (cb & b),
            _ => ca & cb,
        };
        let own = !constant & cb;
        let theirs = !constant & ca;
        let both = !(constant | own | theirs);
        // The operand's bits that hold original bits in place, of the register whose
        // original bits `d` holds in place (or `d` keeps none of its own): they stay
        // in place, as a field written back where it was read from.
        let carried = match r {
            Some(g) if self.from[g] == self.from[d] || self.same[d] & !(theirs | constant) == 0 => {
                theirs & self.same[g]
            }
            _ => 0,
        };
        let from_operand = r.map_or(NO_BITS, |g| self.sources(g, theirs & !carried));
        let from_both = or_bits(
            &self.sources(d, both),
            &r.map_or(NO_BITS, |g| self.sources(g, both)),
        );
        if op == SetOp::Xor {
            self.flip[d] ^= own & b & self.same[d];
        }
        self.clear(d, constant);
        self.make(d, theirs & !carried, from_operand);
        self.make(d, both, from_both);
        if let Some(g) = r.filter(|_| carried != 0) {
            self.clear(d, carried);
            self.from[d] = self.from[g];
            self.same[d] |= carried;
            let flipped = if op == SetOp::Xor { a & carried } else { 0 };
            self.flip[d] |= (self.flip[g] & carried) ^ flipped;
        }
    }

    /// Arithmetic `op` with operand register `r` (or a constant) on register `d`,
    /// which hold `a` and `b`.
    fn arithmetic(&mut self, op: SetOp, d: usize, (a, b): (u16, u16), r: Option<usize>) {
        let da = self.dependent(d);
        let db = r.map_or(0, |g| self.dependent(g));
        if da == 0 && db == 0 {
            self.clear(d, u16::MAX);
            return;
        }
        let src_a = self.sources(d, da);
        let src_b = r.map_or(NO_BITS, |g| self.sources(g, db));
        let (min_a, max_a) = (u32::from(a & !da), u32::from(a | da));
        let (min_b, max_b) = (u32::from(b & !db), u32::from(b | db));
        let (a32, b32) = (u32::from(a), u32::from(b));
        if db == 0 && matches!(op, SetOp::Add | SetOp::Sub) {
            if b == 0 {
                return;
            }
            // The bits below the constant's lowest neither change nor carry.
            let low = (1u16 << b.trailing_zeros()) - 1;
            let high = da & !low;
            let (min_h, max_h) = (u32::from(a & !da & !low), u32::from((a | da) & !low));
            let (possible, within) = match op {
                SetOp::Add => (max_h + b32 > 0xffff, a32 + b32 <= 0xffff),
                _ => (min_h < b32, a32 >= b32),
            };
            if high == 0 {
                // The bits that change are constants.
                self.clear(d, if within { !low } else { u16::MAX });
                return;
            }
            let src_high = self.sources(d, high);
            if possible {
                self.decide(src_high, within);
            }
            if !within {
                self.clear(d, u16::MAX);
                return;
            }
            let top = match op {
                SetOp::Add => max_h + b32,
                _ => max_h,
            };
            self.make(d, !low & up_to(top), src_high);
            return;
        }
        let both = or_bits(&src_a, &src_b);
        let (possible, within, top) = match op {
            SetOp::Add => (max_a + max_b > 0xffff, a32 + b32 <= 0xffff, max_a + max_b),
            SetOp::Sub => (min_a < max_b, a32 >= b32, max_a),
            SetOp::Mul => (max_a * max_b > 0xffff, a32 * b32 <= 0xffff, max_a * max_b),
            // Division or remainder by 0 gives the top of the range.
            SetOp::Div => (min_b == 0, b != 0, max_a / min_b.max(1)),
            _ => (min_b == 0, b != 0, max_a.min(max_b.saturating_sub(1))),
        };
        if possible {
            self.decide(both, within);
        }
        if !within {
            self.clear(d, u16::MAX);
            return;
        }
        let shift = (db == 0 && b.is_power_of_two()).then(|| b.trailing_zeros());
        let bits = match (op, shift) {
            (SetOp::Mul, Some(k)) => da << k,
            (SetOp::Div, Some(k)) => da >> k,
            _ => up_to(top),
        };
        self.make(d, u16::MAX, NO_BITS);
        self.make(d, bits, both);
    }
}

impl Shadow for Provenance {
    fn set(&mut self, set: Set, gprms: &[u16; GPRMS as usize]) {
        let d = usize::from(set.gprm);
        let (b, r) = match set.operand {
            Operand::Constant(c) => (c, None),
            Operand::Gprm(g) => (gprms[usize::from(g)], Some(usize::from(g))),
        };
        let a = gprms[d];
        let highest = self.highest(set, d, b, r);
        let top_d = self.top[d];
        match (set.op, r) {
            (SetOp::Mov | SetOp::Swap, Some(g)) if g == d => return,
            (SetOp::Mov, Some(g)) => self.copy(d, g),
            (SetOp::Swap, Some(g)) => {
                let ours = (
                    self.from[d],
                    self.same[d],
                    self.flip[d],
                    self.made[d],
                    self.mixed[d],
                );
                self.copy(d, g);
                (
                    self.from[g],
                    self.same[g],
                    self.flip[g],
                    self.made[g],
                    self.mixed[g],
                ) = ours;
                self.top[g] = top_d;
            }
            (SetOp::Mov | SetOp::Swap, None) => self.clear(d, u16::MAX),
            (SetOp::And | SetOp::Or | SetOp::Xor, _) => self.bitwise(set.op, d, (a, b), r),
            (op, _) => self.arithmetic(op, d, (a, b), r),
        }
        let mut after = *gprms;
        set.apply(&mut after);
        // Past the range, the result is a constant (`bound` takes its value).
        let highest = if overflows(set, gprms) {
            u32::MAX
        } else {
            highest
        };
        self.bound(d, after[d], highest);
        if let (SetOp::Swap, Some(g)) = (set.op, r) {
            self.bound(g, after[g], u32::from(self.top[g]));
        }
    }

    fn test(&mut self, test: Test, gprms: &[u16; GPRMS as usize]) {
        use ld_ir::Comparison;
        let g = usize::from(test.gprm);
        let held = test.holds(gprms);
        // A comparison with a bound whose low bits are 0 goes the same way whatever
        // the register's bits below them: `x < v` as `x / 2^t < v / 2^t`.
        let v = u32::from(test.value);
        let bound = match test.compare {
            Comparison::Lt | Comparison::Ge => Some(v),
            Comparison::Le | Comparison::Gt => Some(v + 1),
            Comparison::Eq | Comparison::Ne => None,
        };
        let low = match bound {
            Some(0) | None => 0,
            Some(b) if b > 0xffff => u16::MAX,
            Some(b) => ((1 << b.trailing_zeros()) - 1) as u16,
        };
        let dependent = self.dependent(g) & !low;
        let differs = matches!(
            (test.compare, held),
            (Comparison::Eq, false) | (Comparison::Ne, true)
        );
        if differs {
            self.decide(self.differing(g, gprms[g] ^ test.value), held);
            return;
        }
        self.decide(self.sources(g, dependent), held);
        // Every run that goes the same way has a value the test bounds: equal to the
        // constant, or at most some value, whose higher bits are then all 0.
        let at_most = match (test.compare, held) {
            (Comparison::Eq, true) | (Comparison::Ne, false) => {
                self.clear(g, u16::MAX);
                self.top[g] = test.value;
                return;
            }
            (Comparison::Lt, true) | (Comparison::Ge, false) => Some(v.checked_sub(1)),
            (Comparison::Le, true) | (Comparison::Gt, false) => Some(Some(v)),
            // At least some value: the bits are not bounded.
            _ => None,
        };
        match at_most {
            Some(Some(top)) => self.bound(g, gprms[g], top),
            // Below 0: no run goes this way.
            Some(None) => self.clear(g, u16::MAX),
            None => {}
        }
    }
}

/// The registers `set` reads: the one it writes, unless it replaces its value
/// outright, and the operand if it is a register.
fn reads(set: Set) -> impl Iterator<Item = u8> {
    let target = match (set.op, set.operand) {
        (SetOp::Mov, _) | (SetOp::Swap, Operand::Constant(_)) => None,
        _ => Some(set.gprm),
    };
    let operand = match set.operand {
        Operand::Gprm(g) => Some(g),
        Operand::Constant(_) => None,
    };
    target.into_iter().chain(operand)
}

/// Whether `set` on `gprms` gives a result the DVD-Video specification's set
/// instructions bring back into the range 0 to `0xffff`: an add or a multiply past
/// `0xffff` (which gives `0xffff`), a subtract below 0 (which gives 0), or a divide or
/// remainder by 0 (which gives `0xffff`). [`Set::apply`] gives the result itself; the
/// program never means to rely on these ends of the range.
fn overflows(set: Set, gprms: &[u16; GPRMS as usize]) -> bool {
    let a = u32::from(gprms[usize::from(set.gprm)]);
    let b = u32::from(match set.operand {
        Operand::Gprm(g) => gprms[usize::from(g)],
        Operand::Constant(c) => c,
    });
    match set.op {
        SetOp::Add => a + b > 0xffff,
        SetOp::Sub => a < b,
        SetOp::Mul => a * b > 0xffff,
        SetOp::Div | SetOp::Mod => b == 0,
        SetOp::Mov | SetOp::Swap | SetOp::And | SetOp::Or | SetOp::Xor => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(gprm: u8, op: SetOp, value: u16) -> Set {
        Set {
            gprm,
            op,
            operand: Operand::Constant(value),
        }
    }

    /// A taint of the bits `frame` of register 0.
    fn taint(frame: u16) -> Taint {
        let mut bits = [0; GPRMS as usize];
        bits[0] = frame;
        Taint::new(&bits, &[0; GPRMS as usize])
    }

    #[test]
    fn a_field_above_the_frame_is_read_and_stepped_without_reading_it() {
        // Register 0 holds a field in its top seven bits and the frame below them.
        let frame = 0x01ff;
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = (40 << 9) | 0x0123;
        let mut t = taint(frame);
        // Read into register 1, shifted down: the frame's bits drop out.
        let read = Set {
            gprm: 1,
            op: SetOp::Mov,
            operand: Operand::Gprm(0),
        };
        t.set(read, &gprms);
        gprms[1] = gprms[0];
        t.set(constant(1, SetOp::Div, 1 << 9), &gprms);
        gprms[1] >>= 9;
        assert_eq!(t.frame(1), 0);
        t.test(
            Test {
                gprm: 1,
                compare: ld_ir::Comparison::Gt,
                value: 98,
            },
            &gprms,
        );
        // Shifted up again and added in place, above the frame.
        t.set(constant(1, SetOp::Mul, 1 << 9), &gprms);
        t.set(constant(0, SetOp::Add, 10 << 9), &gprms);
        t.set(constant(0, SetOp::Sub, 5 << 9), &gprms);
        assert!(t.keeps(&[frame, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn a_step_that_may_carry_through_the_frame_reads_it() {
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x00f0;
        // The frame in the middle, the constant below it.
        let mut t = taint(0x0f00);
        t.set(constant(0, SetOp::Add, 0x0010), &gprms);
        assert!(t.reads_frame);
        // A shift up that may take the frame past the range.
        let mut t = taint(0x0f00);
        t.set(constant(0, SetOp::Mul, 1 << 5), &gprms);
        assert!(t.reads_frame);
        // Past the top of the range, the frame's value would not matter, but the
        // step leaves the range.
        gprms[0] = 0xff00;
        let mut t = taint(0x00ff);
        t.set(constant(0, SetOp::Add, 0x0200), &gprms);
        assert!(t.reads_frame);
    }

    /// Runs `sets` on `gprms` with a provenance alongside.
    fn traced(gprms: &mut [u16; GPRMS as usize], sets: &[Set]) -> Provenance {
        let mut p = Provenance::default();
        for &set in sets {
            p.set(set, gprms);
            set.apply(gprms);
        }
        p
    }

    fn register(gprm: u8, op: SetOp, from: u8) -> Set {
        Set {
            gprm,
            op,
            operand: Operand::Gprm(from),
        }
    }

    #[test]
    fn a_field_at_least_a_bound_is_still_its_own() {
        // A field of register 0, its low six bits, stepped down where it is at least
        // the step, as a clamped subtraction: its bit below the step stays in place,
        // and the bits above are made from the field.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x0082;
        let mut p = traced(
            &mut gprms,
            &[register(1, SetOp::Mov, 0), constant(1, SetOp::And, 0x003f)],
        );
        p.test(
            Test {
                gprm: 1,
                compare: ld_ir::Comparison::Lt,
                value: 2,
            },
            &gprms,
        );
        for set in [
            constant(1, SetOp::Sub, 2),
            constant(0, SetOp::And, !0x003f),
            register(0, SetOp::Or, 1),
        ] {
            p.set(set, &gprms);
            set.apply(&mut gprms);
        }
        assert_eq!(gprms[0], 0x0080);
        assert_eq!(p.kept(0).0 & 0x003f, 0x0001);
        assert_eq!(p.dependent(0) & 0x003f, 0x003f);
    }

    #[test]
    fn a_field_stepped_through_a_scratch_register_is_made_from_itself_alone() {
        // Register 0 holds a field in bits 4 to 7 between two others.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0xa35c;
        let mut p = traced(
            &mut gprms,
            &[
                register(1, SetOp::Mov, 0),
                constant(1, SetOp::And, 0x00f0),
                constant(1, SetOp::Div, 0x10),
                constant(1, SetOp::Add, 1),
            ],
        );
        p.test(
            Test {
                gprm: 1,
                compare: ld_ir::Comparison::Lt,
                value: 16,
            },
            &gprms,
        );
        for set in [
            constant(1, SetOp::Mul, 0x10),
            constant(0, SetOp::And, !0x00f0),
            register(0, SetOp::Or, 1),
        ] {
            p.set(set, &gprms);
            set.apply(&mut gprms);
        }
        assert_eq!(gprms[0], 0xa36c);
        let mut field = [0; GPRMS as usize];
        field[0] = 0x00f0;
        // The test read the field alone, and the field is made from it alone; the
        // other fields are kept in place.
        assert_eq!(p.decisions, vec![(field, true)]);
        assert_eq!(p.kept(0), (0xff0f, 0));
        assert_eq!(p.sources(0, 0x00f0), field);
        assert_eq!(p.dependent(1) & 0xff00, 0);
    }

    #[test]
    fn a_field_stepped_by_its_upper_digit_keeps_its_lower_bits_in_place() {
        // Register 0 holds a field of 12 bits, stepped through a scratch register by
        // 0x100: the bits below it pass through the scratch register unchanged.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x5312;
        let mut p = traced(
            &mut gprms,
            &[
                register(1, SetOp::Mov, 0),
                constant(1, SetOp::And, 0x0fff),
                constant(1, SetOp::Add, 0x0100),
            ],
        );
        // It wraps at the top of the field: not here.
        p.test(
            Test {
                gprm: 1,
                compare: ld_ir::Comparison::Ge,
                value: 0x1000,
            },
            &gprms,
        );
        for set in [constant(0, SetOp::And, !0x0fff), register(0, SetOp::Or, 1)] {
            p.set(set, &gprms);
            set.apply(&mut gprms);
        }
        assert_eq!(gprms[0], 0x5412);
        // Bits 8 to 11 are made from themselves; the rest stay in place.
        assert_eq!(p.kept(0), (0xf0ff, 0));
        let mut digit = [0; GPRMS as usize];
        digit[0] = 0x0f00;
        assert_eq!(p.sources(0, 0x0f00), digit);
    }

    #[test]
    fn a_comparison_with_a_round_bound_decides_on_the_bits_above_it() {
        // Register 0 holds two fields: its low byte, and above it a count of 256s.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x0312;
        let decided = |compare, value| {
            let mut p = Provenance::default();
            p.test(
                Test {
                    gprm: 0,
                    compare,
                    value,
                },
                &gprms,
            );
            p.decisions.iter().map(|(b, _)| b[0]).collect::<Vec<u16>>()
        };
        // Below 0x0400 whatever the low byte: the bits from 10 up decide it.
        assert_eq!(decided(ld_ir::Comparison::Lt, 0x0400), [0xfc00]);
        // At most 0x02ff: the bits from 8 up.
        assert_eq!(decided(ld_ir::Comparison::Le, 0x02ff), [0xff00]);
        // Equal to it: every bit.
        assert_eq!(decided(ld_ir::Comparison::Eq, 0x0312), [0xffff]);
    }

    #[test]
    fn a_register_that_differs_from_a_constant_decides_on_one_bit_that_differs() {
        // Register 0 holds two fields, its high and its low byte.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x1234;
        let decided = |value, prefer: u16, sets: &[Set]| {
            let mut gprms = gprms;
            let mut p = traced(&mut gprms, sets);
            p.prefer[0] = prefer;
            p.test(
                Test {
                    gprm: 0,
                    compare: ld_ir::Comparison::Eq,
                    value,
                },
                &gprms,
            );
            p.decisions.iter().map(|(b, _)| b[0]).collect::<Vec<u16>>()
        };
        // The high byte differs in bits 10 and 14: the lowest is taken.
        assert_eq!(decided(0x5634, 0, &[]), [0x0400]);
        // Both bytes differ: a bit of the byte preferred.
        assert_eq!(decided(0x1235, 0xff00, &[]), [0x0001]);
        assert_eq!(decided(0x1334, 0x00ff, &[]), [0x0100]);
        assert_eq!(decided(0x1335, 0x00ff, &[]), [0x0001]);
        // The high byte cleared to a constant that differs: no original bit decides.
        assert_eq!(
            decided(0x1234, 0, &[constant(0, SetOp::And, 0x00ff)]),
            Vec::<u16>::new()
        );
        // Equal: every bit decides.
        assert_eq!(decided(0x1234, 0x00ff, &[]), [0xffff]);
    }

    #[test]
    fn a_field_stepped_in_place_at_the_top_decides_on_itself_alone() {
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = (40 << 9) | 0x0123;
        let p = traced(
            &mut gprms,
            &[
                constant(0, SetOp::Add, 10 << 9),
                constant(0, SetOp::Xor, 0x0003),
            ],
        );
        // It may pass the top of the range, so it is a decision on the bits from the
        // constant's lowest up; those below are kept.
        let mut top = [0; GPRMS as usize];
        top[0] = 0xfc00;
        assert_eq!(p.decisions, vec![(top, true)]);
        assert_eq!(p.kept(0), (0x03ff, 0x0003));
        assert_eq!(p.sources(0, 0xfc00), top);
        // Past the range, every bit is a constant.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0xfc00;
        let p = traced(&mut gprms, &[constant(0, SetOp::Add, 10 << 9)]);
        assert_eq!(p.decisions, vec![(top, false)]);
        assert_eq!(p.dependent(0), 0);
    }

    /// A step of a press: a command, or commands run where a test holds.
    enum Step {
        Set(Set),
        When(Test, Vec<Set>),
    }

    fn test(compare: ld_ir::Comparison, value: u16) -> Test {
        Test {
            gprm: 1,
            compare,
            value,
        }
    }

    /// Runs `steps` on `gprms` with a provenance alongside; also gives the way each
    /// test and each command went (held, or within the range).
    fn stepped(gprms: &mut [u16; GPRMS as usize], steps: &[Step]) -> (Provenance, Vec<bool>) {
        let mut p = Provenance::default();
        let mut ways = Vec::new();
        let set = |p: &mut Provenance,
                   ways: &mut Vec<bool>,
                   gprms: &mut [u16; GPRMS as usize],
                   s: &Set| {
            ways.push(overflows(*s, gprms));
            p.set(*s, gprms);
            s.apply(gprms);
        };
        for step in steps {
            match step {
                Step::Set(s) => set(&mut p, &mut ways, gprms, s),
                Step::When(t, sets) => {
                    p.test(*t, gprms);
                    let held = t.holds(gprms);
                    ways.push(held);
                    if held {
                        for s in sets {
                            set(&mut p, &mut ways, gprms, s);
                        }
                    }
                }
            }
        }
        (p, ways)
    }

    /// A step of the field of ten values in bits 8 to 11 of register 0, through
    /// register 1, as the compiler writes it: on by `amount` and round past the last
    /// value, or on and held at the last value, or down and held at 0.
    fn dial(amount: u16, wrap: bool, add: bool) -> Vec<Step> {
        use ld_ir::Comparison;
        let n = 10;
        let mut steps = vec![
            Step::Set(register(1, SetOp::Mov, 0)),
            Step::Set(constant(1, SetOp::And, 0x0f00)),
            Step::Set(constant(1, SetOp::Div, 0x0100)),
        ];
        match (wrap, add) {
            (true, _) => {
                let by = if add { amount } else { n - amount };
                steps.push(Step::Set(constant(1, SetOp::Add, by)));
                steps.push(Step::When(
                    test(Comparison::Ge, n),
                    vec![constant(1, SetOp::Sub, n)],
                ));
            }
            (false, true) => {
                steps.push(Step::Set(constant(1, SetOp::Add, amount)));
                steps.push(Step::When(
                    test(Comparison::Gt, n - 1),
                    vec![constant(1, SetOp::Mov, n - 1)],
                ));
            }
            (false, false) => {
                steps.push(Step::When(
                    test(Comparison::Lt, amount),
                    vec![constant(1, SetOp::Mov, amount)],
                ));
                steps.push(Step::Set(constant(1, SetOp::Sub, amount)));
            }
        }
        for set in [
            constant(1, SetOp::Mul, 0x0100),
            constant(0, SetOp::And, !0x0f00),
            register(0, SetOp::Or, 1),
        ] {
            steps.push(Step::Set(set));
        }
        steps
    }

    #[test]
    fn a_field_going_round_past_its_last_value_leaves_the_bit_above_it_alone() {
        // At 9, one on goes past the last value, 9, and back by ten: the result is
        // at most 15 + 1 - 10 whatever the field held, so the bit above the field,
        // another field's, stays in place and nothing is made from it.
        let mut gprms = [0; GPRMS as usize];
        gprms[0] = 0x1900;
        let (p, _) = stepped(&mut gprms, &dial(1, true, true));
        assert_eq!(gprms[0], 0x1000);
        let mut field = [0; GPRMS as usize];
        field[0] = 0x0f00;
        assert_eq!(p.kept(0).0 & 0x1000, 0x1000);
        assert_eq!(p.sources(0, 0x0f00), field);
        assert!(p.decisions.iter().all(|(bits, _)| bits[0] & 0x1000 == 0));
        // Going round one way, the field is at most 6, so its top bit is 0 too.
        assert_eq!(p.dependent(0) & 0x0f00, 0x0700);
    }

    #[test]
    fn the_bounds_hold_for_every_run_that_decides_the_same_way() {
        // For each step of the dial and each value of register 0's bits 7 to 13, a
        // run from any other such value that goes each way the same leaves the same
        // constants, keeps the bits kept in place, and is at most each register's
        // bound.
        let mut steps = Vec::new();
        for amount in [1, 3, 9] {
            for (wrap, add) in [(true, true), (true, false), (false, true), (false, false)] {
                steps.push(dial(amount, wrap, add));
            }
        }
        let start = |x: u16| {
            let mut gprms = [0; GPRMS as usize];
            gprms[0] = 0x8041 | x << 7;
            gprms
        };
        for steps in &steps {
            for x in 0..1 << 7 {
                let mut gprms = start(x);
                let (p, ways) = stepped(&mut gprms, steps);
                for y in 0..1 << 7 {
                    let original = start(y);
                    let mut other = original;
                    if stepped(&mut other, steps).1 != ways {
                        continue;
                    }
                    for g in 0..GPRMS as usize {
                        let constant = !p.dependent(g);
                        assert_eq!(other[g] & constant, gprms[g] & constant, "{x} {y} g{g}");
                        let (kept, flip) = p.kept(g);
                        assert_eq!(other[g] & kept, (original[g] ^ flip) & kept, "{x} {y} g{g}");
                        assert!(other[g] <= p.top[g], "{x} {y} g{g}");
                    }
                }
            }
        }
    }
}
