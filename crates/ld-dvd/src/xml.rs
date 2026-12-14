//! The dvdauthor control file of a compiled disc.
//!
//! [`dvdauthor_xml`] writes the whole disc as one control file. dvdauthor runs without
//! its jumppad and with all 16 registers (`allgprm`): a jump to a menu of another titleset goes through dispatchers of the
//! backend's own, laid out as the native writer's ([`native_layout`](crate::native_layout)),
//! on `g1`, which holds the number of the target menu ([`menu_number`](crate::menu_number)):
//!
//! - the video manager has the first-play commands and, as its menus, the title menu
//!   (`entry="title"`), which runs the Title key's command, and then the chains of its
//!   dispatcher, which compare `g1` with the last menu of each titleset that some jump
//!   leads to and jump to that titleset's chapter menu (`jump titleset N menu entry
//!   ptt;`);
//! - each titleset's menu domain has one program chain per menu, in menu order, so
//!   that menu `m` of the program is `menu m` in dvdauthor's command language; then,
//!   if the titleset jumps to another, its way out, which jumps to the video manager's
//!   dispatcher (`jump vmgm menu N;`); then the root menu (`entry="root"`), which runs
//!   the Menu key's command; then, if a jump from another domain leads to one of its
//!   menus, its dispatcher, the chapter menu (`entry="ptt"`), which links to the menu
//!   `g1` names. The way out comes before the root menu so that its number is at most
//!   99, the most `jump menu N` accepts, as long as the titleset has at most 98 menus;
//! - each titleset has one title, because dvdauthor refuses a titleset without one. It
//!   plays the still of the titleset's first menu once and calls the root menu. No
//!   command leads to it.
//!
//! A still menu selects its default button (`button = n × 1024`), runs its pre
//! commands, shows its VOB until a button is activated (`pause="inf"`), and runs its
//! post commands if it ever ends; a menu of commands only has its pre commands and no
//! VOB. Each button runs its commands. Register sets are written as assignments
//! (`g3 |= 4;`) and compare-and-skip blocks as `if (g3 eq 4) { … }`. A jump to a menu
//! of the same titleset is `jump menu N;`, one `LinkPGCN`. A jump to another titleset's
//! menu from a titleset is `g1 = n; jump menu W;` to its way out, which dvdauthor merges
//! into one set-and-link; from first play or the title menu it is `g1 = n; jump
//! titleset N menu entry ptt;`. With all 16 registers dvdauthor takes only buttons of
//! one instruction: any other sets `g15` to its number and links to its own menu,
//! whose pre commands run its commands ([`dvdauthor_pre`]).
//!
//! The VOBs are named by [`menu_vob_file`] and [`title_vob_file`], relative to the directory
//! dvdauthor runs in. Elements and attributes are always written in the same order and
//! with the same spacing, so the same program always gives the same file.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ld_compile::{Command, CompiledDisc, MenuRef, Operand, SPILL, Set, SetOp, dvdauthor_pre};
use ld_ir::Comparison;
use thiserror::Error;

use crate::native::{Lowering, NativeError};

/// A program the dvdauthor backend cannot express.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Unsupported {
    /// The Title key does nothing. The backend always writes the video manager's title
    /// menu, which is what the Title key plays, with the key's command.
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
    /// The program has more menus than a register can number.
    #[error("the program has {0} menus; at most 65,535 can be numbered in a register")]
    TooManyMenus(usize),
    /// A command jumps to a menu the program does not have.
    #[error("a command jumps to {0}, which does not exist")]
    NoSuchMenu(MenuRef),
}

/// The directory, relative to the one dvdauthor runs in, that holds the VOBs.
pub(crate) const VOB_DIR: &str = "vob";

/// The register the dispatchers read: the number of the menu a jump goes to.
const TARGET: u8 = ld_compile::ProgramRegister::Scratch.gprm();

