//! The menu program: the IR compiled into backend-neutral DVD navigation.
//!
//! Every scene becomes one still menu in the menu domain of a titleset. See
//! `docs/dvd-limits.md` for the limits the program is checked against and how the
//! scenes are split across titlesets.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ld_ir::{
    ButtonId, Clip, Comparison, Disc, HeldSound, Invalid, Life, MediaRef, Scene, SceneId,
    VariableId, VideoStandard,
};
use ld_media::{EmptySource, FrameGeometry, OutputRect};
use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::adjacency::{AdjacencyOverrides, LayoutError, SceneOverrides, layout_disc, layout_with};
use crate::code::Code;
use crate::enter_code::{
    Loader, MAX_SYMBOLS, keypad_commands, keypad_overrides, keypad_scenes, loader_scene,
    rejected_scene,
};
use crate::limits::{Authoring, Limits, instructions, menu_commands, scene_bytes};
use crate::registers::{GPRMS, ProgramRegister, Set, SetOp, allocate};
use crate::remote::{NEW_GAME, Resumable, ScreenStill, dispatchers, screens};
use crate::savecode::SaveCodes;
use crate::scene::{ENTER, LOCAL, SceneMenus};
use crate::show_code::{Symbols, chain_scene, screen_pre, symbol_screens};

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

/// A navigation command. Commands run in order; see `docs/dvd-limits.md` for how
/// each becomes VM instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    /// Show another menu.
    JumpMenu(MenuRef),
    /// Register arithmetic: one instruction.
    Set(Set),
    /// Run the next `then` commands (or as many as are left) only if `test` holds;
    /// otherwise go on after them.
    If {
        /// The test.
        test: Test,
        /// The number of commands the test guards.
        then: u16,
    },
}

/// A comparison of a register with a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Test {
    /// The register.
    pub gprm: u8,
    /// How it is compared.
    pub compare: Comparison,
    /// The constant.
    pub value: u16,
}

impl Test {
    /// Whether the test holds for the registers `gprms`.
    pub fn holds(&self, gprms: &[u16; GPRMS as usize]) -> bool {
        self.compare
            .holds(gprms[usize::from(self.gprm)], self.value)
    }
}

/// A button of a menu.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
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
    /// Commands run when the button is activated, before `command`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<Command>,
    /// The last command run when the button is activated.
    pub command: Command,
}

impl MenuButton {
    /// Every command activating the button runs, in order.
    pub fn commands(&self) -> Vec<Command> {
        let mut all = self.before.clone();
        all.push(self.command);
        all
    }
}

/// One menu: a still with buttons, shown until a button is activated, or a program
/// chain of commands only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Menu {
    /// The IR scene it comes from.
    pub scene: SceneId,
    /// The still shown, which never ends; none for a chain of commands only, which has
    /// no buttons either.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub still: Option<MediaRef>,
    /// The number of the button selected when the menu is entered; 0 on a menu without
    /// buttons.
    pub default_button: u32,
    /// The buttons, in number order.
    pub buttons: Vec<MenuButton>,
    /// Commands run before the still is shown.
    pub pre: Vec<Command>,
    /// Commands run after the still or the clips end.
    pub post: Vec<Command>,
    /// The clips the menu plays, one cell each, before its post commands run: with no
    /// still, a chain of clips, played once; with a still, the look's motion, played in
    /// place of the still over and over (its post commands come back to the menu).
    /// Empty for a still menu or a chain of commands only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// The sound held under the still: it plays once as the menu is shown, with the
    /// buttons live, and the still stays after it. Only a still menu has one; none for
    /// a silent menu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<HeldSound>,
}

impl Menu {
    /// Whether the menu shows something (a still, or clips) rather than only running
    /// commands.
    pub fn is_shown(&self) -> bool {
        self.still.is_some() || !self.clips.is_empty()
    }

    /// Whether the menu is a chain of clips played once, whose post commands go on.
    pub fn plays_clips(&self) -> bool {
        self.still.is_none() && !self.clips.is_empty()
    }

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
    /// The stills of the disc's own screens, which the media stage draws rather than
    /// takes from the game: none on a disc without state.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<ScreenStill>,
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

