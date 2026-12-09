//! The navigation commands of the DVD VM and their 8-byte encoding.
//!
//! This is the one definition of the instruction set: the authoring backend encodes
//! program chains and buttons with it, and whatever reads them back decodes with it.
//! [`NavCommand`] is one command: an [`Instruction`], run only if its optional
//! [`Condition`] holds. [`NavCommand::encode`] gives its 8 bytes and
//! [`NavCommand::decode`] reads them back; every command that encodes decodes to
//! itself.
//!
//! # Encoding
//!
//! The bytes are numbered 0 to 7. The top three bits of byte 0 are the command type:
//!
//! | Type | Instructions | Condition (byte 1 bits 6–4 the comparison) |
//! |---|---|---|
//! | 0 | no-op, `goto` line (byte 7), `break` | register in byte 3, constant in bytes 4–5 or register in byte 5 (byte 1 bit 7 set for a constant) |
//! | 1 | links (byte 0 bit 4 clear; byte 1 bits 3–0 the kind) | as type 0 |
//! | 1 | jumps and calls (byte 0 bit 4 set; byte 1 bits 3–0 the kind) | registers in bytes 6 and 7 |
//! | 2 | select a button (`SetHL_BTNN`, byte 0 bits 3–0 = 6): constant in bytes 4–5 or register in byte 5 (byte 0 bit 4 set for a constant) | registers in bytes 6 and 7 |
//! | 3 | register arithmetic (byte 0 bits 3–0 the operation): register in byte 3 bits 3–0, constant in bytes 4–5 or register in byte 5 (byte 0 bit 4 set for a constant) | register in byte 2, constant in bytes 6–7 or register in byte 7 |
//! | 3 | register arithmetic as above, then a link (byte 1 bits 3–0 the kind, in bytes 6–7 as for type 1) | none: the link takes its bytes |
//!
//! Links: `LinkPGCN` (kind 4) with the program chain in bytes 6–7 (15 bits), `LinkPGN`
//! (6) with the program in byte 7 (7 bits), `LinkCN` (7) with the cell in byte 7, and
//! the link sub-instructions (1) with their code in byte 7 bits 4–0. Jumps: `Exit` (1),
//! `JumpTT` (2) and `JumpVTS_TT` (3) with the title in byte 5 (7 bits), `JumpVTS_PTT`
//! (5) with the title in byte 5 and the chapter in bytes 2–3 (10 bits), and `JumpSS` (6)
//! and `CallSS` (8), whose target is in byte 5 bits 7–6: first play (0), a menu of the
//! video manager by kind (1, kind in byte 5 bits 3–0), a menu of a titleset by kind
//! (2; for `JumpSS` the titleset in byte 4 and its title in byte 3), or a program
//! chain of the video manager's menus (3, in bytes 2–3, 15 bits). `CallSS` keeps the
//! cell to resume at in byte 4. Registers are numbered as themselves (`g0`–`g15` are
//! 0–15). Every unused bit is 0.
//!
//! Only the instructions the program needs are modelled; [`NavCommand::decode`] refuses
//! the others, and system registers (SPRMs) other than the highlighted button.

use std::fmt;

use serde::Serialize;
use thiserror::Error;

use crate::registers::{GPRMS, Operand, Set, SetOp};

/// The size of one encoded command, in bytes.
pub const COMMAND_SIZE: usize = 8;

/// How a [`Condition`] compares a register with its operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Compare {
    /// The two have a bit set in common (`&`).
    AnyBits,
    /// Equal.
    Eq,
    /// Not equal.
    Ne,
    /// Greater than or equal to.
    Ge,
    /// Greater than.
    Gt,
    /// Less than or equal to.
    Le,
    /// Less than.
    Lt,
}

impl Compare {
    /// Every comparison, in code order.
    pub const ALL: [Compare; 7] = [
        Compare::AnyBits,
        Compare::Eq,
        Compare::Ne,
        Compare::Ge,
        Compare::Gt,
        Compare::Le,
        Compare::Lt,
    ];

    fn code(self) -> u8 {
        self as u8 + 1
    }

    fn from_code(code: u8) -> Option<Compare> {
        Compare::ALL.get(usize::from(code).checked_sub(1)?).copied()
    }

    /// Whether `a` compares so with `b`.
    pub fn holds(self, a: u16, b: u16) -> bool {
        match self {
            Compare::AnyBits => a & b != 0,
            Compare::Eq => a == b,
            Compare::Ne => a != b,
            Compare::Ge => a >= b,
            Compare::Gt => a > b,
            Compare::Le => a <= b,
            Compare::Lt => a < b,
        }
    }
}

/// The condition of a command: register `gprm` compared with `operand`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Condition {
    /// The register on the left.
    pub gprm: u8,
    /// The comparison.
    pub compare: Compare,
    /// What it is compared with.
    pub operand: Operand,
}

