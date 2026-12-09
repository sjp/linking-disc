//! The program chains and button commands of a compiled disc for the native IFO
//! writer.
//!
//! [`native_layout`] lays a [`CompiledDisc`] out as a [`VideoTsLayout`], given where
//! the VOB of each menu and of each titleset's title puts its pieces ([`NativeVob`]),
//! and gives the command of every button, which goes in the menu's NAV packs:
//!
//! - Each titleset's menu domain has one program chain per menu, in menu order, so
//!   that menu `m` of the program is chain `m`, and then, if the Menu key does
//!   something, the root menu, which runs the Menu key's command. A menu's chain
//!   selects the default button, runs the menu's pre commands, shows its one cell (the
//!   whole of the menu's VOB, VOB `m` of the domain) until a button is activated, and
//!   then runs its post commands. The menu VOBs follow each other in menu order.
//! - Each titleset has one title, which plays the titleset's title VOB once and calls
//!   the root menu (if there is one). Nothing leads to it.
//! - The video manager has the first-play commands and, if the Title key does
//!   something, one menu, the title menu, which runs the Title key's command.
//!
//! A jump to a menu of the same titleset is one `LinkPGCN`. The VM reaches another
//! titleset's menus only through the entries of its menu domain, so without registers
//! a jump to another domain goes where the remote's keys go: from the video manager
//! or first play to the menu the Menu key leads to, through the root menu of that
//! menu's titleset; and from a titleset to the menu the Title key leads to, through the
//! title menu. Other jumps between titlesets need a dispatcher on registers, which this
//! layout does not have yet; they are refused ([`NativeError::CrossTitleset`]).

use std::collections::BTreeMap;

use ld_compile::nav::{CallTarget, Instruction, Link, MenuKind, Target};
use ld_compile::{Command, CompiledDisc, MenuRef, NavCommand, Operand};
use thiserror::Error;

use crate::ifo::{
    Cell, Domain, PROVIDER, Pgc, STILL_FOREVER, Streams, TitlesetLayout, VideoTsLayout,
};

/// Where a VOB puts its pieces, as its muxer reports them: the program chain that
/// plays it plays it whole, as one cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeVob {
    /// Its length in sectors.
    pub sectors: u32,
    /// The first sector of each of its VOBUs, from the start of the VOB: 0 first.
    pub vobus: Vec<u32>,
    /// How long it plays, in frames.
    pub frames: u32,
    /// The subpicture palette of its highlights: 16 colours as `0x00YYCrCb`.
    pub palette: [u32; 16],
}

/// The VOBs of a disc.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeVobs {
    /// The VOB of each menu.
    pub menus: BTreeMap<MenuRef, NativeVob>,
    /// The VOB of each titleset's title, by titleset (counted from 1).
    pub titles: BTreeMap<u32, NativeVob>,
}

/// A compiled disc laid out for the native writer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeProgram {
    /// What the IFOs hold.
    pub layout: VideoTsLayout,
    /// The command of each button of each menu, in button order.
    pub buttons: BTreeMap<MenuRef, Vec<NavCommand>>,
}

/// Where a command of the compiled program is, for naming a command that cannot be
/// laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandAt {
    /// The first-play commands.
    FirstPlay,
    /// The Title key's command.
    TitleKey,
    /// The Menu key's command, in a titleset's root menu.
    MenuKey(u32),
    /// A command of a menu: its pre or post commands, or a button's.
    Menu(MenuRef),
}

impl std::fmt::Display for CommandAt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommandAt::FirstPlay => f.write_str("first play"),
            CommandAt::TitleKey => f.write_str("the Title key"),
            CommandAt::MenuKey(t) => write!(f, "the Menu key in titleset {t}"),
            CommandAt::Menu(at) => write!(f, "{at}"),
        }
    }
}