    /// The number of navigation commands of every menu's program chain once authored
    /// by `authoring`, menu by menu: as dvdauthor writes them, or as the native writer
    /// lays them out.
    pub fn command_counts(
        &self,
        authoring: Authoring,
    ) -> impl Iterator<Item = (MenuRef, usize)> + '_ {
        self.menus()
            .map(move |(at, menu)| (at, menu_commands(menu, at, authoring)))
    }

    /// The number of navigation commands of the first-play program chain once
    /// authored by `authoring`: both backends lay it out alike.
    pub fn first_play_commands(&self, authoring: Authoring) -> usize {
        let _ = authoring;
        instructions(&self.first_play, None)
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
    /// The arrow-key navigation of a scene could not be laid out.
    #[error(transparent)]
    Layout(#[from] LayoutError),
    /// A look of a scene shows more buttons than a menu can hold.
    #[error("{scene} shows {buttons} buttons in one look; a menu can have at most {max}")]
    TooManyButtons {
        /// The scene.
        scene: SceneId,
        /// The most buttons one of its looks shows.
        buttons: usize,
        /// The most a menu can have.
        max: usize,
    },
    /// The disc has more scenes than the titlesets' menu domains can hold.
    #[error(
        "{menus} menus do not fit in {titlesets} titlesets of at most {menus_per_titleset} menus each"
    )]
    TooManyMenus {
        /// The number of menus, those of commands only included.
        menus: usize,
        /// The most menus in one titleset.
        menus_per_titleset: usize,
        /// The most titlesets.
        titlesets: usize,
    },
    /// A scene has more menus than a titleset holds, less the room kept in each for
    /// the dispatchers; a scene's menus stay in one titleset.
    #[error("scene {scene} has {menus} menus; a titleset has room for at most {max}")]
    SceneTooLarge {
        /// The scene (its first menu's).
        scene: SceneId,
        /// Its menus, those of commands only included.
        menus: usize,
        /// The most a titleset has room for.
        max: usize,
    },
    /// A scene's clips, with its stills, can take more bytes than a titleset's menu
    /// VOBs hold; a scene's menus stay in one titleset.
    #[error(
        "{scene}: its clips and stills can take {bytes} bytes; a titleset's menu VOBs hold at most {max}"
    )]
    ClipsTooLarge {
        /// The scene.
        scene: SceneId,
        /// The most bytes its menus can take.
        bytes: u64,
        /// The most a titleset's menu VOBs hold.
        max: u64,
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
    /// A scene's conditions read more combinations of values than are tried to find
    /// the menus it needs.
    #[error(
        "{scene}: its conditions read {states} combinations of values; at most {max} are tried"
    )]
    TooManyStates {
        /// The scene.
        scene: SceneId,
        /// The combinations, or `u64::MAX` if there are more.
        states: u64,
        /// The most that are tried.
        max: u64,
    },
    /// An `add` or `subtract` steps a variable with more values than register
    /// arithmetic can step without passing `0xffff`.
    #[error("{variable} has {values} values; `add` and `subtract` step at most {max}")]
    SteppedTooWide {
        /// The variable.
        variable: VariableId,
        /// Its number of values.
        values: u16,
        /// The most a stepped variable may have.
        max: u16,
    },
    /// The disc has more scenes than the scene register can number.
    #[error("{scenes} scenes; the scene register numbers at most 65,535")]
    TooManyScenes {
        /// The number of scenes.
        scenes: usize,
    },
    /// The disc's checkpoints cannot be made into save codes.
    #[error(transparent)]
    SaveCodes(#[from] crate::savecode::LayoutError),
    /// The disc's save codes are longer than the registers that hold a code being
    /// entered can take.
    #[error("save codes of {symbols} symbols; at most {max} can be entered")]
    SaveCodeTooLong {
        /// The symbols of a code.
        symbols: usize,
        /// The most that can be entered.
        max: usize,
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
/// Each scene becomes one menu per look it can have (its still or a variant's, and
/// the buttons shown), and, if it has state, chains of commands that run its `on_enter`
/// effects and jump to the menu of the look the state gives. The scenes' menus fill as
/// few titlesets as `limits` allow, in scene ID order, split as evenly as possible
/// with the larger titlesets first; a scene's menus stay together. Play starts at the
/// entry scene. On a disc with state, the Title key shows the title menu and the Menu
/// key the pause menu, which come after the scenes, and each titleset ends with its
/// part of the scene dispatcher ([`remote`](crate::remote)); on a stateless disc both
/// keys go back to the entry scene. Return does nothing. See `docs/dvd-limits.md`.
pub fn compile(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
    standard: VideoStandard,
    limits: &Limits,
) -> Result<CompiledDisc, CompileError> {
    compile_keeping(disc, overrides, standard, limits, &KeptLooks::default())
}

/// The looks of the disc's scenes to make menus for, by scene: a scene listed makes
/// menus only for the looks listed (or for every look, if none of them is one it can
/// have); any other scene makes a menu for every look. Pruning the looks no play
/// reaches, which `ld-vm`'s exploration finds, leaves the program the same in every
/// state play gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptLooks(pub BTreeMap<SceneId, BTreeSet<ShownLook>>);

/// What one menu of a scene shows: the still, and the IR buttons shown, in button
/// number order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ShownLook {
    /// The still.
    pub still: MediaRef,
    /// The IR buttons shown, in button number order.
    pub buttons: Vec<ButtonId>,
    /// The clips it plays over the still: the look's motion, or its cue's clip.
    pub clips: Vec<MediaRef>,
    /// The sound held under the still, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<MediaRef>,
}

impl ShownLook {
    /// What `menu` shows, if it shows a still.
    pub fn of(menu: &Menu) -> Option<ShownLook> {
        menu.still.map(|still| ShownLook {
            still,
            buttons: menu.buttons.iter().map(|b| b.source).collect(),
            clips: menu.clips.iter().map(|c| c.media).collect(),
            sound: menu.sound.map(|s| s.media),
        })
    }
}

/// [`compile`], making menus only for the looks of the disc's scenes that `keep`
/// lists.
pub fn compile_keeping(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
    standard: VideoStandard,
    limits: &Limits,
    keep: &KeptLooks,
) -> Result<CompiledDisc, CompileError> {
    disc.validate()?;
    let allocation = if disc.is_stateless() {
        None
    } else {
        Some(allocate(disc, limits)?)
    };
    let code = allocation
        .as_ref()
        .map(|allocation| Code { disc, allocation });
    let layouts = layout_disc(disc, overrides)?;
    let none = SceneOverrides::default();
    let codes = match &allocation {
        Some(_) => SaveCodes::new(disc)?,
        None => None,
    };
    // A disc with state has the remote's menus, and its scenes store their number; one
    // with save codes has a scene for each symbol of a code, which shows it.
    let (screen_scenes, mut screen_stills) = match &code {
        Some(_) => {
            let (scenes, stills) = screens(disc, codes.is_some());
            (scenes.to_vec(), stills)
        }
        None => (Vec::new(), Vec::new()),
    };
    // A disc with state and pages has the pages screens.
    let page_screens = match (&code, &disc.pages) {
        (Some(_), Some(pages)) => crate::pages::screens(pages),
        _ => Vec::new(),
    };
    let page_chains: Vec<Scene> = page_screens.iter().map(|s| s.chain_scene()).collect();
    for screen in &page_screens {
        screen_stills.extend(screen.looks.iter().map(|(_, still)| still.clone()));
    }
    let mut symbols: Vec<(Scene, Vec<Scene>)> = Vec::new();
    // The keypads, the "code not recognised" screen, and the scene of the loader's
    // chains.
    let mut entering: Vec<Scene> = Vec::new();
    if let Some(codes) = &codes {
        if codes.len() > MAX_SYMBOLS {
            return Err(CompileError::SaveCodeTooLong {
                symbols: codes.len(),
                max: MAX_SYMBOLS,
            });
        }
        for (position, screens) in symbol_screens(codes).into_iter().enumerate() {
            let (scenes, stills): (Vec<Scene>, Vec<ScreenStill>) = screens.into_iter().unzip();
            screen_stills.extend(stills);
            symbols.push((chain_scene(position), scenes));
        }
        let (scenes, stills): (Vec<Scene>, Vec<ScreenStill>) = keypad_scenes(codes)
            .into_iter()
            .chain([rejected_scene()])
            .unzip();
        screen_stills.extend(stills);
        entering.extend(scenes);
        entering.push(loader_scene());
    }
    let mut scenes = Vec::new();
    for (scene, n) in disc.scenes.iter().zip(1usize..) {
        let geometry = FrameGeometry::new(scene.source_size, standard).map_err(|source| {
            CompileError::EmptyStill {
                scene: scene.id,
                source,
            }
        })?;
        for b in &scene.buttons {
            if geometry.button_rect(b.rect).is_none() {
                return Err(CompileError::InvisibleButton {
                    scene: scene.id,
                    button: b.id,
                });
            }
        }
        let number = match code {
            Some(_) => Some(u16::try_from(n).map_err(|_| CompileError::TooManyScenes {
                scenes: disc.scenes.len(),
            })?),
            None => None,
        };
        let scene_overrides = overrides.scenes.get(&scene.id).unwrap_or(&none);
        scenes.push(SceneMenus::build(
            scene,
            disc,
            code,
            limits,
            &layouts[&scene.id],
            scene_overrides,
            &geometry,
            number,
            keep.0.get(&scene.id),
        )?);
    }
    for scene in &screen_scenes {
        let mut menus = screen_menus(scene, disc, code, limits, standard)?;
        if let (SceneId::TITLE_MENU, Some(allocation)) = (scene.id, &allocation) {
            // New game: every register of the game state to its value at the start,
            // then on as the button's move to the entry scene goes.
            let button = menus.menus[0]
                .buttons
                .iter_mut()
                .find(|b| b.source == NEW_GAME)
                .expect("the title menu has New game");
            let start = allocation.state_gprms().iter().map(|g| {
                Command::Set(Set::constant(
                    g,
                    SetOp::Mov,
                    allocation.initial[usize::from(g)],
                ))
            });
            button.before.splice(0..0, start);
        }
        scenes.push(menus);
    }
    if let Some(allocation) = &allocation {
        for (screen, chain) in page_screens.iter().zip(&page_chains) {
            let mut menus = Vec::new();
            for (scene, _) in &screen.looks {
                let built = screen_menus(scene, disc, code, limits, standard)?;
                menus.extend(built.menus.into_iter().take(1));
            }
            scenes.push(SceneMenus::commands(
                chain,
                disc,
                limits,
                menus,
                screen.chain(allocation),
            )?);
        }
    }
    if let (Some(codes), Some(allocation)) = (&codes, &allocation) {
        let symbols_of = Symbols {
            disc,
            checkpoints: disc.checkpoints.as_ref().expect("a disc with save codes"),
            codes,
            allocation,
        };
        for (position, (chain, screens)) in symbols.iter().enumerate() {
            let mut menus = Vec::new();
            for screen in screens {
                let mut menu = screen_menus(screen, disc, code, limits, standard)?
                    .menus
                    .remove(0);
                menu.pre = screen_pre();
                menus.push(menu);
            }
            scenes.push(SceneMenus::commands(
                chain,
                disc,
                limits,
                menus,
                symbols_of.chain(position),
            )?);
        }
        // The keypads, each button's commands before its move, the "code not
        // recognised" screen, and the loader.
        let (loader, screens) = entering.split_last().expect("the loader's scene");
        for scene in screens {
            let typed = (0..=codes.len()).find(|&t| SceneId::keypad(t) == scene.id);
            let overrides = match typed {
                Some(_) => keypad_overrides(),
                None => first_selected(scene),
            };
            let mut menus = screen_menus_with(scene, disc, code, limits, standard, &overrides)?;
            if let Some(typed) = typed {
                for b in &mut menus.menus[0].buttons {
                    let commands = keypad_commands(typed, codes.len(), b.source);
                    b.before.splice(0..0, commands);
                }
            }
            scenes.push(menus);
        }
        let mut menus = SceneMenus::chains(loader, disc, limits, Vec::new());
        let first = Loader {
            disc,
            codes,
            allocation,
            code: code.expect("a disc with save codes has state"),
        }
        .build(&mut menus)?;
        menus.entry = first;
        menus.resume = first;
        scenes.push(menus);
    }
    let remote = !screen_scenes.is_empty();
    let scene_groups = disc.scenes.len();

    // Place the menus, then each titleset's dispatcher after its menus; move the
    // commands of buttons out of any menu they overfill, and keep room for the
    // dispatchers, and place them again, until everything fits.
    let mut reserve = 0;
    let (titlesets, entries, opening) = loop {
        let weights: Vec<usize> = scenes.iter().map(|s| s.menus.len()).collect();
        let bytes: Vec<u64> = scenes.iter().map(|s| scene_bytes(&s.menus)).collect();
        let room = limits.menus_per_titleset.saturating_sub(reserve);
        if let Some(s) = scenes.iter().find(|s| s.menus.len() > room) {
            return Err(CompileError::SceneTooLarge {
                scene: s.menus[0].scene,
                menus: s.menus.len(),
                max: room,
            });
        }
        if let Some((s, &b)) = scenes
            .iter()
            .zip(&bytes)
            .find(|&(_, &b)| b > limits.menu_vob_bytes)
        {
            return Err(CompileError::ClipsTooLarge {
                scene: s.menus[0].scene,
                bytes: b,
                max: limits.menu_vob_bytes,
            });
        }
        let places = place(&weights, &bytes, limits, reserve)?;
        let mut entries: BTreeMap<SceneId, MenuRef> = scenes
            .iter()
            .zip(&places)
            .map(|(s, &(titleset, first))| {
                let menu = first + u32::try_from(s.entry).expect("few menus") - 1;
                (s.menus[0].scene, MenuRef { titleset, menu })
            })
            .collect();
        let count = places.last().map_or(0, |&(t, _)| t as usize);
        let mut sizes = vec![0usize; count];
        for (&w, &(t, _)) in weights.iter().zip(&places) {
            sizes[t as usize - 1] += w;
        }
        let home = entries.get(&SceneId::PAUSE_MENU).map(|at| at.titleset);
        if let Some(home) = home {
            let menu = u32::try_from(sizes[home as usize - 1] + 1).expect("few menus");
            entries.insert(
                SceneId::DISPATCHER,
                MenuRef {
                    titleset: home,
                    menu,
                },
            );
        }
        let mut titlesets: Vec<Titleset> = Vec::new();
        for (s, &(titleset, first)) in scenes.iter().zip(&places) {
            if titlesets.len() < titleset as usize {
                titlesets.push(Titleset { menus: Vec::new() });
            }
            let resolve = |c: &Command| resolve(*c, titleset, first, &entries);
            let menus = &mut titlesets.last_mut().expect("just pushed").menus;
            for menu in &s.menus {
                let mut menu = menu.clone();
                for c in menu.pre.iter_mut().chain(&mut menu.post) {
                    *c = resolve(c);
                }
                for b in &mut menu.buttons {
                    for c in &mut b.before {
                        *c = resolve(c);
                    }
                    b.command = resolve(&b.command);
                }
                menus.push(menu);
            }
        }
        if let Some(home) = home {
            let resumable: Vec<Resumable> = scenes[..scene_groups]
                .iter()
                .zip(&places)
                .zip(1u16..)
                .map(|((s, &(titleset, first)), number)| Resumable {
                    number,
                    at: MenuRef {
                        titleset,
                        menu: first + u32::try_from(s.resume).expect("few menus") - 1,
                    },
                })
                .collect();
            let chains = dispatchers(&resumable, &sizes, home, limits)?;
            for (t, chains) in titlesets.iter_mut().zip(chains) {
                t.menus.extend(chains);
            }
            let over = titlesets
                .iter()
                .map(|t| t.menus.len().saturating_sub(limits.menus_per_titleset))
                .max()
                .unwrap_or(0);
            if over > 0 {
                reserve += over;
                continue;
            }
        }
        let mut spilled = false;
        for (s, &(titleset, first)) in scenes.iter_mut().zip(&places) {
            for (i, local) in (0..s.menus.len()).zip(first..) {
                let at = MenuRef {
                    titleset,
                    menu: local,
                };
                let menu = &titlesets[titleset as usize - 1].menus[local as usize - 1];
                let commands = menu_commands(menu, at, limits.authoring);
                if commands <= limits.commands_per_pgc {
                    continue;
                }
                let here = Some(titleset);
                let longest = menu
                    .buttons
                    .iter()
                    .map(|b| (instructions(&b.commands(), here), b.number))
                    .filter(|&(n, _)| n > 1)
                    .max_by_key(|&(n, number)| (n, std::cmp::Reverse(number)));
                let Some((_, number)) = longest else {
                    return Err(CompileError::TooManyCommands {
                        pgc: Pgc::Menu(menu.scene),
                        commands,
                        max: limits.commands_per_pgc,
                    });
                };
                s.spill(i, number)?;
                spilled = true;
            }
        }
        if !spilled {
            // First play goes to the disc's opening, if it has one.
            let opening = scenes
                .iter()
                .zip(&places)
                .find_map(|(s, &(titleset, first))| {
                    let menu = first + u32::try_from(s.opening?).expect("few menus") - 1;
                    Some(MenuRef { titleset, menu })
                });
            break (titlesets, entries, opening);
        }
    };
    let entry = entries[&disc.entry];

    let mut first_play = Vec::new();
    if let (Some(allocation), Some(code)) = (&allocation, &code) {
        first_play.extend(allocation.initialise().into_iter().map(Command::Set));
        for v in &disc.variables {
            if let Life::Local(list) = &v.life
                && list.contains(&disc.entry)
            {
                first_play.extend(code.reset(v.id));
            }
        }
    }
    first_play.push(Command::JumpMenu(opening.unwrap_or(entry)));
    check_commands(Pgc::FirstPlay, instructions(&first_play, None), limits)?;
    let gprms_used = match &allocation {
        None => Vec::new(),
        Some(a) => ProgramRegister::all()
            .iter()
            .chain(a.state_gprms().iter())
            .collect::<BTreeSet<u8>>()
            .into_iter()
            .collect(),
    };
    let key = |screen: SceneId| Some(Command::JumpMenu(entries[&screen]));
    let remote = if remote {
        RemoteKeys {
            title: key(SceneId::TITLE_MENU),
            menu: key(SceneId::PAUSE_MENU),
            r#return: None,
        }
    } else {
        RemoteKeys {
            title: Some(Command::JumpMenu(entry)),
            menu: Some(Command::JumpMenu(entry)),
            r#return: None,
        }
    };
    Ok(CompiledDisc {
        standard,
        first_play,
        remote,
        titlesets,
        gprms_used,
        screens: screen_stills,
    })
}

/// The menus of the screen `scene` of `disc`, whose first item is the one selected.
fn screen_menus<'a>(
    scene: &'a Scene,
    disc: &'a Disc,
    code: Option<Code<'a>>,
    limits: &'a Limits,
    standard: VideoStandard,
) -> Result<SceneMenus<'a>, CompileError> {
    let first = first_selected(scene);
    screen_menus_with(scene, disc, code, limits, standard, &first)
}

