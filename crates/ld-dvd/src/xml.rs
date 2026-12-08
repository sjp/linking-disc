//! The dvdauthor control file of a compiled disc.
//!
//! [`dvdauthor_xml`] writes the whole disc as one control file, with jumppad turned on
//! so that a button can jump to a menu of another titleset:
//!
//! - the video manager has the first-play commands and one menu, the title menu
//!   (`entry="title"`), which runs the Title key's command;
//! - each titleset's menu domain has one program chain per scene menu, in menu order,
//!   so that menu `m` of the program is `menu m` in dvdauthor's command language, then
//!   the root menu (`entry="root"`), which runs the Menu key's command;
//! - each titleset has one title, because dvdauthor refuses a titleset without one. It
//!   plays the still of the titleset's first menu once and calls the root menu. No
//!   command leads to it.
//!
//! A scene menu selects its default button (`button = n × 1024`), runs its pre
//! commands, shows its VOB until a button is activated (`pause="inf"`), and runs its
//! post commands if it ever ends. Each button runs its command. dvdauthor turns a jump
//! to a menu of the same titleset into one `LinkPGCN` and any other jump into a pass
//! through its jumppad.
//!
//! The VOBs are named by [`menu_vob_file`] and [`title_vob_file`], relative to the directory
//! dvdauthor runs in. Elements and attributes are always written in the same order and
//! with the same spacing, so the same program always gives the same file.

use std::fmt::Write as _;

use ld_compile::{Command, CompiledDisc, MenuRef};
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
        &format!("<fpc>{}</fpc>", commands(&program.first_play, None)),
    );
    line(2, "<menus>");
    line(3, &video);
    line(3, "<pgc entry=\"title\">");
    line(4, &format!("<pre>{}</pre>", command(&title_key, None)));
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
            let mut pre = format!("button = {};", u64::from(menu.default_button) * 1024);
            if !menu.pre.is_empty() {
                pre.push(' ');
                pre.push_str(&commands(&menu.pre, here));
            }
            line(4, &format!("<pre>{pre}</pre>"));
            line(
                4,
                &format!("<vob file=\"{}\" pause=\"inf\" />", menu_vob_file(at)),
            );
            for b in &menu.buttons {
                line(
                    4,
                    &format!(
                        "<button name=\"{}\">{}</button>",
                        b.number,
                        command(&b.command, here)
                    ),
                );
            }
            if !menu.post.is_empty() {
                line(4, &format!("<post>{}</post>", commands(&menu.post, here)));
            }
            line(3, "</pgc>");
        }
        line(3, "<pgc entry=\"root\">");
        line(4, &format!("<pre>{}</pre>", command(&menu_key, here)));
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
/// of titleset `from`, or in the video manager when `from` is `None`.
fn commands(commands: &[Command], from: Option<u32>) -> String {
    commands
        .iter()
        .map(|c| command(c, from))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `command` in dvdauthor's language, as run in the menu domain of titleset `from`, or
/// in the video manager when `from` is `None`.
fn command(command: &Command, from: Option<u32>) -> String {
    match command {
        Command::JumpMenu(to) if Some(to.titleset) == from => format!("jump menu {};", to.menu),
        Command::JumpMenu(to) => format!("jump titleset {} menu {};", to.titleset, to.menu),
    }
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
        assert_eq!(command(&to, Some(2)), "jump menu 7;");
        assert_eq!(command(&to, Some(1)), "jump titleset 2 menu 7;");
        assert_eq!(command(&to, None), "jump titleset 2 menu 7;");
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