impl Condition {
    /// Whether the condition holds for the registers `gprms`.
    pub fn holds(&self, gprms: &[u16; GPRMS as usize]) -> bool {
        let b = match self.operand {
            Operand::Gprm(g) => gprms[usize::from(g)],
            Operand::Constant(c) => c,
        };
        self.compare.holds(gprms[usize::from(self.gprm)], b)
    }
}

/// A kind of menu: what a menu key or a jump to a domain's menu by kind reaches. A
/// domain has at most one entry program chain of each kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuKind {
    /// The title menu, in the video manager.
    Title,
    /// The root menu of a titleset.
    Root,
    /// The subpicture menu of a titleset.
    Subpicture,
    /// The audio menu of a titleset.
    Audio,
    /// The angle menu of a titleset.
    Angle,
    /// The chapter menu of a titleset.
    Chapter,
}

impl MenuKind {
    /// Every kind, in code order.
    pub const ALL: [MenuKind; 6] = [
        MenuKind::Title,
        MenuKind::Root,
        MenuKind::Subpicture,
        MenuKind::Audio,
        MenuKind::Angle,
        MenuKind::Chapter,
    ];

    /// The kind's code: 2 for the title menu up to 7 for the chapter menu.
    pub fn code(self) -> u8 {
        self as u8 + 2
    }

    /// The kind with code `code`.
    pub fn from_code(code: u8) -> Option<MenuKind> {
        MenuKind::ALL
            .get(usize::from(code).checked_sub(2)?)
            .copied()
    }
}

/// A link within the current domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// The program chain with this number, 1 to 32,767 (`LinkPGCN`).
    Pgc(u16),
    /// The program with this number in the current chain, 1 to 127 (`LinkPGN`).
    Program(u8),
    /// The cell with this number in the current chain, 1 to 255 (`LinkCN`).
    Cell(u8),
    /// The start of the current cell (`LinkTopC`).
    TopCell,
    /// The next cell (`LinkNextC`).
    NextCell,
    /// The previous cell (`LinkPrevC`).
    PrevCell,
    /// The start of the current program (`LinkTopPG`).
    TopProgram,
    /// The next program (`LinkNextPG`).
    NextProgram,
    /// The previous program (`LinkPrevPG`).
    PrevProgram,
    /// The start of the current chain: its pre commands (`LinkTopPGC`).
    TopPgc,
    /// The chain named as next in the current one (`LinkNextPGC`).
    NextPgc,
    /// The chain named as previous in the current one (`LinkPrevPGC`).
    PrevPgc,
    /// The chain named as "go up" in the current one (`LinkGoUpPGC`).
    GoUpPgc,
    /// The end of the current chain: its post commands (`LinkTailPGC`).
    TailPgc,
    /// Back where a call left (`RSM`).
    Resume,
}

impl Link {
    /// The code of a link sub-instruction, or `None` for the links with a number.
    fn sub_instruction(self) -> Option<u8> {
        Some(match self {
            Link::Pgc(_) | Link::Program(_) | Link::Cell(_) => return None,
            Link::TopCell => 1,
            Link::NextCell => 2,
            Link::PrevCell => 3,
            Link::TopProgram => 5,
            Link::NextProgram => 6,
            Link::PrevProgram => 7,
            Link::TopPgc => 9,
            Link::NextPgc => 10,
            Link::PrevPgc => 11,
            Link::GoUpPgc => 12,
            Link::TailPgc => 13,
            Link::Resume => 16,
        })
    }

    fn from_sub_instruction(code: u8) -> Option<Link> {
        Some(match code {
            1 => Link::TopCell,
            2 => Link::NextCell,
            3 => Link::PrevCell,
            5 => Link::TopProgram,
            6 => Link::NextProgram,
            7 => Link::PrevProgram,
            9 => Link::TopPgc,
            10 => Link::NextPgc,
            11 => Link::PrevPgc,
            12 => Link::GoUpPgc,
            13 => Link::TailPgc,
            16 => Link::Resume,
            _ => return None,
        })
    }
}

/// Where a jump or a call goes in another domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The first-play program chain.
    FirstPlay,
    /// The video manager's menu of this kind.
    ManagerMenu(MenuKind),
    /// The video manager's menu program chain with this number, 1 to 32,767.
    ManagerPgc(u16),
    /// The menu of this kind of titleset `titleset` (1 to 99), entered through its
    /// title `title` (1 to 99).
    TitlesetMenu {
        /// The titleset.
        titleset: u8,
        /// The title of the titleset.
        title: u8,
        /// The menu.
        menu: MenuKind,
    },
}

/// Where a call goes in another domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallTarget {
    /// The first-play program chain.
    FirstPlay,
    /// The video manager's menu of this kind.
    ManagerMenu(MenuKind),
    /// The video manager's menu program chain with this number, 1 to 32,767.
    ManagerPgc(u16),
    /// The current titleset's menu of this kind.
    TitlesetMenu(MenuKind),
}

