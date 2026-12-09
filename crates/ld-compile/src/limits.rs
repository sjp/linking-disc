//! The DVD limits the menu program must stay within, and how its navigation commands
//! are counted against them.
//!
//! See `docs/dvd-limits.md` for where each number comes from.

use crate::program::{Command, Menu};
use crate::registers::Gprms;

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
    /// The most scene menus in the menu domain of one titleset.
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
    /// but the menus are spread over titlesets of at most 256 menus each, so that each
    /// titleset's IFO stays the size of a commercial disc's; 99 titlesets of 256 hold
    /// 25,344 menus. The writer keeps no register for itself.
    pub const NATIVE: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 256,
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

/// The number of VM instructions `command` takes, as `authoring` lays it out, in a
/// program chain of the menu domain of `titleset`, or of the first-play chain when
/// `titleset` is `None`.
///
/// A jump to a menu of the same titleset is one `LinkPGCN`. Any other jump to a menu
/// goes through the video manager, because the VM cannot jump from one titleset's menus
/// straight to another's, nor from outside a titleset to any of its menus but the
/// entry ones. With dvdauthor's jumppad that is one register set for the target, one
/// for the chapter, and one `JumpSS`. The native writer sets `g0` to the target and
/// links to its titleset's dispatcher in one instruction, or, from first play, sets
/// `g0` and jumps to the target titleset's dispatcher.
pub(crate) fn instructions(
    command: &Command,
    titleset: Option<u32>,
    authoring: Authoring,
) -> usize {
    match (command, authoring) {
        (Command::JumpMenu(to), _) if Some(to.titleset) == titleset => 1,
        (Command::JumpMenu(_), Authoring::Dvdauthor) => 3,
        (Command::JumpMenu(_), Authoring::Native) if titleset.is_some() => 1,
        (Command::JumpMenu(_), Authoring::Native) => 2,
    }
}

/// The number of navigation commands the program chain of `menu`, in `titleset`, holds
/// once authored by `authoring`.
///
/// dvdauthor writes the pre commands and one more to select the default button; a
/// jump table into the button commands that do not fit in one instruction (two
/// instructions, plus one per button), which follow the post commands (or a single
/// exit if there are none). The native writer writes the selection of the default
/// button, the pre commands and the post commands: every button command is one
/// instruction, in the NAV pack.
pub(crate) fn menu_commands(menu: &Menu, titleset: u32, authoring: Authoring) -> usize {
    let count = |commands: &[Command]| -> usize {
        commands
            .iter()
            .map(|c| instructions(c, Some(titleset), authoring))
            .sum()
    };
    match authoring {
        Authoring::Dvdauthor => {
            let spilled: usize = menu
                .buttons
                .iter()
                .map(|b| instructions(&b.command, Some(titleset), authoring))
                .filter(|&n| n > 1)
                .sum();
            1 + count(&menu.pre) + 2 + menu.buttons.len() + count(&menu.post).max(1) + spilled
        }
        Authoring::Native => 1 + count(&menu.pre) + count(&menu.post),
    }
}
