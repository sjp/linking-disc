//! The menu program: the IR compiled into backend-neutral DVD navigation.
//!
//! Every scene becomes one still menu in the menu domain of a titleset. See
//! `docs/dvd-limits.md` for the limits the program is checked against and how the
//! scenes are split across titlesets.

use std::collections::BTreeMap;
use std::fmt;

use ld_ir::{ButtonId, Disc, Invalid, MediaRef, SceneId, VariableId, VideoStandard};
use ld_media::{EmptySource, FrameGeometry, OutputRect};
use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::adjacency::{AdjacencyOverrides, Direction, LayoutError, layout_disc};
use crate::limits::{Limits, instructions, menu_commands};

/// A menu of the compiled disc: the menu `menu` (counted from 1) of the menu domain of
/// titleset `titleset` (counted from 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct MenuRef {
    /// The titleset, counted from 1.
    pub titleset: u32,
    /// The menu within the titleset's menu domain, counted from 1.
    pub menu: u32,
}

impl fmt::Display for MenuRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "menu {} of titleset {}", self.menu, self.titleset)
    }
}

/// A navigation command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    /// Show another menu.
    JumpMenu(MenuRef),
}

/// A button of a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct MenuButton {
    /// The button's number on the menu, counted from 1 in IR button order.
    pub number: u32,
    /// The IR button it comes from.
    pub source: ButtonId,
    /// Where the button is in the output frame, grown where needed to keep enough of it
    /// inside the action-safe area (`FrameGeometry::button_rect`).
    pub rect: OutputRect,
    /// The button the up key selects; the button's own number if the key does nothing.
    pub up: u32,
    /// The button the down key selects, or the button's own number.
    pub down: u32,
    /// The button the left key selects, or the button's own number.
    pub left: u32,
    /// The button the right key selects, or the button's own number.
    pub right: u32,
    /// What activating the button does.
    pub command: Command,
}

/// One menu: a still with buttons, shown until a button is activated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Menu {
    /// The IR scene it comes from.
    pub scene: SceneId,
    /// The still shown, which never ends.
    pub still: MediaRef,
    /// The number of the button selected when the menu is entered.
    pub default_button: u32,
    /// The buttons, in number order.
    pub buttons: Vec<MenuButton>,
    /// Commands run before the still is shown.
    pub pre: Vec<Command>,
    /// Commands run after the still ends.
    pub post: Vec<Command>,
}

impl Menu {
    /// The button numbered `number`.
    pub fn button(&self, number: u32) -> Option<&MenuButton> {
        self.buttons.iter().find(|b| b.number == number)
    }
}

/// A titleset; only its menu domain is used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Titleset {
    /// The menus of its menu domain, menu 1 first.
    pub menus: Vec<Menu>,
}

/// What the remote's menu keys do, wherever they are pressed. `None` means the key does
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct RemoteKeys {
    /// The Title key.
    pub title: Option<Command>,
    /// The Menu key.
    pub menu: Option<Command>,
    /// The Return key.
    pub r#return: Option<Command>,
}

/// A disc's navigation, independent of the authoring backend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompiledDisc {
    /// The video standard the button rectangles are laid out for.
    #[serde(serialize_with = "standard_name")]
    pub standard: VideoStandard,
    /// The commands run when the disc is inserted.
    pub first_play: Vec<Command>,
    /// What the remote's Title, Menu and Return keys do.
    pub remote: RemoteKeys,
    /// The titlesets, titleset 1 first.
    pub titlesets: Vec<Titleset>,
    /// The general parameter registers (GPRMs) the program uses, in order.
    pub gprms_used: Vec<u8>,
}

fn standard_name<S: Serializer>(standard: &VideoStandard, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(standard.name())
}

impl CompiledDisc {
    /// The menu `at` refers to, if it exists.
    pub fn menu(&self, at: MenuRef) -> Option<&Menu> {
        let titleset = self
            .titlesets
            .get(usize::try_from(at.titleset).ok()?.checked_sub(1)?)?;
        titleset
            .menus
            .get(usize::try_from(at.menu).ok()?.checked_sub(1)?)
    }