/// Why a compiled disc cannot be laid out for the native writer.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum NativeError {
    /// The program has no titleset.
    #[error("the program has no titleset")]
    NoTitleset,
    /// The Return key has a command. On a DVD it resumes a title; it cannot run one.
    #[error("the Return key cannot have a command")]
    ReturnKey,
    /// A jump to another domain's menu that no entry of that domain leads to.
    #[error(
        "{from} jumps to {to}, which is reached from there neither through the root \
         menu (the Menu key's menu) nor through the title menu (the Title key's menu)"
    )]
    CrossTitleset {
        /// Where the jump is.
        from: CommandAt,
        /// Where it goes.
        to: MenuRef,
    },
    /// No VOB was given for a menu.
    #[error("no VOB for {0}")]
    MissingMenuVob(MenuRef),
    /// No VOB was given for a titleset's title.
    #[error("no title VOB for titleset {0}")]
    MissingTitleVob(u32),
    /// A VOB's VOBUs do not start at sector 0 and rise within it.
    #[error("the VOB of {0}: its VOBUs must start at sector 0 and rise within it")]
    BadVob(String),
}

/// Where a command runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunsIn {
    /// First play or the video manager's menus.
    Manager,
    /// A titleset's menus.
    Titleset(u32),
}

/// Lays `program` out with `vobs`.
pub fn native_layout(
    program: &CompiledDisc,
    vobs: &NativeVobs,
) -> Result<NativeProgram, NativeError> {
    if program.titlesets.is_empty() {
        return Err(NativeError::NoTitleset);
    }
    if program.remote.r#return.is_some() {
        return Err(NativeError::ReturnKey);
    }
    let lower = Lowering { program };

    let mut titlesets = Vec::new();
    let mut buttons = BTreeMap::new();
    for (titleset, t) in program.titlesets.iter().zip(1u32..) {
        let mut pgcs = Vec::new();
        let mut sectors = 0;
        let mut vobus = Vec::new();
        for (menu, m) in titleset.menus.iter().zip(1u32..) {
            let at = MenuRef {
                titleset: t,
                menu: m,
            };
            let here = CommandAt::Menu(at);
            let vob = vobs.menus.get(&at).ok_or(NativeError::MissingMenuVob(at))?;
            check_vob(vob, || at.to_string())?;
            let mut pre = Vec::new();
            if !menu.buttons.is_empty() {
                let button = u16::try_from(menu.default_button).unwrap_or(u16::MAX);
                pre.push(Instruction::SelectButton(Operand::Constant(button)).into());
            }
            pre.extend(lower.commands(&menu.pre, RunsIn::Titleset(t), here)?);
            let commands = menu
                .buttons
                .iter()
                .map(|b| lower.button(&b.command, t, here))
                .collect::<Result<Vec<_>, _>>()?;
            buttons.insert(at, commands);
            pgcs.push(Pgc {
                entry: None,
                pre,
                post: lower.commands(&menu.post, RunsIn::Titleset(t), here)?,
                cell_commands: Vec::new(),
                cells: vec![cell(vob, u16::try_from(m).unwrap_or(u16::MAX), sectors)],
                palette: vob.palette,
                go_up: 0,
            });
            vobus.extend(vob.vobus.iter().map(|v| sectors + v));
            sectors += vob.sectors;
        }
        let has_root = program.remote.menu.is_some();
        if let Some(key) = &program.remote.menu {
            pgcs.push(Pgc::commands(
                Some(MenuKind::Root),
                lower.command(key, RunsIn::Titleset(t), CommandAt::MenuKey(t))?,
            ));
        }
        let menus = Domain {
            pgcs,
            vob_sectors: sectors,
            vobus,
            streams: Streams {
                audio: true,
                subpicture: true,
            },
        };

        let vob = vobs.titles.get(&t).ok_or(NativeError::MissingTitleVob(t))?;
        check_vob(vob, || format!("the title of titleset {t}"))?;
        let mut title = Pgc::commands(None, Vec::new());
        title.cells = vec![Cell {
            still_time: 0,
            ..cell(vob, 1, 0)
        }];
        if has_root {
            title.post = vec![
                Instruction::Call {
                    target: CallTarget::TitlesetMenu(MenuKind::Root),
                    resume_cell: 1,
                }
                .into(),
            ];
        }
        let titles = Domain {
            pgcs: vec![title],
            vob_sectors: vob.sectors,
            vobus: vob.vobus.clone(),
            streams: Streams {
                audio: true,
                subpicture: false,
            },
        };
        titlesets.push(TitlesetLayout { menus, titles });
    }

    let mut manager_menus = Vec::new();
    if let Some(key) = &program.remote.title {
        manager_menus.push(Pgc::commands(
            Some(MenuKind::Title),
            lower.command(key, RunsIn::Manager, CommandAt::TitleKey)?,
        ));
    }
    let first_play = lower.commands(&program.first_play, RunsIn::Manager, CommandAt::FirstPlay)?;
    Ok(NativeProgram {
        layout: VideoTsLayout {
            standard: program.standard,
            provider: PROVIDER.to_owned(),
            first_play,
            manager_menus,
            titlesets,
        },
        buttons,
    })
}

