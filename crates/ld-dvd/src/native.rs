//! The program chains and button commands of a compiled disc for the native IFO
//! writer.
//!
//! [`native_layout`] lays a [`CompiledDisc`] out as a [`VideoTsLayout`], given where
//! the VOB of each menu and of each titleset's title puts its pieces ([`NativeVob`]),
//! and gives the command of every button, which goes in the menu's NAV packs:
//!
//! - Each titleset's menu domain has one program chain per menu, in menu order, so
//!   that menu `m` of the program is chain `m`, and then, if the Menu key does
//!   something, the root menu, which runs the Menu key's command. A still menu's chain
//!   selects the default button, runs the menu's pre commands, shows its one cell (the
//!   whole of the menu's VOB) until a button is activated, and then runs its post
//!   commands; a menu of commands only is a chain of its pre commands with no cell.
//!   The still menus' VOBs follow each other in menu order. The chains of the
//!   dispatchers (below) come last.
//! - Commands are lowered with [`ld_compile::lower`]. A button whose commands are one
//!   instruction has it in the NAV pack; any other sets `g1` to the button's number
//!   and links to the end of its menu's chain, where a jump table on `g1` leads to its
//!   instructions, ahead of the menu's post commands.
//! - Each titleset has one title, which plays the titleset's title VOB once and calls
//!   the root menu (if there is one). Nothing leads to it.
//! - The video manager has the first-play commands and, if the Title key does
//!   something, one menu, the title menu, which runs the Title key's command, and
//!   then the chains of its dispatcher.
//!
//! A jump to a menu of the same titleset is one `LinkPGCN`. The VM reaches another
//! titleset's menus only through the entries of its menu domain, so a jump to another
//! domain goes through dispatchers on `g1` ([`ProgramRegister::Scratch`]), which holds
//! the number of the target menu, counting every menu of the disc from 1 in order
//! ([`menu_number`]). The jump is the last thing its commands do, so the scratch
//! register is free; the program's scene register, `g0`, keeps the scene play was in
//! across the jump, for the pause menu to go back to:
//!
//! - From a titleset, one set-and-link sets `g1` and links to the titleset's way out,
//!   a chain that jumps to the video manager's dispatcher. That dispatcher finds the
//!   target's titleset from `g1`, comparing it with the last menu of each titleset in
//!   turn, and jumps to that titleset's chapter menu ([`DISPATCH_ENTRY`]).
//! - From first play or the title menu, `g1` is set and the jump goes straight to the
//!   target titleset's chapter menu.
//! - A titleset's chapter menu is its dispatcher, which links to the menu whose number
//!   `g1` holds, comparing it with each menu that a jump from elsewhere leads to.
//!
//! Each dispatcher only has the cases that some jump needs, the last without a
//! comparison, and is split over as many chains as its commands need, each linking to
//! the next.

use std::collections::{BTreeMap, BTreeSet};

use ld_compile::lower::{lower, native_menu};
use ld_compile::nav::{CallTarget, Compare, Instruction, Link, MenuKind, Target};
use ld_compile::{
    Command, CompiledDisc, MenuRef, NavCommand, Operand, ProgramRegister, Set, SetOp,
};
use thiserror::Error;

use crate::ifo::{
    Cell, Domain, MAX_COMMANDS, PROVIDER, Pgc, STILL_FOREVER, Streams, TitlesetLayout,
    VideoTsLayout,
};

/// The kind of menu a titleset's dispatcher is the entry of: the chapter menu, which no
/// key of the remote calls.
pub const DISPATCH_ENTRY: MenuKind = MenuKind::Chapter;

/// The register the dispatchers read: the number of the menu a jump goes to.
const TARGET: u8 = ProgramRegister::Scratch.gprm();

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
    /// The VOB of each menu: of a menu that plays clips, the first clip's.
    pub menus: BTreeMap<MenuRef, NativeVob>,
    /// The VOBs of the other clips of each menu that plays more than one, in order.
    pub cells: BTreeMap<MenuRef, Vec<NativeVob>>,
    /// The VOB of each titleset's title, by titleset (counted from 1).
    pub titles: BTreeMap<u32, NativeVob>,
    /// The clips that play another's VOB, an earlier menu's of the same titleset, by
    /// menu and clip (counted from 0): that menu and clip. Their entries in `menus` and
    /// `cells` are that VOB.
    pub shared: BTreeMap<(MenuRef, usize), (MenuRef, usize)>,
}

