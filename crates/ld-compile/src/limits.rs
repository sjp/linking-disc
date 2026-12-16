//! The DVD limits the menu program must stay within, and how its navigation commands
//! are counted against them.
//!
//! See `docs/dvd-limits.md` for where each number comes from.

use crate::lower::{lower, native_menu};
use crate::nav::{Instruction, Link, NavCommand, Target};
use ld_ir::Comparison;

use crate::program::{Command, Menu, MenuRef, Test};
use crate::registers::{Gprms, Operand, ProgramRegister, Set, SetOp};

/// The authoring backend a disc is compiled for, which decides how its navigation
/// commands are laid out and so how many each program chain holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Authoring {
    /// dvdauthor, without its jumppad: jumps between titlesets go through dispatchers
    /// of the backend's own, as the native writer's do.
    Dvdauthor,
    /// The native writer (`ld_dvd::native_layout`), with a dispatcher on the program's
    /// own registers.
    Native,
}

/// The limits a compiled disc must stay within.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Limits {
    /// The most buttons on one menu.
    pub buttons_per_menu: usize,
    /// The most navigation commands (pre, post and cell together) in one program chain.
    pub commands_per_pgc: usize,
    /// The most menus of the program in the menu domain of one titleset.
    pub menus_per_titleset: usize,
    /// The most titlesets on the disc.
    pub titlesets: usize,
    /// The general parameter registers the backend keeps for itself, which the program
    /// and the game state must leave alone.
    pub reserved_gprms: Gprms,
    /// How the backend lays out navigation commands.
    pub authoring: Authoring,
    /// The most bytes of a titleset's menu VOBs, which are one file.
    pub menu_vob_bytes: u64,
}

impl Limits {
    /// The limits of a disc authored with dvdauthor, which are tighter than the
    /// DVD-Video ones in menus per titleset: dvdauthor's `jump menu N` stops at 99, and
    /// a titleset's way out to the video manager's dispatcher follows its menus. They
    /// keep `g15` ([`SPILL`]) for the buttons of more than one instruction.
    pub const DVDAUTHOR: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 98,
        titlesets: 99,
        reserved_gprms: Gprms::range(SPILL, SPILL),
        authoring: Authoring::Dvdauthor,
        menu_vob_bytes: MENU_VOB_BYTES,
    };

    /// The limits of the native writer. A menu domain may hold 32,767 program chains,
    /// but the menus are spread over titlesets of at most 1,024 menus each, so that
    /// each titleset's IFO stays well under libdvdread's warning at 10,000 chains while
    /// a scene's menus, which stay together, may number several hundred; 99 titlesets
    /// of 1,024 hold 101,376 menus. The writer keeps no register for itself.
    pub const NATIVE: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 1024,
        titlesets: 99,
        reserved_gprms: Gprms::NONE,
        authoring: Authoring::Native,
        menu_vob_bytes: MENU_VOB_BYTES,
    };
}

/// The most bytes of a titleset's menu VOBs: one file, `VTS_nn_0.VOB`, of at most
/// 1 GiB.
pub const MENU_VOB_BYTES: u64 = 1 << 30;

/// The most bytes a still menu's VOB takes: its I-frame fits the decoder's video
/// buffer (224 KiB), with room for its NAV pack, subpicture and silent sound.
pub const STILL_MENU_BYTES: u64 = 256 * 1024;

/// The bytes a clip may take per millisecond of play at most: the program stream's
/// rate, 10.08 Mbit/s, which no VOB exceeds.
pub const CLIP_BYTES_PER_MILLI: u64 = 1260;

/// Clips longer than this, in milliseconds, have a button that skips them.
pub const SKIP_AFTER_MILLIS: u32 = 10_000;

/// The most bytes a clip's VOB can take: its length at the program stream's rate, and
/// a second more for the start delay and the last VOBU's padding.
pub fn clip_bytes(clip: &ld_ir::Clip) -> u64 {
    (u64::from(clip.millis) + 1000) * CLIP_BYTES_PER_MILLI
}

/// The most bytes the VOBs of `menu` can take in its titleset's menu VOBs: its clips,
/// or its still, or nothing for a chain of commands only.
pub fn menu_bytes(menu: &Menu) -> u64 {
    if !menu.clips.is_empty() {
        menu.clips.iter().map(clip_bytes).sum()
    } else if menu.still.is_some() {
        STILL_MENU_BYTES
    } else {
        0
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DVDAUTHOR
    }
}