impl From<CallTarget> for Target {
    /// The jump target a call target is encoded as, with titleset and title 0.
    fn from(target: CallTarget) -> Self {
        match target {
            CallTarget::FirstPlay => Target::FirstPlay,
            CallTarget::ManagerMenu(kind) => Target::ManagerMenu(kind),
            CallTarget::ManagerPgc(pgc) => Target::ManagerPgc(pgc),
            CallTarget::TitlesetMenu(menu) => Target::TitlesetMenu {
                titleset: 0,
                title: 0,
                menu,
            },
        }
    }
}

/// One instruction of the DVD VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Instruction {
    /// Do nothing.
    Nop,
    /// Go on at this command of the current list, counted from 1 (`Goto`).
    Goto(u8),
    /// Stop running the current list of commands (`Break`).
    Break,
    /// Leave the disc (`Exit`).
    Exit,
    /// Link within the domain.
    Link(Link),
    /// Play title `n` of the disc, 1 to 99 (`JumpTT`).
    JumpTitle(u8),
    /// Play title `n` of the current titleset, 1 to 99 (`JumpVTS_TT`).
    JumpTitlesetTitle(u8),
    /// Play a chapter of a title of the current titleset (`JumpVTS_PTT`).
    JumpTitlesetChapter {
        /// The title, 1 to 99.
        title: u8,
        /// The chapter, 1 to 999.
        chapter: u16,
    },
    /// Jump to another domain (`JumpSS`).
    Jump(Target),
    /// Call another domain, to resume at a cell of the current title later (`CallSS`).
    Call {
        /// Where to.
        target: CallTarget,
        /// The cell to resume at, or 0 for where the title was.
        resume_cell: u8,
    },
    /// Highlight a button (`SetHL_BTNN`): a constant is the button's number, 1 to 36;
    /// a register holds the number times 1024, as the highlighted-button register does.
    SelectButton(Operand),
    /// Register arithmetic.
    Set(Set),
    /// Register arithmetic, then a link within the domain, in one instruction: for
    /// example a button that sets a register and links to a chain that reads it. It
    /// cannot have a condition, whose bytes the link takes.
    SetLink {
        /// The arithmetic, done first.
        set: Set,
        /// The link.
        link: Link,
    },
}

impl From<Set> for Instruction {
    fn from(set: Set) -> Self {
        Instruction::Set(set)
    }
}

impl From<Link> for Instruction {
    fn from(link: Link) -> Self {
        Instruction::Link(link)
    }
}

/// One navigation command: an instruction and, optionally, the condition it runs
/// under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct NavCommand {
    /// The instruction runs only if this holds; always without one.
    pub condition: Option<Condition>,
    /// The instruction.
    pub instruction: Instruction,
}

impl<T: Into<Instruction>> From<T> for NavCommand {
    fn from(instruction: T) -> Self {
        NavCommand::new(instruction.into())
    }
}

impl fmt::Display for NavCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(c) = &self.condition {
            write!(
                f,
                "if (g{} {:?} {}) ",
                c.gprm,
                c.compare,
                operand(c.operand)
            )?;
        }
        match self.instruction {
            Instruction::Set(s) => write!(f, "g{} {:?} {}", s.gprm, s.op, operand(s.operand)),
            Instruction::SelectButton(o) => write!(f, "SelectButton {}", operand(o)),
            Instruction::SetLink { set: s, link } => {
                write!(f, "g{} {:?} {}; {link:?}", s.gprm, s.op, operand(s.operand))
            }
            other => write!(f, "{other:?}"),
        }
    }
}

fn operand(operand: Operand) -> String {
    match operand {
        Operand::Gprm(g) => format!("g{g}"),
        Operand::Constant(c) => c.to_string(),
    }
}

/// Why a command cannot be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum EncodeError {
    /// A register number is not 0 to 15.
    #[error("{command}: there is no register g{gprm}")]
    NoSuchRegister {
        /// The command.
        command: NavCommand,
        /// The register number.
        gprm: u8,
    },
    /// A number is outside the range its field holds.
    #[error("{command}: {what} {value} is not in {min}–{max}")]
    OutOfRange {
        /// The command.
        command: NavCommand,
        /// What the number is.
        what: &'static str,
        /// The number.
        value: u32,
        /// The smallest it may be.
        min: u32,
        /// The largest it may be.
        max: u32,
    },
    /// The instruction's condition compares with a constant, but the instruction only
    /// has room to compare two registers.
    #[error("{command}: this instruction can only compare two registers")]
    ConstantCondition {
        /// The command.
        command: NavCommand,
    },
    /// The instruction has a condition but no room for one.
    #[error("{command}: this instruction cannot have a condition")]
    NoCondition {
        /// The command.
        command: NavCommand,
    },
    /// A swap names a constant instead of a second register.
    #[error("{command}: a swap needs two registers")]
    SwapConstant {
        /// The command.
        command: NavCommand,
    },
    /// The menu kind cannot be reached that way: the title menu is the video
    /// manager's, the others are titlesets'.
    #[error("{command}: no such menu in that domain")]
    WrongMenuKind {
        /// The command.
        command: NavCommand,
    },
}