    /// Every menu with where it is, titleset by titleset and menu by menu.
    pub fn menus(&self) -> impl Iterator<Item = (MenuRef, &Menu)> {
        self.titlesets.iter().zip(1..).flat_map(|(ts, t)| {
            ts.menus.iter().zip(1..).map(move |(m, n)| {
                (
                    MenuRef {
                        titleset: t,
                        menu: n,
                    },
                    m,
                )
            })
        })
    }

    /// The program as pretty-printed JSON with object keys in sorted order and a
    /// trailing newline, so the same program always gives the same text.
    pub fn to_json(&self) -> String {
        // Going through `Value` sorts the keys: its maps are ordered by key.
        let value = serde_json::to_value(self).expect("a compiled disc always serialises");
        let mut text = serde_json::to_string_pretty(&value).expect("a Value always serialises");
        text.push('\n');
        text
    }
}

/// A program chain, for naming where a limit is exceeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pgc {
    /// The first-play program chain.
    FirstPlay,
    /// The menu of a scene.
    Menu(SceneId),
}

impl fmt::Display for Pgc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Pgc::FirstPlay => f.write_str("the first-play program chain"),
            Pgc::Menu(scene) => write!(f, "the menu of {scene}"),
        }
    }
}

/// Why a disc could not be compiled.
#[derive(Debug, Error)]
pub enum CompileError {
    /// The IR is not well formed.
    #[error("the IR is not valid: {0}")]
    Invalid(#[from] Invalid),
    /// The disc has state, which the compiler does not handle yet.
    #[error("the disc has {variables} state variables; only stateless discs can be compiled")]
    Stateful {
        /// The number of variables.
        variables: usize,
    },
    /// The arrow-key navigation of a scene could not be laid out.
    #[error(transparent)]
    Layout(#[from] LayoutError),
    /// A scene has more buttons than a menu can hold.
    #[error("{scene} has {buttons} buttons; a menu can have at most {max}")]
    TooManyButtons {
        /// The scene.
        scene: SceneId,
        /// Its number of buttons.
        buttons: usize,
        /// The most a menu can have.
        max: usize,
    },
    /// The disc has more scenes than the titlesets' menu domains can hold.
    #[error(
        "{scenes} scenes do not fit in {titlesets} titlesets of at most {menus_per_titleset} menus each"
    )]
    TooManyMenus {
        /// The number of scenes.
        scenes: usize,
        /// The most menus in one titleset.
        menus_per_titleset: usize,
        /// The most titlesets.
        titlesets: usize,
    },
    /// A program chain needs more navigation commands than one can hold.
    #[error("{pgc} needs {commands} navigation commands; a program chain can have at most {max}")]
    TooManyCommands {
        /// The program chain.
        pgc: Pgc,
        /// The commands it needs.
        commands: usize,
        /// The most it can have.
        max: usize,
    },
    /// A button lies wholly outside its scene's still, so it cannot be shown.
    #[error("{scene}: {button} lies wholly outside the still")]
    InvisibleButton {
        /// The scene.
        scene: SceneId,
        /// The button.
        button: ButtonId,
    },
    /// The state variables do not fit in the registers left for them.
    #[error(
        "{variable} needs {width} bits, and none of the {gprms} registers left for game \
         state has them free ({bits_used} bits used before it)"
    )]
    TooManyStateBits {
        /// The first variable that does not fit.
        variable: VariableId,
        /// The bits it needs.
        width: u8,
        /// The number of registers left for game state.
        gprms: usize,
        /// The bits the variables placed before it use.
        bits_used: u32,
    },
    /// A scene's still has no pixels.
    #[error("{scene}: {source}")]
    EmptyStill {
        /// The scene.
        scene: SceneId,
        /// The geometry error.
        source: EmptySource,
    },
}