/// The most commands of the backend's own in one program chain: dvdauthor adds an exit
/// to each, within the 128 a chain holds.
const CHAIN_COMMANDS: usize = 127;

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
    let menus = program.menus().count();
    if menus > usize::from(u16::MAX) {
        return Err(Unsupported::TooManyMenus(menus));
    }
    let jumps = Lowering::new(program).map_err(|e| match e {
        NativeError::NoSuchMenu(at) => Unsupported::NoSuchMenu(at),
        _ => unreachable!("the lowering only finds missing menus"),
    })?;
    let writer = Writer { program, jumps };
    let video = format!(
        "<video format=\"{}\" aspect=\"4:3\" />",
        program.standard.name()
    );

    let mut xml = String::new();
    let mut line = |indent: usize, text: &str| {
        let _ = writeln!(xml, "{:indent$}{text}", "", indent = indent * 2);
    };
    line(0, "<dvdauthor allgprm=\"yes\">");
    line(1, "<vmgm>");
    line(
        2,
        &format!("<fpc>{}</fpc>", writer.commands(&program.first_play, None)?),
    );
    line(2, "<menus>");
    line(3, &video);
    line(3, "<pgc entry=\"title\">");
    line(
        4,
        &format!("<pre>{}</pre>", writer.commands(&[title_key], None)?),
    );
    line(3, "</pgc>");
    // The video manager's dispatcher: each titleset's case holds for the menus up to
    // its last; the titlesets are tried in order.
    let reached: BTreeSet<u32> = writer.jumps.ways_out.values().flatten().copied().collect();
    let cases: Vec<(String, usize)> = reached
        .iter()
        .map(|&t| {
            let jump = format!("jump titleset {t} menu entry ptt;");
            let test = format!("g{TARGET} le {}", writer.jumps.last(t));
            (format!("if ({test}) {{ {jump} }}"), jump)
        })
        .enumerate()
        .map(|(i, (when, jump))| {
            if i + 1 == reached.len() {
                (jump, 1)
            } else {
                (when, 2)
            }
        })
        .collect();
    let first = usize::from(writer.jumps.manager_dispatcher);
    for chain in dispatcher(&cases, first, |n| format!("jump vmgm menu {n};")) {
        line(3, "<pgc>");
        line(4, &format!("<pre>{chain}</pre>"));
        line(3, "</pgc>");
    }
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
            let (spilled, menu_pre) = dvdauthor_pre(menu, at);
            if !menu_pre.is_empty() {
                pre.push(writer.commands(&menu_pre, here)?);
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
                let commands = if spilled.contains(&b.number) {
                    format!("g{SPILL} = {}; jump menu {m};", b.number)
                } else {
                    writer.commands(&b.commands(), here)?
                };
                line(
                    4,
                    &format!("<button name=\"{}\">{commands}</button>", b.number),
                );
            }
            if !menu.post.is_empty() {
                line(
                    4,
                    &format!("<post>{}</post>", writer.commands(&menu.post, here)?),
                );
            }
            line(3, "</pgc>");
        }
        if writer.jumps.ways_out.contains_key(&t) {
            line(3, "<pgc>");
            line(
                4,
                &format!(
                    "<pre>jump vmgm menu {};</pre>",
                    writer.jumps.manager_dispatcher
                ),
            );
            line(3, "</pgc>");
        }
        line(3, "<pgc entry=\"root\">");
        line(
            4,
            &format!("<pre>{}</pre>", writer.commands(&[menu_key], here)?),
        );
        line(3, "</pgc>");
        if let Some(targets) = writer.jumps.targets.get(&t) {
            let cases: Vec<(String, usize)> = targets
                .iter()
                .zip(1..)
                .map(|(&m, i)| {
                    let at = MenuRef {
                        titleset: t,
                        menu: m,
                    };
                    let jump = format!("jump menu {m};");
                    if i == targets.len() {
                        (jump, 1)
                    } else {
                        let test = format!("g{TARGET} eq {}", writer.jumps.number(at));
                        (format!("if ({test}) {{ {jump} }}"), 1)
                    }
                })
                .collect();
            // The chains after the way out, the root menu and the first of them.
            let way_out = usize::from(writer.jumps.ways_out.contains_key(&t));
            let first = titleset.menus.len() + way_out + 2;
            let chains = dispatcher(&cases, first, |n| format!("jump menu {n};"));
            for (chain, i) in chains.iter().zip(0..) {
                line(
                    3,
                    if i == 0 {
                        "<pgc entry=\"ptt\">"
                    } else {
                        "<pgc>"
                    },
                );
                line(4, &format!("<pre>{chain}</pre>"));
                line(3, "</pgc>");
            }
        }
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