/// The cell that plays all of `vob`, which starts at sector `start` of its domain's
/// VOB, as cell 1 of VOB `vob_id`, ending in a still that waits for a button.
fn cell(vob: &NativeVob, vob_id: u16, start: u32) -> Cell {
    let last_vobu = vob.vobus.last().copied().unwrap_or(0);
    Cell {
        vob_id,
        cell_id: 1,
        first_sector: start,
        last_vobu_start: start + last_vobu,
        last_sector: start + vob.sectors.saturating_sub(1),
        frames: vob.frames,
        still_time: STILL_FOREVER,
        command: 0,
    }
}

fn check_vob(vob: &NativeVob, name: impl Fn() -> String) -> Result<(), NativeError> {
    let ok = vob.vobus.first() == Some(&0)
        && vob.vobus.windows(2).all(|w| w[0] < w[1])
        && vob.vobus.last().is_some_and(|&v| v < vob.sectors);
    if ok {
        Ok(())
    } else {
        Err(NativeError::BadVob(name()))
    }
}

struct Lowering<'a> {
    program: &'a CompiledDisc,
}

impl Lowering<'_> {
    fn commands(
        &self,
        commands: &[Command],
        from: RunsIn,
        at: CommandAt,
    ) -> Result<Vec<NavCommand>, NativeError> {
        let mut out = Vec::new();
        for command in commands {
            out.extend(self.command(command, from, at)?);
        }
        Ok(out)
    }

    fn command(
        &self,
        command: &Command,
        from: RunsIn,
        at: CommandAt,
    ) -> Result<Vec<NavCommand>, NativeError> {
        let Command::JumpMenu(to) = *command;
        let key = |k: Option<Command>| k == Some(Command::JumpMenu(to));
        let instruction = match from {
            RunsIn::Titleset(t) if t == to.titleset => {
                Instruction::Link(Link::Pgc(u16::try_from(to.menu).unwrap_or(u16::MAX)))
            }
            RunsIn::Titleset(_) if key(self.program.remote.title) => {
                Instruction::Jump(Target::ManagerMenu(MenuKind::Title))
            }
            RunsIn::Manager if key(self.program.remote.menu) => {
                Instruction::Jump(Target::TitlesetMenu {
                    titleset: u8::try_from(to.titleset).unwrap_or(u8::MAX),
                    title: 1,
                    menu: MenuKind::Root,
                })
            }
            _ => return Err(NativeError::CrossTitleset { from: at, to }),
        };
        Ok(vec![instruction.into()])
    }

    /// A button's command: one instruction, as a NAV pack holds.
    fn button(
        &self,
        command: &Command,
        titleset: u32,
        at: CommandAt,
    ) -> Result<NavCommand, NativeError> {
        let mut commands = self.command(command, RunsIn::Titleset(titleset), at)?;
        debug_assert_eq!(commands.len(), 1, "every jump is one instruction");
        Ok(commands.remove(0))
    }
}