/// Why 8 bytes are not a command this module models.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("{bytes:02x?} is not a command this program uses")]
pub struct DecodeError {
    /// The bytes.
    pub bytes: [u8; COMMAND_SIZE],
}

impl NavCommand {
    /// The instruction, run always.
    pub fn new(instruction: Instruction) -> Self {
        NavCommand {
            condition: None,
            instruction,
        }
    }

    /// The instruction, run only if `gprm` compares so with `operand`.
    pub fn when(gprm: u8, compare: Compare, operand: Operand, instruction: Instruction) -> Self {
        NavCommand {
            condition: Some(Condition {
                gprm,
                compare,
                operand,
            }),
            instruction,
        }
    }

    /// The command's 8 bytes.
    pub fn encode(&self) -> Result<[u8; COMMAND_SIZE], EncodeError> {
        Encoder {
            command: *self,
            bytes: [0; COMMAND_SIZE],
        }
        .encode()
    }

    /// The command `bytes` encode.
    pub fn decode(bytes: [u8; COMMAND_SIZE]) -> Result<NavCommand, DecodeError> {
        let command = decode(bytes).ok_or(DecodeError { bytes })?;
        // Only the canonical encoding is accepted: no stray bits.
        match command.encode() {
            Ok(again) if again == bytes => Ok(command),
            _ => Err(DecodeError { bytes }),
        }
    }
}

/// Where a command's condition goes, which depends on the instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConditionForm {
    /// Register in byte 3; constant in bytes 4–5 or register in byte 5.
    Version1,
    /// Registers in bytes 6 and 7.
    Version2,
    /// Register in byte 2; constant in bytes 6–7 or register in byte 7.
    Version3,
}

struct Encoder {
    command: NavCommand,
    bytes: [u8; COMMAND_SIZE],
}

impl Encoder {
    fn register(&self, gprm: u8) -> Result<u8, EncodeError> {
        if gprm < GPRMS {
            Ok(gprm)
        } else {
            Err(EncodeError::NoSuchRegister {
                command: self.command,
                gprm,
            })
        }
    }

    fn range(&self, what: &'static str, value: u32, min: u32, max: u32) -> Result<(), EncodeError> {
        if (min..=max).contains(&value) {
            Ok(())
        } else {
            Err(EncodeError::OutOfRange {
                command: self.command,
                what,
                value,
                min,
                max,
            })
        }
    }

    fn put16(&mut self, at: usize, value: u16) {
        self.bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }

    /// Writes an operand whose constant is in bytes `at`–`at + 1` and whose register is
    /// in byte `at + 1`; returns whether it is a constant.
    fn operand(&mut self, operand: Operand, at: usize) -> Result<bool, EncodeError> {
        match operand {
            Operand::Constant(c) => {
                self.put16(at, c);
                Ok(true)
            }
            Operand::Gprm(g) => {
                self.bytes[at + 1] = self.register(g)?;
                Ok(false)
            }
        }
    }

    fn condition(&mut self, form: ConditionForm) -> Result<(), EncodeError> {
        let Some(c) = self.command.condition else {
            return Ok(());
        };
        self.bytes[1] |= c.compare.code() << 4;
        let left = self.register(c.gprm)?;
        match form {
            ConditionForm::Version1 => {
                self.bytes[3] = left;
                if self.operand(c.operand, 4)? {
                    self.bytes[1] |= 0x80;
                }
            }
            ConditionForm::Version2 => {
                let Operand::Gprm(right) = c.operand else {
                    return Err(EncodeError::ConstantCondition {
                        command: self.command,
                    });
                };
                self.bytes[6] = left;
                self.bytes[7] = self.register(right)?;
            }
            ConditionForm::Version3 => {
                self.bytes[2] = left;
                if self.operand(c.operand, 6)? {
                    self.bytes[1] |= 0x80;
                }
            }
        }
        Ok(())
    }

    fn menu(&self, kind: MenuKind, manager: bool) -> Result<u8, EncodeError> {
        if (kind == MenuKind::Title) == manager {
            Ok(kind.code())
        } else {
            Err(EncodeError::WrongMenuKind {
                command: self.command,
            })
        }
    }

    /// Byte 5's target bits, and the bytes each target uses; `call` for `CallSS`.
    fn target(&mut self, target: Target, call: bool) -> Result<(), EncodeError> {
        match target {
            Target::FirstPlay => {}
            Target::ManagerMenu(kind) => self.bytes[5] = 0x40 | self.menu(kind, true)?,
            Target::ManagerPgc(pgc) => {
                self.range("program chain", u32::from(pgc), 1, 0x7fff)?;
                self.bytes[5] = 0xc0;
                self.put16(2, pgc);
            }
            Target::TitlesetMenu {
                titleset,
                title,
                menu,
            } => {
                self.bytes[5] = 0x80 | self.menu(menu, false)?;
                if !call {
                    self.range("titleset", u32::from(titleset), 1, 99)?;
                    self.range("title", u32::from(title), 1, 99)?;
                    self.bytes[4] = titleset;
                    self.bytes[3] = title;
                }
            }
        }
        Ok(())
    }

