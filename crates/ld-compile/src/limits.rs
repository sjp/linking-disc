//! The DVD limits the menu program must stay within, and how its navigation commands
//! are counted against them.
//!
//! See `docs/dvd-limits.md` for where each number comes from.

use crate::program::{Command, Menu};
use crate::registers::Gprms;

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
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DVDAUTHOR
    }
}

/// The number of VM instructions `command` takes in a program chain of the menu domain
/// of `titleset`, or of the first-play chain when `titleset` is `None`.
///
/// A jump to a menu of the same titleset is one `LinkPGCN`. Any other jump to a menu
/// goes through the video manager, because the VM cannot jump from one titleset's menus
/// straight to another's, nor from outside a titleset to any of its menus but the
/// entry ones: one register set for the target, one for the chapter, and one `JumpSS`.
pub(crate) fn instructions(command: &Command, titleset: Option<u32>) -> usize {
    match command {
        Command::JumpMenu(to) if Some(to.titleset) == titleset => 1,
        Command::JumpMenu(_) => 3,
    }
}

/// The number of navigation commands the program chain of `menu`, in `titleset`, holds
/// once authored: the pre commands and one more to select the default button; a jump
/// table into the button commands that do not fit in one instruction (two
/// instructions, plus one per button), which follow the post commands (or a single
/// exit if there are none).
pub(crate) fn menu_commands(menu: &Menu, titleset: u32) -> usize {
    let count = |commands: &[Command]| -> usize {
        commands
            .iter()
            .map(|c| instructions(c, Some(titleset)))
            .sum()
    };
    let spilled: usize = menu
        .buttons
        .iter()
        .map(|b| instructions(&b.command, Some(titleset)))
        .filter(|&n| n > 1)
        .sum();
    1 + count(&menu.pre) + 2 + menu.buttons.len() + count(&menu.post).max(1) + spilled
}