/// The chains of a dispatcher, numbered from `first`: its `cases`, each its commands
/// and how many instructions they take, in order, split so that no chain holds more
/// than [`CHAIN_COMMANDS`], each but the last ending with `link` to the next.
fn dispatcher(
    cases: &[(String, usize)],
    first: usize,
    link: impl Fn(usize) -> String,
) -> Vec<String> {
    let mut chains: Vec<(Vec<&str>, usize)> = vec![(Vec::new(), 0)];
    let mut links = Vec::new();
    for (i, (text, size)) in cases.iter().enumerate() {
        let last = i + 1 == cases.len();
        let (_, used) = chains.last().expect("never empty");
        if used + size + usize::from(!last) > CHAIN_COMMANDS {
            links.push(link(first + chains.len()));
            chains.push((Vec::new(), 0));
        }
        let (chain, used) = chains.last_mut().expect("never empty");
        chain.push(text);
        *used += size;
    }
    chains
        .into_iter()
        .enumerate()
        .map(|(i, (mut chain, _))| {
            if let Some(next) = links.get(i) {
                chain.push(next);
            }
            chain.join(" ")
        })
        .collect()
}

/// Writes commands in dvdauthor's language.
struct Writer<'a> {
    program: &'a CompiledDisc,
    jumps: Lowering<'a>,
}

impl Writer<'_> {
    /// `commands` in dvdauthor's language, separated by spaces, as run in the menu
    /// domain of titleset `from`, or in the video manager when `from` is `None`. A block
    /// of commands under a test becomes an `if` with the block in braces.
    fn commands(&self, commands: &[Command], from: Option<u32>) -> Result<String, Unsupported> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < commands.len() {
            match commands[i] {
                Command::JumpMenu(to) => out.push(self.jump(to, from)?),
                Command::Set(set) => out.push(set_text(set)?),
                Command::If { test, then } => {
                    let end = (i + 1 + usize::from(then)).min(commands.len());
                    let body = self.commands(&commands[i + 1..end], from)?;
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

    /// A jump to the menu `to` from the menu domain of titleset `from`, or from the
    /// video manager when `from` is `None`.
    fn jump(&self, to: MenuRef, from: Option<u32>) -> Result<String, Unsupported> {
        if self.program.menu(to).is_none() {
            return Err(Unsupported::NoSuchMenu(to));
        }
        let number = self.jumps.number(to);
        Ok(match from {
            Some(t) if t == to.titleset => format!("jump menu {};", to.menu),
            Some(t) => {
                let way_out = self.program.titlesets[t as usize - 1].menus.len() + 1;
                format!("g{TARGET} = {number}; jump menu {way_out};")
            }
            None => format!(
                "g{TARGET} = {number}; jump titleset {} menu entry ptt;",
                to.titleset
            ),
        })
    }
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

    #[test]
    fn dispatchers_split_into_chains_that_link_on() {
        let cases: Vec<(String, usize)> = (0..100).map(|i| (format!("c{i}"), 2)).collect();
        let chains = dispatcher(&cases, 5, |n| format!("l{n}"));
        assert_eq!(chains.len(), 2);
        let first: Vec<&str> = chains[0].split(' ').collect();
        assert_eq!(first.len(), 64, "63 cases of 2 and the link");
        assert_eq!(first.last(), Some(&"l6"));
        assert!(chains[1].ends_with("c99"));
    }
}