    fn encode(mut self) -> Result<[u8; COMMAND_SIZE], EncodeError> {
        match self.command.instruction {
            Instruction::Nop | Instruction::Goto(_) | Instruction::Break => {
                self.condition(ConditionForm::Version1)?;
                match self.command.instruction {
                    Instruction::Goto(line) => {
                        self.range("line", u32::from(line), 1, 255)?;
                        self.bytes[1] |= 1;
                        self.bytes[7] = line;
                    }
                    Instruction::Break => self.bytes[1] |= 2,
                    _ => {}
                }
            }
            Instruction::Link(link) => {
                self.bytes[0] = 0x20;
                self.condition(ConditionForm::Version1)?;
                self.link(link)?;
            }
            Instruction::Exit
            | Instruction::JumpTitle(_)
            | Instruction::JumpTitlesetTitle(_)
            | Instruction::JumpTitlesetChapter { .. }
            | Instruction::Jump(_)
            | Instruction::Call { .. } => {
                self.bytes[0] = 0x30;
                self.condition(ConditionForm::Version2)?;
                match self.command.instruction {
                    Instruction::Exit => self.bytes[1] |= 1,
                    Instruction::JumpTitle(title) | Instruction::JumpTitlesetTitle(title) => {
                        self.range("title", u32::from(title), 1, 99)?;
                        self.bytes[1] |= match self.command.instruction {
                            Instruction::JumpTitle(_) => 2,
                            _ => 3,
                        };
                        self.bytes[5] = title;
                    }
                    Instruction::JumpTitlesetChapter { title, chapter } => {
                        self.range("title", u32::from(title), 1, 99)?;
                        self.range("chapter", u32::from(chapter), 1, 999)?;
                        self.bytes[1] |= 5;
                        self.bytes[5] = title;
                        self.put16(2, chapter);
                    }
                    Instruction::Jump(target) => {
                        self.bytes[1] |= 6;
                        self.target(target, false)?;
                    }
                    Instruction::Call {
                        target,
                        resume_cell,
                    } => {
                        self.bytes[1] |= 8;
                        self.target(target.into(), true)?;
                        self.bytes[4] = resume_cell;
                    }
                    _ => unreachable!("only jumps and calls are here"),
                }
            }
            Instruction::SelectButton(button) => {
                self.bytes[0] = 0x46;
                self.condition(ConditionForm::Version2)?;
                let button = match button {
                    Operand::Constant(n) => {
                        self.range("button", u32::from(n), 1, 36)?;
                        Operand::Constant(n << 10)
                    }
                    register => register,
                };
                if self.operand(button, 4)? {
                    self.bytes[0] |= 0x10;
                }
            }
            Instruction::Set(set) => {
                self.set(set)?;
                self.condition(ConditionForm::Version3)?;
            }
            Instruction::SetLink { set, link } => {
                if self.command.condition.is_some() {
                    return Err(EncodeError::NoCondition {
                        command: self.command,
                    });
                }
                self.set(set)?;
                self.link(link)?;
            }
        }
        Ok(self.bytes)
    }

    /// Byte 1's link kind and the link's bytes, 6 and 7.
    fn link(&mut self, link: Link) -> Result<(), EncodeError> {
        match link {
            Link::Pgc(pgc) => {
                self.range("program chain", u32::from(pgc), 1, 0x7fff)?;
                self.bytes[1] |= 4;
                self.put16(6, pgc);
            }
            Link::Program(program) => {
                self.range("program", u32::from(program), 1, 0x7f)?;
                self.bytes[1] |= 6;
                self.bytes[7] = program;
            }
            Link::Cell(cell) => {
                self.range("cell", u32::from(cell), 1, 255)?;
                self.bytes[1] |= 7;
                self.bytes[7] = cell;
            }
            sub => {
                self.bytes[1] |= 1;
                self.bytes[7] = sub.sub_instruction().expect("a sub-instruction");
            }
        }
        Ok(())
    }

    /// The register arithmetic of a type 3 command: bytes 0 and 3 to 5.
    fn set(&mut self, set: Set) -> Result<(), EncodeError> {
        if let (SetOp::Swap, Operand::Constant(_)) = (set.op, set.operand) {
            return Err(EncodeError::SwapConstant {
                command: self.command,
            });
        }
        self.bytes[0] = 0x60 | set_code(set.op);
        self.bytes[3] = self.register(set.gprm)?;
        if self.operand(set.operand, 4)? {
            self.bytes[0] |= 0x10;
        }
        Ok(())
    }
}