/// The overrides that select a screen's first item on entry.
fn first_selected(scene: &Scene) -> SceneOverrides {
    SceneOverrides {
        default: Some(scene.buttons[0].id),
        ..SceneOverrides::default()
    }
}

/// The menus of the screen `scene` of `disc`, laid out with `overrides`.
fn screen_menus_with<'a>(
    scene: &'a Scene,
    disc: &'a Disc,
    code: Option<Code<'a>>,
    limits: &'a Limits,
    standard: VideoStandard,
    overrides: &SceneOverrides,
) -> Result<SceneMenus<'a>, CompileError> {
    let geometry = FrameGeometry::new(scene.source_size, standard).map_err(|source| {
        CompileError::EmptyStill {
            scene: scene.id,
            source,
        }
    })?;
    let layout = layout_with(scene, overrides)?;
    SceneMenus::build(
        scene, disc, code, limits, &layout, overrides, &geometry, None, None,
    )
}

/// `command` with its provisional jump made real, for a scene whose menus start at
/// menu `first` of `titleset`.
fn resolve(
    command: Command,
    titleset: u32,
    first: u32,
    entries: &BTreeMap<SceneId, MenuRef>,
) -> Command {
    match command {
        Command::JumpMenu(to) if to.titleset == LOCAL => Command::JumpMenu(MenuRef {
            titleset,
            menu: first + to.menu - 1,
        }),
        Command::JumpMenu(to) if to.titleset == ENTER => {
            Command::JumpMenu(entries[&SceneId(to.menu)])
        }
        other => other,
    }
}

