//! The DVD limits the menu program must stay within, and how its navigation commands
//! are counted against them.
//!
//! See `docs/dvd-limits.md` for where each number comes from.

use crate::lower::{lower, native_menu};
use crate::nav::{Instruction, Link, NavCommand, Target};
use crate::program::{Command, Menu, MenuRef};
use crate::registers::{Gprms, Operand, ProgramRegister, Set, SetOp};

/// The authoring backend a disc is compiled for, which decides how its navigation
/// commands are laid out and so how many each program chain holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Authoring {
    /// dvdauthor, with its jumppad.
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
}

impl Limits {
    /// The limits of a disc authored with dvdauthor (with its jumppad), which are
    /// tighter than the DVD-Video ones in menus per titleset and in titlesets, and
    /// which keep `g13`–`g15` for the jumppad.
    pub const DVDAUTHOR: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 98,
        titlesets: 39,
        reserved_gprms: Gprms::range(13, 15),
        authoring: Authoring::Dvdauthor,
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
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DVDAUTHOR
    }
}

/// Stands for the instructions a jump to `to` takes, as `authoring` lays it out, in
/// a program chain of the menu domain of `titleset`, or of the first-play chain or the
/// video manager's menus when `titleset` is `None`: only their number and kind are
/// right.
///
/// A jump to a menu of the same titleset is one `LinkPGCN`. Any other jump to a menu
/// goes through the video manager, because the VM cannot jump from one titleset's menus
/// straight to another's, nor from outside a titleset to any of its menus but the
/// entry ones. With dvdauthor's jumppad that is one register set for the target, one
/// for the chapter, and one `JumpSS`. The native writer sets `g1` to the target and
/// links to its titleset's dispatcher in one instruction, or, from first play, sets
/// `g1` and jumps to the target titleset's dispatcher.
fn jump(to: MenuRef, titleset: Option<u32>, authoring: Authoring) -> Vec<NavCommand> {
    let set = Set {
        gprm: ProgramRegister::Scratch.gprm(),
        op: SetOp::Mov,
        operand: Operand::Constant(0),
    };
    let jump_ss = Instruction::Jump(Target::FirstPlay).into();
    if Some(to.titleset) == titleset {
        return vec![Link::Pgc(1).into()];
    }
    match (authoring, titleset) {
        (Authoring::Dvdauthor, _) => vec![set.into(), set.into(), jump_ss],
        (Authoring::Native, Some(_)) => vec![
            Instruction::SetLink {
                set,
                link: Link::Pgc(1),
            }
            .into(),
        ],
        (Authoring::Native, None) => vec![set.into(), jump_ss],
    }
}

/// The number of VM instructions `commands` take, as `authoring` lays them out, in a
/// program chain of the menu domain of `titleset`, or of the first-play chain when
/// `titleset` is `None`: see [`lower`].
pub(crate) fn instructions(
    commands: &[Command],
    titleset: Option<u32>,
    authoring: Authoring,
) -> usize {
    lower(commands, 1, &mut |to| jump(to, titleset, authoring)).len()
}

/// The number of navigation commands the program chain of `menu` holds once authored
/// by `authoring`, when it is menu `at` and its titleset has `menus` menus.
///
/// dvdauthor writes the selection of the default button (for a menu with buttons),
/// the pre commands and the post commands, or an exit if there are none. A button
/// command of more than one instruction goes into the chain: before the post commands
/// a jump table of two instructions and one per such button, and after them the
/// commands themselves. With jumppad, dvdauthor also puts its dispatcher at the start
/// of the first menu of every titleset: two instructions, one per program chain of
/// the menu domain (the menus and the root menu) and two more, and four for the one
/// title of one chapter. The native writer's layout is [`native_menu`]'s.
pub(crate) fn menu_commands(menu: &Menu, at: MenuRef, menus: usize, authoring: Authoring) -> usize {
    let here = Some(at.titleset);
    match authoring {
        Authoring::Dvdauthor => {
            let count = |commands: &[Command]| instructions(commands, here, authoring);
            let spilled: Vec<usize> = menu
                .buttons
                .iter()
                .map(|b| count(&b.commands()))
                .filter(|&n| n > 1)
                .collect();
            let table = if spilled.is_empty() {
                0
            } else {
                2 + spilled.len() + spilled.iter().sum::<usize>()
            };
            let jumppad = if at.menu == 1 { menus + 1 + 8 } else { 0 };
            jumppad
                + usize::from(!menu.buttons.is_empty())
                + count(&menu.pre)
                + table
                + count(&menu.post).max(1)
        }
        Authoring::Native => native_menu(menu, &mut |to| jump(to, here, authoring)).len(),
    }
}