/// The register a dvdauthor button of more than one instruction sets to its number
/// before it links to its own menu, whose pre commands then run its commands
/// ([`dvdauthor_pre`]).
pub const SPILL: u8 = 15;

/// The pre commands of `menu`, menu `at`, as the dvdauthor backend writes them, and the
/// numbers of the buttons whose commands they hold. dvdauthor runs with all 16
/// registers, and then takes only buttons of one instruction. Each button whose
/// commands take more sets [`SPILL`] to its number and links to its own menu (one
/// set-and-link); the menu's pre commands start, for each such button, with a test of
/// `SPILL` for its number, under which `SPILL` is set back to 0 and the button's
/// commands run (they end with a jump). The menu's own pre commands follow.
pub fn dvdauthor_pre(menu: &Menu, at: MenuRef) -> (Vec<u32>, Vec<Command>) {
    let here = Some(at.titleset);
    let mut numbers = Vec::new();
    let mut pre = Vec::new();
    for b in &menu.buttons {
        let commands = b.commands();
        if instructions(&commands, here) <= 1 {
            continue;
        }
        numbers.push(b.number);
        let then = u16::try_from(commands.len() + 1).expect("a button has few commands");
        pre.push(Command::If {
            test: Test {
                gprm: SPILL,
                compare: Comparison::Eq,
                value: u16::try_from(b.number).expect("at most 36 buttons"),
            },
            then,
        });
        pre.push(Command::Set(Set {
            gprm: SPILL,
            op: SetOp::Mov,
            operand: Operand::Constant(0),
        }));
        pre.extend(commands);
    }
    pre.extend(menu.pre.iter().copied());
    (numbers, pre)
}

/// Stands for the instructions a jump to `to` takes, as `authoring` lays it out, in
/// a program chain of the menu domain of `titleset`, or of the first-play chain or the
/// video manager's menus when `titleset` is `None`: only their number and kind are
/// right.
///
/// A jump to a menu of the same titleset is one `LinkPGCN`. Any other jump to a menu
/// goes through the video manager, because the VM cannot jump from one titleset's menus
/// straight to another's, nor from outside a titleset to any of its menus but the
/// entry ones. Both backends set `g1` to the target and link to the titleset's way out
/// to the video manager's dispatcher in one instruction, or, from first play, set `g1`
/// and jump to the target titleset's dispatcher.
fn jump(to: MenuRef, titleset: Option<u32>) -> Vec<NavCommand> {
    let set = Set {
        gprm: ProgramRegister::Scratch.gprm(),
        op: SetOp::Mov,
        operand: Operand::Constant(0),
    };
    let jump_ss = Instruction::Jump(Target::FirstPlay).into();
    if Some(to.titleset) == titleset {
        return vec![Link::Pgc(1).into()];
    }
    match titleset {
        Some(_) => vec![
            Instruction::SetLink {
                set,
                link: Link::Pgc(1),
            }
            .into(),
        ],
        None => vec![set.into(), jump_ss],
    }
}

/// The number of VM instructions `commands` take, as both backends lay them out, in a
/// program chain of the menu domain of `titleset`, or of the first-play chain when
/// `titleset` is `None`: see [`lower`].
pub(crate) fn instructions(commands: &[Command], titleset: Option<u32>) -> usize {
    lower(commands, 1, &mut |to| jump(to, titleset)).len()
}

/// The number of navigation commands the program chain of `menu` holds once authored
/// by `authoring`, when it is menu `at`.
///
/// dvdauthor writes the selection of the default button (for a menu with buttons),
/// the pre commands of [`dvdauthor_pre`], which hold the commands of each button of
/// more than one instruction, and the post commands, or an exit if there are none.
/// The native writer's layout is [`native_menu`]'s.
pub(crate) fn menu_commands(menu: &Menu, at: MenuRef, authoring: Authoring) -> usize {
    let here = Some(at.titleset);
    match authoring {
        Authoring::Dvdauthor => {
            let count = |commands: &[Command]| instructions(commands, here);
            let (_, pre) = dvdauthor_pre(menu, at);
            usize::from(!menu.buttons.is_empty()) + count(&pre) + count(&menu.post).max(1)
        }
        Authoring::Native => native_menu(menu, &mut |to| jump(to, here)).len(),
    }
}
