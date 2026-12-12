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
/// keys do anything there. Stills never end, so post commands never run. A list of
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
            Key::Title | Key::Menu | Key::Return => unreachable!("remote keys are handled above"),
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
                None if menu.still.is_none() => return Err(Fault::NoStill(current)),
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
                    shadow.test(test);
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
    /// `test` is about to be made.
    fn test(&mut self, test: Test);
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
    fn test(&mut self, _: Test) {}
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
    fn test(&mut self, _: Test) {}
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

    fn test(&mut self, test: Test) {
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
        t.test(Test {
            gprm: 1,
            compare: ld_ir::Comparison::Gt,
            value: 98,
        });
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
}