/// A compiled disc laid out for the native writer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeProgram {
    /// What the IFOs hold.
    pub layout: VideoTsLayout,
    /// The command of each button of each menu, in button order.
    pub buttons: BTreeMap<MenuRef, Vec<NavCommand>>,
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
    /// The program has more menus than a register can number.
    #[error("the program has {0} menus; at most 65,535 can be numbered in a register")]
    TooManyMenus(usize),
    /// A command jumps to a menu the program does not have.
    #[error("a command jumps to {0}, which does not exist")]
    NoSuchMenu(MenuRef),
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

/// The number `g1` holds for the menu `at` of `program` when a jump goes there: every
/// menu of the disc counted from 1, titleset by titleset and menu by menu. `None` if
/// the menu does not exist or its number does not fit in a register.
pub fn menu_number(program: &CompiledDisc, at: MenuRef) -> Option<u16> {
    program.menu(at)?;
    let before: usize = program
        .titlesets
        .iter()
        .take(usize::try_from(at.titleset).ok()? - 1)
        .map(|t| t.menus.len())
        .sum();
    u16::try_from(before + usize::try_from(at.menu).ok()?).ok()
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
    let menus = program.menus().count();
    if menus > usize::from(u16::MAX) {
        return Err(NativeError::TooManyMenus(menus));
    }
    let lower = Lowering::new(program)?;

    let mut titlesets = Vec::new();
    let mut buttons = BTreeMap::new();
    for (titleset, t) in program.titlesets.iter().zip(1u32..) {
        let here = RunsIn::Titleset(t);
        let mut pgcs = Vec::new();
        let mut sectors = 0;
        let mut vobus = Vec::new();
        let mut vob_id = 0u16;
        // The VOB ID and first sector of each VOB laid out, by its menu and clip.
        let mut placed: BTreeMap<(MenuRef, usize), (u16, u32)> = BTreeMap::new();
        for (menu, m) in titleset.menus.iter().zip(1u32..) {
            let at = MenuRef {
                titleset: t,
                menu: m,
            };
            let laid = native_menu(menu, &mut |to| lower.jump(to, here));
            if !menu.is_shown() {
                let mut pgc = Pgc::commands(None, laid.pre);
                pgc.post = laid.post;
                pgcs.push(pgc);
                continue;
            }
            let first = vobs.menus.get(&at).ok_or(NativeError::MissingMenuVob(at))?;
            let more = vobs.cells.get(&at).map_or(&[][..], Vec::as_slice);
            if 1 + more.len() != menu.clips.len().max(1) {
                return Err(NativeError::MissingMenuVob(at));
            }
            buttons.insert(at, laid.buttons);
            let mut cells = Vec::new();
            for (n, vob) in std::iter::once(first).chain(more).enumerate() {
                check_vob(vob, || at.to_string())?;
                let mut cell = match vobs.shared.get(&(at, n)) {
                    Some(&(earlier, k)) => {
                        let &(id, start) = placed
                            .get(&(earlier, k))
                            .ok_or(NativeError::MissingMenuVob(earlier))?;
                        cell(vob, id, start)
                    }
                    None => {
                        vob_id += 1;
                        placed.insert((at, n), (vob_id, sectors));
                        let cell = cell(vob, vob_id, sectors);
                        vobus.extend(vob.vobus.iter().map(|v| sectors + v));
                        sectors += vob.sectors;
                        cell
                    }
                };
                // Clips play on, to the next cell or the post commands.
                if !menu.clips.is_empty() {
                    cell.still_time = 0;
                }
                cells.push(cell);
            }
            pgcs.push(Pgc {
                entry: None,
                pre: laid.pre,
                post: laid.post,
                cell_commands: Vec::new(),
                cells,
                palette: first.palette,
                go_up: 0,
            });
        }
        let has_root = program.remote.menu.is_some();
        if let Some(key) = &program.remote.menu {
            pgcs.push(Pgc::commands(
                Some(MenuKind::Root),
                lower.commands(&[*key], here),
            ));
        }
        if lower.ways_out.contains_key(&t) {
            pgcs.push(Pgc::commands(
                None,
                vec![Instruction::Jump(Target::ManagerPgc(lower.manager_dispatcher)).into()],
            ));
        }
        if let Some(targets) = lower.targets.get(&t) {
            let cases: Vec<_> = targets
                .iter()
                .map(|&m| {
                    let at = MenuRef {
                        titleset: t,
                        menu: m,
                    };
                    (
                        Compare::Eq,
                        lower.number(at),
                        Link::Pgc(pgc_number(m)).into(),
                    )
                })
                .collect();
            let first = pgc_number(pgcs.len() + 1);
            pgcs.extend(dispatcher(&cases, first, Some(DISPATCH_ENTRY)));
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
            lower.commands(&[*key], RunsIn::Manager),
        ));
    }
    let reached: BTreeSet<u32> = lower.ways_out.values().flatten().copied().collect();
    if !reached.is_empty() {
        // Each titleset's case holds for the menus up to its last; the titlesets are
        // tried in order.
        let cases: Vec<_> = reached
            .iter()
            .map(|&t| {
                (
                    Compare::Le,
                    lower.last(t),
                    Instruction::Jump(dispatch_target(t)),
                )
            })
            .collect();
        debug_assert_eq!(
            usize::from(lower.manager_dispatcher),
            manager_menus.len() + 1
        );
        manager_menus.extend(dispatcher(&cases, lower.manager_dispatcher, None));
    }
    let first_play = lower.commands(&program.first_play, RunsIn::Manager);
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