/// Compiles `disc` into its menu program for `standard`, laying out the arrow keys with
/// `overrides` and checking the result against `limits`.
///
/// Scenes become menus in ID order. They fill as few titlesets as `limits` allow, split
/// as evenly as possible with the larger titlesets first. Play starts at the entry
/// scene, and the Title and Menu keys go back to it; Return does nothing. The program
/// uses no registers, so the disc must be stateless.
pub fn compile(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
    standard: VideoStandard,
    limits: &Limits,
) -> Result<CompiledDisc, CompileError> {
    disc.validate()?;
    if !disc.is_stateless() {
        return Err(CompileError::Stateful {
            variables: disc.variables.len(),
        });
    }
    for scene in &disc.scenes {
        if scene.buttons.len() > limits.buttons_per_menu {
            return Err(CompileError::TooManyButtons {
                scene: scene.id,
                buttons: scene.buttons.len(),
                max: limits.buttons_per_menu,
            });
        }
    }
    let places = place_scenes(disc, limits)?;
    let layouts = layout_disc(disc, overrides)?;
    let jump = |scene: SceneId| Command::JumpMenu(places[&scene]);

    let mut titlesets: Vec<Titleset> = Vec::new();
    for scene in &disc.scenes {
        let at = places[&scene.id];
        let geometry = FrameGeometry::new(scene.source_size, standard).map_err(|source| {
            CompileError::EmptyStill {
                scene: scene.id,
                source,
            }
        })?;
        let layout = &layouts[&scene.id];
        let numbers: BTreeMap<ButtonId, u32> =
            scene.buttons.iter().map(|b| b.id).zip(1..).collect();
        let buttons = scene
            .buttons
            .iter()
            .map(|b| {
                let rect = geometry
                    .button_rect(b.rect)
                    .ok_or(CompileError::InvisibleButton {
                        scene: scene.id,
                        button: b.id,
                    })?;
                let number = numbers[&b.id];
                let to = |d| layout.neighbour(b.id, d).map_or(number, |n| numbers[&n]);
                let target = b.action.target().expect("every action leads to a scene");
                Ok(MenuButton {
                    number,
                    source: b.id,
                    rect,
                    up: to(Direction::Up),
                    down: to(Direction::Down),
                    left: to(Direction::Left),
                    right: to(Direction::Right),
                    command: jump(target),
                })
            })
            .collect::<Result<Vec<_>, CompileError>>()?;
        let menu = Menu {
            scene: scene.id,
            still: scene.still,
            default_button: numbers[&layout.default],
            buttons,
            pre: Vec::new(),
            post: Vec::new(),
        };
        check_commands(
            Pgc::Menu(scene.id),
            menu_commands(&menu, at.titleset, limits.authoring),
            limits,
        )?;
        if titlesets.len() < at.titleset as usize {
            titlesets.push(Titleset { menus: Vec::new() });
        }
        titlesets.last_mut().expect("just pushed").menus.push(menu);
    }

    let first_play = vec![jump(disc.entry)];
    check_commands(
        Pgc::FirstPlay,
        first_play
            .iter()
            .map(|c| instructions(c, None, limits.authoring))
            .sum(),
        limits,
    )?;
    Ok(CompiledDisc {
        standard,
        first_play,
        remote: RemoteKeys {
            title: Some(jump(disc.entry)),
            menu: Some(jump(disc.entry)),
            r#return: None,
        },
        titlesets,
        gprms_used: Vec::new(),
    })
}

/// Where each scene's menu goes: scenes in ID order, split evenly over as few
/// titlesets as the limits allow.
fn place_scenes(disc: &Disc, limits: &Limits) -> Result<BTreeMap<SceneId, MenuRef>, CompileError> {
    let scenes = disc.scenes.len();
    let too_many = || CompileError::TooManyMenus {
        scenes,
        menus_per_titleset: limits.menus_per_titleset,
        titlesets: limits.titlesets,
    };
    if limits.menus_per_titleset == 0 {
        return Err(too_many());
    }
    let count = scenes.div_ceil(limits.menus_per_titleset);
    if count > limits.titlesets {
        return Err(too_many());
    }
    let (base, extra) = (scenes / count, scenes % count);
    let mut places = BTreeMap::new();
    let mut ids = disc.scenes.iter().map(|s| s.id);
    for (index, titleset) in (0..count).zip(1u32..) {
        let size = base + usize::from(index < extra);
        for (scene, menu) in ids.by_ref().take(size).zip(1u32..) {
            places.insert(scene, MenuRef { titleset, menu });
        }
    }
    Ok(places)
}

fn check_commands(pgc: Pgc, commands: usize, limits: &Limits) -> Result<(), CompileError> {
    if commands > limits.commands_per_pgc {
        return Err(CompileError::TooManyCommands {
            pgc,
            commands,
            max: limits.commands_per_pgc,
        });
    }
    Ok(())
}