const SET_OPS: [SetOp; 10] = [
    SetOp::Mov,
    SetOp::Swap,
    SetOp::Add,
    SetOp::Sub,
    SetOp::Mul,
    SetOp::Div,
    SetOp::Mod,
    SetOp::And,
    SetOp::Or,
    SetOp::Xor,
];

/// The operation's code: 1 `mov`, 2 `swp`, 3 `add` to 7 `mod`, 9 `and` to 11 `xor`.
/// Code 8 (random) is not modelled.
fn set_code(op: SetOp) -> u8 {
    match op {
        SetOp::Mov => 1,
        SetOp::Swap => 2,
        SetOp::Add => 3,
        SetOp::Sub => 4,
        SetOp::Mul => 5,
        SetOp::Div => 6,
        SetOp::Mod => 7,
        SetOp::And => 9,
        SetOp::Or => 10,
        SetOp::Xor => 11,
    }
}

/// Reads the command; the caller checks that it encodes back to the same bytes.
fn decode(b: [u8; COMMAND_SIZE]) -> Option<NavCommand> {
    let be16 = |at: usize| u16::from_be_bytes([b[at], b[at + 1]]);
    let compare = (b[1] >> 4) & 7;
    let constant = b[1] & 0x80 != 0;
    let operand = |constant: bool, at: usize| {
        if constant {
            Operand::Constant(be16(at))
        } else {
            Operand::Gprm(b[at + 1])
        }
    };
    let condition = |form: ConditionForm| -> Option<Option<Condition>> {
        if compare == 0 {
            return Some(None);
        }
        let compare = Compare::from_code(compare)?;
        let (gprm, operand) = match form {
            ConditionForm::Version1 => (b[3], operand(constant, 4)),
            ConditionForm::Version2 => (b[6], Operand::Gprm(b[7])),
            ConditionForm::Version3 => (b[2], operand(constant, 6)),
        };
        Some(Some(Condition {
            gprm,
            compare,
            operand,
        }))
    };
    let menu = |code: u8| MenuKind::from_code(code & 0x0f);
    let target = || -> Option<Target> {
        Some(match b[5] >> 6 {
            0 => Target::FirstPlay,
            1 => Target::ManagerMenu(menu(b[5])?),
            2 => Target::TitlesetMenu {
                titleset: b[4],
                title: b[3],
                menu: menu(b[5])?,
            },
            _ => Target::ManagerPgc(be16(2)),
        })
    };
    let link = || -> Option<Link> {
        Some(match b[1] & 0x0f {
            1 => Link::from_sub_instruction(b[7])?,
            4 => Link::Pgc(be16(6)),
            6 => Link::Program(b[7]),
            7 => Link::Cell(b[7]),
            _ => return None,
        })
    };
    let call_target = || -> Option<CallTarget> {
        Some(match b[5] >> 6 {
            0 => CallTarget::FirstPlay,
            1 => CallTarget::ManagerMenu(menu(b[5])?),
            2 => CallTarget::TitlesetMenu(menu(b[5])?),
            _ => CallTarget::ManagerPgc(be16(2)),
        })
    };

    let (condition, instruction) = match b[0] >> 4 {
        0x0 => (
            condition(ConditionForm::Version1)?,
            match b[1] & 0x0f {
                0 => Instruction::Nop,
                1 => Instruction::Goto(b[7]),
                2 => Instruction::Break,
                _ => return None,
            },
        ),
        0x2 => (
            condition(ConditionForm::Version1)?,
            Instruction::Link(link()?),
        ),
        0x3 => (
            condition(ConditionForm::Version2)?,
            match b[1] & 0x0f {
                1 => Instruction::Exit,
                2 => Instruction::JumpTitle(b[5]),
                3 => Instruction::JumpTitlesetTitle(b[5]),
                5 => Instruction::JumpTitlesetChapter {
                    title: b[5],
                    chapter: be16(2),
                },
                6 => Instruction::Jump(target()?),
                8 => Instruction::Call {
                    target: call_target()?,
                    resume_cell: b[4],
                },
                _ => return None,
            },
        ),
        0x4 | 0x5 if b[0] & 0x0f == 6 => {
            let button = match operand(b[0] & 0x10 != 0, 4) {
                Operand::Constant(n) if n & 0x3ff == 0 => Operand::Constant(n >> 10),
                Operand::Constant(_) => return None,
                register => register,
            };
            (
                condition(ConditionForm::Version2)?,
                Instruction::SelectButton(button),
            )
        }
        0x6 | 0x7 => {
            let op = *SET_OPS.iter().find(|&&op| set_code(op) == b[0] & 0x0f)?;
            let set = Set {
                gprm: b[3],
                op,
                operand: operand(b[0] & 0x10 != 0, 4),
            };
            if b[1] & 0x0f == 0 {
                (condition(ConditionForm::Version3)?, Instruction::Set(set))
            } else if compare == 0 {
                (None, Instruction::SetLink { set, link: link()? })
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(NavCommand {
        condition,
        instruction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(command: impl Into<NavCommand>) -> [u8; 8] {
        command.into().encode().unwrap()
    }

    fn set(gprm: u8, op: SetOp, operand: Operand) -> Set {
        Set { gprm, op, operand }
    }

    /// Encodings as dvdauthor 0.7.2 writes the same commands.
    #[test]
    fn commands_encode_as_dvdauthor_writes_them() {
        assert_eq!(bytes(Link::Pgc(81)), [0x20, 0x04, 0, 0, 0, 0, 0, 0x51]);
        assert_eq!(
            bytes(set(15, SetOp::Mov, Operand::Constant(0x1302))),
            [0x71, 0, 0, 0x0f, 0x13, 0x02, 0, 0]
        );
        assert_eq!(
            bytes(set(14, SetOp::Add, Operand::Gprm(15))),
            [0x63, 0, 0, 0x0e, 0, 0x0f, 0, 0]
        );
        assert_eq!(
            bytes(set(15, SetOp::And, Operand::Constant(0xff))),
            [0x79, 0, 0, 0x0f, 0, 0xff, 0, 0]
        );
        assert_eq!(
            bytes(set(14, SetOp::Mov, Operand::Gprm(15))),
            [0x61, 0, 0, 0x0e, 0, 0x0f, 0, 0]
        );
        assert_eq!(
            bytes(NavCommand::when(
                15,
                Compare::Eq,
                Operand::Constant(0x8101),
                set(15, SetOp::Mov, Operand::Constant(0x8102)).into()
            )),
            [0x71, 0xa0, 0x0f, 0x0f, 0x81, 0x02, 0x81, 0x01]
        );
        assert_eq!(
            bytes(NavCommand::when(
                14,
                Compare::Eq,
                Operand::Constant(0x7b00),
                Instruction::Link(Link::Pgc(81))
            )),
            [0x20, 0xa4, 0, 0x0e, 0x7b, 0, 0, 0x51]
        );
        assert_eq!(
            bytes(NavCommand::when(
                14,
                Compare::Eq,
                Operand::Gprm(13),
                Instruction::JumpTitlesetTitle(1)
            )),
            [0x30, 0x23, 0, 0, 0, 0x01, 0x0e, 0x0d]
        );
        assert_eq!(
            bytes(NavCommand::when(
                14,
                Compare::Eq,
                Operand::Gprm(13),
                Instruction::Jump(Target::TitlesetMenu {
                    titleset: 1,
                    title: 1,
                    menu: MenuKind::Chapter
                })
            )),
            [0x30, 0x26, 0, 0x01, 0x01, 0x87, 0x0e, 0x0d]
        );
        assert_eq!(
            bytes(Instruction::Jump(Target::ManagerMenu(MenuKind::Title))),
            [0x30, 0x06, 0, 0, 0, 0x42, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::Call {
                target: CallTarget::TitlesetMenu(MenuKind::Root),
                resume_cell: 1
            }),
            [0x30, 0x08, 0, 0, 0x01, 0x83, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::SelectButton(Operand::Constant(2))),
            [0x56, 0, 0, 0, 0x08, 0, 0, 0]
        );
        assert_eq!(bytes(Instruction::Exit), [0x30, 0x01, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn the_other_forms_encode_where_the_vm_reads_them() {
        assert_eq!(bytes(Instruction::Nop), [0; 8]);
        assert_eq!(bytes(Instruction::Goto(3)), [0, 0x01, 0, 0, 0, 0, 0, 3]);
        assert_eq!(bytes(Instruction::Break), [0, 0x02, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            bytes(NavCommand::when(
                4,
                Compare::Lt,
                Operand::Gprm(5),
                Instruction::Goto(9)
            )),
            [0, 0x71, 0, 0x04, 0, 0x05, 0, 9]
        );
        assert_eq!(bytes(Link::Cell(2)), [0x20, 0x07, 0, 0, 0, 0, 0, 2]);
        assert_eq!(bytes(Link::Program(3)), [0x20, 0x06, 0, 0, 0, 0, 0, 3]);
        assert_eq!(bytes(Link::TailPgc), [0x20, 0x01, 0, 0, 0, 0, 0, 13]);
        assert_eq!(bytes(Link::Resume), [0x20, 0x01, 0, 0, 0, 0, 0, 16]);
        assert_eq!(
            bytes(Instruction::JumpTitle(7)),
            [0x30, 0x02, 0, 0, 0, 7, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::Jump(Target::FirstPlay)),
            [0x30, 0x06, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::Jump(Target::ManagerPgc(300))),
            [0x30, 0x06, 0x01, 0x2c, 0, 0xc0, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::Jump(Target::TitlesetMenu {
                titleset: 12,
                title: 1,
                menu: MenuKind::Root
            })),
            [0x30, 0x06, 0, 0x01, 0x0c, 0x83, 0, 0]
        );
        assert_eq!(
            bytes(Instruction::SelectButton(Operand::Gprm(3))),
            [0x46, 0, 0, 0, 0, 0x03, 0, 0]
        );
        assert_eq!(
            bytes(NavCommand::when(
                2,
                Compare::AnyBits,
                Operand::Constant(0x0010),
                set(7, SetOp::Xor, Operand::Gprm(1)).into()
            )),
            [0x6b, 0x90, 0x02, 0x07, 0, 0x01, 0x00, 0x10]
        );
    }

    #[test]
    fn set_and_link_is_one_command() {
        let set_link = |set, link| Instruction::SetLink { set, link };
        let cases = [
            (
                set_link(
                    set(0, SetOp::Mov, Operand::Constant(0x1234)),
                    Link::Pgc(300),
                ),
                [0x71, 0x04, 0, 0, 0x12, 0x34, 0x01, 0x2c],
            ),
            (
                set_link(set(3, SetOp::Add, Operand::Gprm(1)), Link::TailPgc),
                [0x63, 0x01, 0, 0x03, 0, 0x01, 0, 13],
            ),
            (
                set_link(set(2, SetOp::Mov, Operand::Constant(1)), Link::Cell(4)),
                [0x71, 0x07, 0, 0x02, 0, 0x01, 0, 4],
            ),
        ];
        for (instruction, encoded) in cases {
            assert_eq!(bytes(instruction), encoded);
            assert_eq!(NavCommand::decode(encoded), Ok(instruction.into()));
        }
        assert!(matches!(
            NavCommand::when(
                0,
                Compare::Eq,
                Operand::Gprm(1),
                set_link(set(0, SetOp::Mov, Operand::Constant(1)), Link::Pgc(1))
            )
            .encode(),
            Err(EncodeError::NoCondition { .. })
        ));
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let refused = |c: NavCommand| c.encode().unwrap_err();
        assert!(matches!(
            refused(Link::Pgc(0).into()),
            EncodeError::OutOfRange { .. }
        ));
        assert!(matches!(
            refused(Link::Pgc(0x8000).into()),
            EncodeError::OutOfRange { .. }
        ));
        assert!(matches!(
            refused(Instruction::SelectButton(Operand::Constant(37)).into()),
            EncodeError::OutOfRange { .. }
        ));
        assert!(matches!(
            refused(set(16, SetOp::Mov, Operand::Constant(0)).into()),
            EncodeError::NoSuchRegister { gprm: 16, .. }
        ));
        assert!(matches!(
            refused(NavCommand::when(
                0,
                Compare::Eq,
                Operand::Constant(1),
                Instruction::Exit
            )),
            EncodeError::ConstantCondition { .. }
        ));
        assert!(matches!(
            refused(Instruction::Jump(Target::ManagerMenu(MenuKind::Root)).into()),
            EncodeError::WrongMenuKind { .. }
        ));
        assert!(matches!(
            refused(
                Instruction::Jump(Target::TitlesetMenu {
                    titleset: 1,
                    title: 1,
                    menu: MenuKind::Title
                })
                .into()
            ),
            EncodeError::WrongMenuKind { .. }
        ));
    }

    #[test]
    fn bytes_outside_the_model_are_refused() {
        for bytes in [
            // Swap with a constant, random.
            [0x72, 0, 0, 0x01, 0, 0x02, 0, 0],
            [0x78, 0, 0, 0x01, 0, 0x02, 0, 0],
            // A system register as an operand.
            [0x61, 0, 0, 0x01, 0, 0x88, 0, 0],
            // Set-and-link with a condition, or a jump.
            [0x71, 0x14, 0, 0x01, 0, 0x02, 0, 0x05],
            [0x71, 0x05, 0, 0x01, 0, 0x02, 0, 0x05],
            // A stray bit.
            [0x20, 0x04, 0, 0, 0, 0x01, 0, 0x05],
            // Types 4 to 7.
            [0x80, 0, 0, 0, 0, 0, 0, 0],
        ] {
            assert_eq!(NavCommand::decode(bytes), Err(DecodeError { bytes }));
        }
    }

    #[test]
    fn conditions_compare_as_the_vm_does() {
        let mut gprms = [0u16; 16];
        gprms[1] = 6;
        gprms[2] = 4;
        let holds = |compare, operand| {
            Condition {
                gprm: 1,
                compare,
                operand,
            }
            .holds(&gprms)
        };
        assert!(holds(Compare::AnyBits, Operand::Gprm(2)));
        assert!(!holds(Compare::AnyBits, Operand::Constant(1)));
        assert!(holds(Compare::Gt, Operand::Gprm(2)));
        assert!(holds(Compare::Ge, Operand::Constant(6)));
        assert!(!holds(Compare::Lt, Operand::Constant(6)));
        assert!(holds(Compare::Le, Operand::Constant(6)));
        assert!(holds(Compare::Ne, Operand::Constant(5)));
        assert!(holds(Compare::Eq, Operand::Constant(6)));
    }
}
