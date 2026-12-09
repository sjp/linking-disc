//! The dvdauthor control file of a compiled disc.
//!
//! [`dvdauthor_xml`] writes the whole disc as one control file, with jumppad turned on
//! so that a button can jump to a menu of another titleset:
//!
//! - the video manager has the first-play commands and one menu, the title menu
//!   (`entry="title"`), which runs the Title key's command;
//! - each titleset's menu domain has one program chain per menu, in menu order,
//!   so that menu `m` of the program is `menu m` in dvdauthor's command language, then
//!   the root menu (`entry="root"`), which runs the Menu key's command;
//! - each titleset has one title, because dvdauthor refuses a titleset without one. It
//!   plays the still of the titleset's first menu once and calls the root menu. No
//!   command leads to it.
//!
//! A still menu selects its default button (`button = n × 1024`), runs its pre
//! commands, shows its VOB until a button is activated (`pause="inf"`), and runs its
//! post commands if it ever ends; a menu of commands only has its pre commands and no
//! VOB. Each button runs its commands. Register sets are written as assignments
//! (`g3 |= 4;`) and compare-and-skip blocks as `if (g3 eq 4) { … }`. dvdauthor turns a
//! jump to a menu of the same titleset into one `LinkPGCN` and any other jump into a
//! pass through its jumppad.
//!
//! The VOBs are named by [`menu_vob_file`] and [`title_vob_file`], relative to the directory
//! dvdauthor runs in. Elements and attributes are always written in the same order and
//! with the same spacing, so the same program always gives the same file.

use std::fmt::Write as _;

use ld_compile::{Command, CompiledDisc, MenuRef, Operand, Set, SetOp};
use ld_ir::Comparison;
use thiserror::Error;

/// A program the dvdauthor backend cannot express.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Unsupported {
    /// The Title key does nothing. dvdauthor's jumppad needs the title menu, which is
    /// what the Title key plays, so the key always does something.
    #[error("the Title key must have a command")]
    NoTitleKey,
    /// The Menu key does nothing. Every titleset has a root menu, which is what the
    /// Menu key plays, so the key always does something.
    #[error("the Menu key must have a command")]
    NoMenuKey,
    /// The Return key has a command. On a DVD it resumes a title; it cannot run one.
    #[error("the Return key cannot have a command")]
    ReturnKey,
    /// The disc has no titleset.
    #[error("the program has no titleset")]
    NoTitleset,
    /// A register swap, which dvdauthor's language cannot write.
    #[error("dvdauthor cannot swap two registers")]
    Swap,
}

/// The directory, relative to the one dvdauthor runs in, that holds the VOBs.
pub(crate) const VOB_DIR: &str = "vob";

/// The VOB of menu `at`, relative to the directory dvdauthor runs in.
pub fn menu_vob_file(at: MenuRef) -> String {
    format!("{VOB_DIR}/ts{:02}-menu{:03}.mpg", at.titleset, at.menu)
}

/// The VOB of the title of `titleset`, relative to the directory dvdauthor runs in.
pub fn title_vob_file(titleset: u32) -> String {
    format!("{VOB_DIR}/ts{titleset:02}-title.mpg")
}