/// A program chain's number, which the writer refuses if it is over 32,767.
fn pgc_number(n: impl TryInto<u16>) -> u16 {
    n.try_into().unwrap_or(u16::MAX)
}

/// The entry of titleset `t`'s dispatcher, through its one title.
fn dispatch_target(t: u32) -> Target {
    Target::TitlesetMenu {
        titleset: u8::try_from(t).unwrap_or(u8::MAX),
        title: 1,
        menu: DISPATCH_ENTRY,
    }
}

/// The chains of a dispatcher on `g1`, numbered from `first`, the first of them the
/// entry `entry`. The cases are tried in order: each case's instruction runs if `g1`
/// compares so with its number, except the last's, which runs whatever `g1` holds. An
/// instruction that cannot compare with a constant is skipped with a `Goto` when the
/// comparison fails. Each chain but the last ends with a link to the next.
fn dispatcher(
    cases: &[(Compare, u16, Instruction)],
    first: u16,
    entry: Option<MenuKind>,
) -> Vec<Pgc> {
    let mut chains: Vec<Vec<NavCommand>> = vec![Vec::new()];
    for (i, &(compare, number, instruction)) in cases.iter().enumerate() {
        let last = i + 1 == cases.len();
        let direct = matches!(instruction, Instruction::Link(_));
        let size = if last || direct { 1 } else { 2 };
        // Room for the case and, unless it is the last, for a link to the next chain.
        if chains.last().expect("never empty").len() + size + usize::from(!last) > MAX_COMMANDS {
            let next = first + pgc_number(chains.len());
            chains
                .last_mut()
                .expect("never empty")
                .push(Link::Pgc(next).into());
            chains.push(Vec::new());
        }
        let chain = chains.last_mut().expect("never empty");
        let number = Operand::Constant(number);
        if last {
            chain.push(instruction.into());
        } else if direct {
            chain.push(NavCommand::when(TARGET, compare, number, instruction));
        } else {
            // The line after the instruction, counted from 1.
            let after = u8::try_from(chain.len() + 3).expect("a chain holds at most 128");
            chain.push(NavCommand::when(
                TARGET,
                negate(compare),
                number,
                Instruction::Goto(after),
            ));
            chain.push(instruction.into());
        }
    }
    chains
        .into_iter()
        .zip(0..)
        .map(|(commands, i)| Pgc::commands(if i == 0 { entry } else { None }, commands))
        .collect()
}

/// The comparison that holds exactly when `compare` does not.
fn negate(compare: Compare) -> Compare {
    match compare {
        Compare::Eq => Compare::Ne,
        Compare::Ne => Compare::Eq,
        Compare::Ge => Compare::Lt,
        Compare::Lt => Compare::Ge,
        Compare::Gt => Compare::Le,
        Compare::Le => Compare::Gt,
        Compare::AnyBits => unreachable!("the dispatchers compare numbers"),
    }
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

/// The jumps between domains of a compiled disc, which both backends make through the
/// same dispatchers on `g1`.
pub(crate) struct Lowering<'a> {
    program: &'a CompiledDisc,
    /// The number of the first menu of each titleset, by titleset counted from 1, and
    /// after the last, one more than the number of the last menu.
    first: Vec<u32>,
    /// The menus of each titleset that a jump from another domain leads to.
    pub(crate) targets: BTreeMap<u32, BTreeSet<u32>>,
    /// The titlesets that jump to another titleset's menus, each with the titlesets it
    /// jumps to.
    pub(crate) ways_out: BTreeMap<u32, BTreeSet<u32>>,
    /// The first chain of the video manager's dispatcher.
    pub(crate) manager_dispatcher: u16,
}