/// Where each scene's menus go, given how many each has (`weights`, in scene ID
/// order): the titleset (from 1) and the number of its first menu there. The scenes
/// are split over as few titlesets as the limits allow, keeping `reserve` menus of each
/// free, each taking scenes in order up to an even share of the menus (or fewer, if
/// the next scene does not fit), the larger shares first, and the last the rest.
fn place(
    weights: &[usize],
    bytes: &[u64],
    limits: &Limits,
    reserve: usize,
) -> Result<Vec<(u32, u32)>, CompileError> {
    let total: usize = weights.iter().sum();
    let total_bytes: u64 = bytes.iter().sum();
    let byte_cap = limits.menu_vob_bytes;
    let cap = limits.menus_per_titleset.saturating_sub(reserve);
    let too_many = || CompileError::TooManyMenus {
        menus: total,
        menus_per_titleset: limits.menus_per_titleset,
        titlesets: limits.titlesets,
    };
    if cap == 0 || weights.iter().any(|&w| w > cap) {
        return Err(too_many());
    }
    let fewest = total
        .div_ceil(cap)
        .max(usize::try_from(total_bytes.div_ceil(byte_cap.max(1))).unwrap_or(usize::MAX))
        .max(1);
    for count in fewest..=limits.titlesets {
        let (base, extra) = (total / count, total % count);
        let mut places = Vec::with_capacity(weights.len());
        let (mut titleset, mut size, mut placed, mut share) = (1usize, 0usize, 0usize, 0usize);
        let mut filled = 0u64;
        share += base + usize::from(extra > 0);
        let mut fits = true;
        for (&w, &b) in weights.iter().zip(bytes) {
            // Move on once this titleset has its share, or has no room for the scene
            // (in menus or in bytes), unless it is the last.
            let full = size + w > cap || filled + b > byte_cap;
            if titleset < count && size > 0 && (placed + w > share || full) {
                titleset += 1;
                size = 0;
                filled = 0;
                share += base + usize::from(titleset <= extra);
            }
            if size + w > cap || filled + b > byte_cap {
                fits = false;
                break;
            }
            let first = u32::try_from(size + 1).expect("menus per titleset fit a u32");
            places.push((u32::try_from(titleset).expect("few titlesets"), first));
            size += w;
            filled += b;
            placed += w;
        }
        if fits {
            return Ok(places);
        }
    }
    Err(too_many())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_titleset_without_room_for_the_next_scene_leaves_it_to_the_next() {
        // The second titleset's share would take the second scene of 10 menus after
        // the 3, 2 and 1 before it: it moves on instead.
        let limits = Limits {
            menus_per_titleset: 10,
            titlesets: 6,
            ..Limits::DVDAUTHOR
        };
        let places = place(&[1, 10, 3, 2, 1, 10, 3, 10], &[0; 8], &limits, 0).unwrap();
        let mut sizes = BTreeMap::<u32, usize>::new();
        for (&(t, _), w) in places.iter().zip([1, 10, 3, 2, 1, 10, 3, 10]) {
            *sizes.entry(t).or_default() += w;
        }
        assert!(sizes.values().all(|&n| n <= 10), "{sizes:?}");
        assert!(sizes.len() <= 6);
    }
}