/// The dvdauthor control file of `program`.
pub fn dvdauthor_xml(program: &CompiledDisc) -> Result<String, Unsupported> {
    let title_key = program.remote.title.ok_or(Unsupported::NoTitleKey)?;
    let menu_key = program.remote.menu.ok_or(Unsupported::NoMenuKey)?;
    if program.remote.r#return.is_some() {
        return Err(Unsupported::ReturnKey);
    }
    if program.titlesets.is_empty() {
        return Err(Unsupported::NoTitleset);
    }
    let video = format!(
        "<video format=\"{}\" aspect=\"4:3\" />",
        program.standard.name()
    );

    let mut xml = String::new();
    let mut line = |indent: usize, text: &str| {
        let _ = writeln!(xml, "{:indent$}{text}", "", indent = indent * 2);
    };
    line(0, "<dvdauthor jumppad=\"yes\">");
    line(1, "<vmgm>");
    line(
        2,
        &format!("<fpc>{}</fpc>", commands(&program.first_play, None)?),
    );
    line(2, "<menus>");
    line(3, &video);
    line(3, "<pgc entry=\"title\">");
    line(4, &format!("<pre>{}</pre>", commands(&[title_key], None)?));
    line(3, "</pgc>");
    line(2, "</menus>");
    line(1, "</vmgm>");

    for (titleset, t) in program.titlesets.iter().zip(1u32..) {
        let here = Some(t);
        line(1, "<titleset>");
        line(2, "<menus>");
        line(3, &video);
        for (menu, m) in titleset.menus.iter().zip(1u32..) {
            let at = MenuRef {
                titleset: t,
                menu: m,
            };
            line(3, "<pgc>");
            let mut pre = Vec::new();
            if !menu.buttons.is_empty() {
                pre.push(format!(
                    "button = {};",
                    u64::from(menu.default_button) * 1024
                ));
            }
            if !menu.pre.is_empty() {
                pre.push(commands(&menu.pre, here)?);
            }
            if !pre.is_empty() {
                line(4, &format!("<pre>{}</pre>", pre.join(" ")));
            }
            if menu.still.is_some() {
                line(
                    4,
                    &format!("<vob file=\"{}\" pause=\"inf\" />", menu_vob_file(at)),
                );
            }
            for b in &menu.buttons {
                line(
                    4,
                    &format!(
                        "<button name=\"{}\">{}</button>",
                        b.number,
                        commands(&b.commands(), here)?
                    ),
                );
            }
            if !menu.post.is_empty() {
                line(4, &format!("<post>{}</post>", commands(&menu.post, here)?));
            }
            line(3, "</pgc>");
        }
        line(3, "<pgc entry=\"root\">");
        line(4, &format!("<pre>{}</pre>", commands(&[menu_key], here)?));
        line(3, "</pgc>");
        line(2, "</menus>");
        line(2, "<titles>");
        line(3, &video);
        line(3, "<pgc>");
        line(4, &format!("<vob file=\"{}\" />", title_vob_file(t)));
        line(4, "<post>call menu entry root;</post>");
        line(3, "</pgc>");
        line(2, "</titles>");
        line(1, "</titleset>");
    }
    line(0, "</dvdauthor>");
    Ok(xml)
}

/// `commands` in dvdauthor's language, separated by spaces, as run in the menu domain
/// of titleset `from`, or in the video manager when `from` is `None`. A block of
/// commands under a test becomes an `if` with the block in braces.
fn commands(commands: &[Command], from: Option<u32>) -> Result<String, Unsupported> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < commands.len() {
        match commands[i] {
            Command::JumpMenu(to) if Some(to.titleset) == from => {
                out.push(format!("jump menu {};", to.menu));
            }
            Command::JumpMenu(to) => {
                out.push(format!("jump titleset {} menu {};", to.titleset, to.menu));
            }
            Command::Set(set) => out.push(set_text(set)?),
            Command::If { test, then } => {
                let end = (i + 1 + usize::from(then)).min(commands.len());
                let body = self::commands(&commands[i + 1..end], from)?;
                let compare = match test.compare {
                    Comparison::Eq => "eq",
                    Comparison::Ne => "ne",
                    Comparison::Lt => "lt",
                    Comparison::Le => "le",
                    Comparison::Gt => "gt",
                    Comparison::Ge => "ge",
                };
                out.push(format!(
                    "if (g{} {compare} {}) {{ {body} }}",
                    test.gprm, test.value
                ));
                i = end;
                continue;
            }
        }
        i += 1;
    }
    Ok(out.join(" "))
}

/// A register set in dvdauthor's language.
fn set_text(set: Set) -> Result<String, Unsupported> {
    let op = match set.op {
        SetOp::Mov => "=",
        SetOp::Add => "+=",
        SetOp::Sub => "-=",
        SetOp::Mul => "*=",
        SetOp::Div => "/=",
        SetOp::Mod => "%=",
        SetOp::And => "&amp;=",
        SetOp::Or => "|=",
        SetOp::Xor => "^=",
        SetOp::Swap => return Err(Unsupported::Swap),
    };
    let operand = match set.operand {
        Operand::Gprm(g) => format!("g{g}"),
        Operand::Constant(c) => c.to_string(),
    };
    Ok(format!("g{} {op} {operand};", set.gprm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumps_within_a_titleset_name_only_the_menu() {
        let to = Command::JumpMenu(MenuRef {
            titleset: 2,
            menu: 7,
        });
        assert_eq!(commands(&[to], Some(2)).unwrap(), "jump menu 7;");
        assert_eq!(commands(&[to], Some(1)).unwrap(), "jump titleset 2 menu 7;");
        assert_eq!(commands(&[to], None).unwrap(), "jump titleset 2 menu 7;");
    }

    #[test]
    fn vob_names_sort_in_menu_order() {
        let a = menu_vob_file(MenuRef {
            titleset: 1,
            menu: 9,
        });
        let b = menu_vob_file(MenuRef {
            titleset: 1,
            menu: 10,
        });
        assert_eq!(a, "vob/ts01-menu009.mpg");
        assert!(a < b);
        assert_eq!(title_vob_file(3), "vob/ts03-title.mpg");
    }
}