impl<'a> Lowering<'a> {
    /// Finds the jumps between domains of `program`, which has at most 65,535 menus.
    pub(crate) fn new(program: &'a CompiledDisc) -> Result<Self, NativeError> {
        let mut first = vec![0, 1];
        for titleset in &program.titlesets {
            let last = *first.last().expect("never empty");
            first.push(last + u32::try_from(titleset.menus.len()).unwrap_or(u32::MAX));
        }
        let mut lowering = Lowering {
            program,
            first,
            targets: BTreeMap::new(),
            ways_out: BTreeMap::new(),
            manager_dispatcher: u16::from(program.remote.title.is_some()) + 1,
        };
        let mut jumps: Vec<(RunsIn, Command)> = Vec::new();
        jumps.extend(program.first_play.iter().map(|&c| (RunsIn::Manager, c)));
        jumps.extend(program.remote.title.map(|c| (RunsIn::Manager, c)));
        for (titleset, t) in program.titlesets.iter().zip(1u32..) {
            let here = RunsIn::Titleset(t);
            jumps.extend(program.remote.menu.map(|c| (here, c)));
            for menu in &titleset.menus {
                let commands = menu.pre.iter().chain(&menu.post);
                jumps.extend(commands.map(|&c| (here, c)));
                for b in &menu.buttons {
                    jumps.extend(b.commands().into_iter().map(|c| (here, c)));
                }
            }
        }
        let jumps = jumps.into_iter().filter_map(|(from, c)| match c {
            Command::JumpMenu(to) => Some((from, to)),
            Command::Set(_) | Command::If { .. } => None,
        });
        for (from, to) in jumps {
            if program.menu(to).is_none() {
                return Err(NativeError::NoSuchMenu(to));
            }
            match from {
                RunsIn::Titleset(t) if t == to.titleset => continue,
                RunsIn::Titleset(t) => {
                    lowering.ways_out.entry(t).or_default().insert(to.titleset);
                }
                RunsIn::Manager => {}
            }
            lowering
                .targets
                .entry(to.titleset)
                .or_default()
                .insert(to.menu);
        }
        Ok(lowering)
    }

    /// The number `g1` holds for the menu `at`, which exists.
    pub(crate) fn number(&self, at: MenuRef) -> u16 {
        let number = self.first[at.titleset as usize] + at.menu - 1;
        u16::try_from(number).expect("at most 65,535 menus")
    }

    /// The number of the last menu of titleset `t`, which has menus.
    pub(crate) fn last(&self, t: u32) -> u16 {
        let number = self.first[t as usize + 1] - 1;
        u16::try_from(number).expect("at most 65,535 menus")
    }

    /// Sets `g1` to the number of the menu `to`.
    fn set_target(&self, to: MenuRef) -> Set {
        Set {
            gprm: TARGET,
            op: SetOp::Mov,
            operand: Operand::Constant(self.number(to)),
        }
    }

    fn commands(&self, commands: &[Command], from: RunsIn) -> Vec<NavCommand> {
        lower(commands, 1, &mut |to| self.jump(to, from))
    }

    /// The instructions of a jump to the menu `to` from `from`.
    fn jump(&self, to: MenuRef, from: RunsIn) -> Vec<NavCommand> {
        match from {
            RunsIn::Titleset(t) if t == to.titleset => {
                vec![Instruction::Link(Link::Pgc(pgc_number(to.menu))).into()]
            }
            RunsIn::Titleset(t) => {
                // The way out follows the menus and the root menu.
                let menus = self.program.titlesets[t as usize - 1].menus.len();
                let way_out = menus + usize::from(self.program.remote.menu.is_some()) + 1;
                vec![
                    Instruction::SetLink {
                        set: self.set_target(to),
                        link: Link::Pgc(pgc_number(way_out)),
                    }
                    .into(),
                ]
            }
            RunsIn::Manager => vec![
                Instruction::Set(self.set_target(to)).into(),
                Instruction::Jump(dispatch_target(to.titleset)).into(),
            ],
        }
    }
}
