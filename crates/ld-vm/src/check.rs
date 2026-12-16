//! Reachability checks: explore the menu program breadth first from first play and
//! report what cannot be reached or left.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[allow(
    clippy::disallowed_types,
    reason = "the exploration's hash sets and maps are only looked up, or iterated into sorted lists"
)]
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;

use ld_compile::enter_code::{ACCUMULATORS, typed_words};
use ld_compile::savecode::SYMBOLS_PER_WORD;
use ld_compile::{
    Command, CompiledDisc, GPRMS, Gprms, Menu, MenuButton, MenuRef, Operand, ProgramRegister, Set,
    SetOp,
};
use ld_ir::{ButtonId, MediaRef, SceneId};
use serde::Serialize;
use thiserror::Error;

use crate::machine::{Bits, Fault, Key, Note, Origin, Recall, Registers, State, Taint, Vm};

mod components;
mod hasher;

/// What refers to a button by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "link", rename_all = "snake_case")]
pub enum Link {
    /// The menu's default button.
    Default,
    /// An arrow key pressed on a button.
    Arrow {
        /// The button the key is pressed on.
        button: u32,
        /// The key.
        key: Key,
    },
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Link::Default => f.write_str("the default button"),
            Link::Arrow { button, key } => write!(f, "{key} from button {button}"),
        }
    }
}

/// Something wrong with the navigation of a compiled disc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Finding {
    /// The first-play commands show no menu, so nothing can be reached.
    NoStart,
    /// A command jumps to a menu the disc does not have.
    DanglingCommand {
        /// Where the command is.
        from: Origin,
        /// The menu it jumps to.
        target: MenuRef,
    },
    /// A menu's default button or an arrow key selects a button the menu does not have.
    MissingButton {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
        /// What selects the button.
        from: Link,
        /// The missing button's number.
        number: u32,
    },
    /// Entering a menu runs commands that jump round in a circle, so no menu is shown.
    JumpLoop {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// No sequence of key presses from first play shows the menu.
    UnreachableMenu {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// No sequence of key presses from first play shows or enters the menu, though
    /// other menus of its scene are shown or entered: a look (still and buttons), or a
    /// chain of commands, that the scene's state, or the values the exploration
    /// tried, never call for.
    UnusedMenu {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// The arrow keys cannot select the button starting from the menu's default
    /// button.
    UnreachableButton {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
        /// The button's number.
        button: u32,
    },
    /// No button the arrow keys can select leads to another menu, so only the remote's
    /// menu keys leave the menu.
    NoWayOut {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// The pre commands of a chain of commands only run past the end of its program
    /// chain without a jump, so play stops on a menu with nothing to show.
    RunsPastEnd {
        /// The chain.
        menu: MenuRef,
        /// The scene of the chain.
        scene: SceneId,
    },
    /// A command reads a register the program has not written, other than those it
    /// keeps game state in (which start at 0 by design).
    UnwrittenRead {
        /// Where the command is.
        from: Origin,
        /// The command's position in its list, counted from 1.
        command: usize,
        /// The register.
        gprm: u8,
    },
    /// Register arithmetic gives a result outside 0 to `0xffff`, or divides by 0, so
    /// the player brings it back into the range: the program's arithmetic is never
    /// meant to reach the ends of the range.
    Overflow {
        /// Where the command is.
        from: Origin,
        /// The command's position in its list, counted from 1.
        command: usize,
        /// The register written.
        gprm: u8,
    },
    /// A key press reads register bits the exploration was told no play from the
    /// menu's scene reads before writing them ([`Options::dead`]), or leaves their
    /// value where play goes on to read it, or enters an [`Area`] (or depends on its
    /// bits) and, pressed with another value the area's bits hold outside it, leads to
    /// a state the exploration did not follow: so states it took as one may differ.
    DeadRead {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// The exploration, with the state taken apart by [`Component`]s, reached the menu,
    /// but the search for play on the machine that shows it found none: the menu may
    /// be for a combination of values no play gives. Its path is the way the
    /// exploration found, which need not show it.
    UnconfirmedMenu {
        /// The menu.
        menu: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
    },
    /// The exploration stopped at the most states it may visit, so states, and the
    /// findings in them, may be missing.
    StateBound {
        /// The most states the exploration visits.
        states: usize,
    },
}

impl Finding {
    /// The kind of finding.
    pub fn kind(&self) -> FindingKind {
        match self {
            Finding::NoStart => FindingKind::NoStart,
            Finding::DanglingCommand { .. } => FindingKind::DanglingCommand,
            Finding::MissingButton { .. } => FindingKind::MissingButton,
            Finding::JumpLoop { .. } => FindingKind::JumpLoop,
            Finding::UnreachableMenu { .. } => FindingKind::UnreachableMenu,
            Finding::UnusedMenu { .. } => FindingKind::UnusedMenu,
            Finding::UnreachableButton { .. } => FindingKind::UnreachableButton,
            Finding::NoWayOut { .. } => FindingKind::NoWayOut,
            Finding::RunsPastEnd { .. } => FindingKind::RunsPastEnd,
            Finding::UnwrittenRead { .. } => FindingKind::UnwrittenRead,
            Finding::Overflow { .. } => FindingKind::Overflow,
            Finding::DeadRead { .. } => FindingKind::DeadRead,
            Finding::UnconfirmedMenu { .. } => FindingKind::UnconfirmedMenu,
            Finding::StateBound { .. } => FindingKind::StateBound,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::NoStart => f.write_str("the first-play commands show no menu"),
            Finding::DanglingCommand { from, target } => {
                write!(f, "{from} jumps to {target}, which does not exist")
            }
            Finding::MissingButton {
                menu,
                scene,
                from,
                number,
            } => write!(
                f,
                "{menu} ({scene}): {from} selects button {number}, which does not exist"
            ),
            Finding::JumpLoop { menu, scene } => write!(
                f,
                "{menu} ({scene}): the commands run on entering it jump round in a circle"
            ),
            Finding::UnreachableMenu { menu, scene } => {
                write!(f, "{menu} ({scene}) cannot be reached from first play")
            }
            Finding::UnusedMenu { menu, scene } => write!(
                f,
                "{menu} ({scene}) is for a state of the scene that play from first play \
                 never gives"
            ),
            Finding::UnreachableButton {
                menu,
                scene,
                button,
            } => write!(
                f,
                "{menu} ({scene}): button {button} cannot be selected with the arrow keys"
            ),
            Finding::NoWayOut { menu, scene } => write!(
                f,
                "{menu} ({scene}) has no button that leads to another menu"
            ),
            Finding::RunsPastEnd { menu, scene } => write!(
                f,
                "{menu} ({scene}): its commands run past the end without a jump"
            ),
            Finding::UnwrittenRead {
                from,
                command,
                gprm,
            } => write!(
                f,
                "command {command} of {from} reads g{gprm} before the program writes it"
            ),
            Finding::Overflow {
                from,
                command,
                gprm,
            } => write!(
                f,
                "command {command} of {from} takes g{gprm} out of range or divides by 0"
            ),
            Finding::DeadRead { menu, scene } => write!(
                f,
                "{menu} ({scene}): a key press reads register bits taken as dead there"
            ),
            Finding::UnconfirmedMenu { menu, scene } => write!(
                f,
                "{menu} ({scene}) is reached with values taken apart, but no play found \
                 shows it"
            ),
            Finding::StateBound { states } => {
                write!(f, "the exploration stopped after {states} states")
            }
        }
    }
}

/// A kind of [`Finding`], for allowing all findings of that kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// [`Finding::NoStart`].
    NoStart,
    /// [`Finding::DanglingCommand`].
    DanglingCommand,
    /// [`Finding::MissingButton`].
    MissingButton,
    /// [`Finding::JumpLoop`].
    JumpLoop,
    /// [`Finding::UnreachableMenu`].
    UnreachableMenu,
    /// [`Finding::UnusedMenu`].
    UnusedMenu,
    /// [`Finding::UnreachableButton`].
    UnreachableButton,
    /// [`Finding::NoWayOut`].
    NoWayOut,
    /// [`Finding::RunsPastEnd`].
    RunsPastEnd,
    /// [`Finding::UnwrittenRead`].
    UnwrittenRead,
    /// [`Finding::Overflow`].
    Overflow,
    /// [`Finding::DeadRead`].
    DeadRead,
    /// [`Finding::UnconfirmedMenu`].
    UnconfirmedMenu,
    /// [`Finding::StateBound`].
    StateBound,
}

impl FindingKind {
    /// Every kind.
    pub const ALL: [FindingKind; 14] = [
        FindingKind::NoStart,
        FindingKind::DanglingCommand,
        FindingKind::MissingButton,
        FindingKind::JumpLoop,
        FindingKind::UnreachableMenu,
        FindingKind::UnusedMenu,
        FindingKind::UnreachableButton,
        FindingKind::NoWayOut,
        FindingKind::RunsPastEnd,
        FindingKind::UnwrittenRead,
        FindingKind::Overflow,
        FindingKind::DeadRead,
        FindingKind::UnconfirmedMenu,
        FindingKind::StateBound,
    ];

    /// The kind's name, as in the JSON report.
    pub fn name(self) -> &'static str {
        match self {
            FindingKind::NoStart => "no_start",
            FindingKind::DanglingCommand => "dangling_command",
            FindingKind::MissingButton => "missing_button",
            FindingKind::JumpLoop => "jump_loop",
            FindingKind::UnreachableMenu => "unreachable_menu",
            FindingKind::UnusedMenu => "unused_menu",
            FindingKind::UnreachableButton => "unreachable_button",
            FindingKind::NoWayOut => "no_way_out",
            FindingKind::RunsPastEnd => "runs_past_end",
            FindingKind::UnwrittenRead => "unwritten_read",
            FindingKind::Overflow => "overflow",
            FindingKind::DeadRead => "dead_read",
            FindingKind::UnconfirmedMenu => "unconfirmed_menu",
            FindingKind::StateBound => "state_bound",
        }
    }
}

impl fmt::Display for FindingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A name that is not the name of a [`FindingKind`].
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("unknown finding kind `{0}`")]
pub struct ParseFindingKindError(pub String);

impl FromStr for FindingKind {
    type Err = ParseFindingKindError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        FindingKind::ALL
            .into_iter()
            .find(|k| k.name() == s)
            .ok_or_else(|| ParseFindingKindError(s.to_owned()))
    }
}

/// The most states [`check`] visits by default.
pub const DEFAULT_MAX_STATES: usize = 10_000_000;

/// What the checks let through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Scenes meant to be the end of the game: their menus may have no way out.
    pub end_screens: BTreeSet<SceneId>,
    /// Kinds of finding that are reported but do not fail the checks.
    pub allow: BTreeSet<FindingKind>,
    /// The most states the exploration visits; past it, it stops with a
    /// [`Finding::StateBound`].
    pub max_states: usize,
    /// Registers whose values do not tell states apart: a state that differs from one
    /// visited only in them is not visited again, so the values first met stand for
    /// all the others. By default, the registers a save code is typed into
    /// ([`ProgramRegister::SaveCode`] and [`ProgramRegister::SaveCodeRest`]), as the codes a keypad can take are far too many to try one
    /// by one: the exploration types one code at each step of the keypad.
    pub untracked: Gprms,
    /// Codes the exploration types besides the one it samples, each as the values of
    /// its symbols: on the keypads, the values of the save code's registers that a
    /// prefix of one of these leaves tell states apart. One code for each checkpoint
    /// reaches every checkpoint.
    pub codes: Vec<Vec<u8>>,
    /// Whether the keypads and the "code not recognised" screen are explored once,
    /// whatever the game state they are entered in: typing a code reads no register
    /// of the game, and backing out goes back to a state already visited, so the
    /// game's registers do not tell states apart there (the save code's registers do,
    /// as above). Otherwise each is explored once for every state the Title key is
    /// pressed in.
    pub keypad_once: bool,
    /// Register bits, by scene, that no play from the scene reads before writing them
    /// (the state of other scenes, which play resets on entering them): states that
    /// differ only in them are not told apart. The disc's own screens take the bits of
    /// the scene play was last in, as the scene register says. A key press that reads
    /// them anyway is a [`Finding::DeadRead`]. None by default.
    pub dead: BTreeMap<SceneId, Bits>,
    /// Parts of the game explored apart, each with its frame: see [`Region`]. None by
    /// default.
    pub regions: Vec<Region>,
    /// The frame of the disc's own screens: the register bits they leave alone but for
    /// going back to the game. Shown from a scene outside every region, they are
    /// explored once for every value of the frame; shown from a region whose frame
    /// this holds, as a way through them and back that is a move of the region (see
    /// [`Region`]). None by default.
    pub screen_frame: Bits,
    /// Whether states are told apart by menu rather than by the button selected: a
    /// state stands for every state of its menu with the same registers and a button
    /// the arrow keys select from its own and select it back, and the exploration
    /// presses Enter on each button the arrow keys select. Off by default.
    pub by_menu: bool,
    /// Parts of the game outside every region whose scenes alone read and change some
    /// register bits kept for the whole game: see [`Area`]. None by default; at most
    /// 64 are taken.
    pub areas: Vec<Area>,
    /// The parts of the game's state explored apart from one another: see
    /// [`Component`]. When there are some, the exploration takes the state apart by
    /// them and the dead bits alone, and leaves out [`Options::regions`],
    /// [`Options::areas`] and [`Options::screen_frame`]. None by default.
    pub components: Vec<Component>,
}

/// Register bits whose values the exploration keeps apart from the rest of the state:
/// a variable, say, or a few that play changes together.
///
/// States are told apart without the bits of any component. For each state followed
/// and each component its menu keeps, the exploration keeps the values its bits take
/// there, and a key press is made with every value kept there of the components it
/// reads, as the machine follows the bits it reads and the bits it makes its result
/// from: a press that reads none is made once, and one that reads a component again
/// with each new value that reaches its state. The values flow along the presses: a
/// press passes on to the state it leads to the values that hold the bits it read as
/// its own did, changed as it changed its own in place. So each component is explored
/// once for every value that reaches a state, rather than once for every value of
/// every other: the states followed stand for every combination of the values kept
/// there, which takes in every state play reaches. A combination no play gives can
/// only add states, and the menus they show are kept although no play may show them;
/// the paths are confirmed on the machine (see [`check`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Component {
    /// The bits.
    pub bits: Bits,
    /// The scenes whose menus keep the bits, or `None` for every scene: elsewhere the
    /// bits are dead ([`Options::dead`]).
    pub scenes: Option<BTreeSet<SceneId>>,
}

/// Scenes that alone read and change some register bits, which keep their value while
/// play is elsewhere: the state of a puzzle, say, among the scenes of its area.
///
/// Outside the area, the bits do not tell states apart, so its states are not
/// multiplied by those of other areas. Their value is not lost: the exploration keeps
/// the values they hold outside the area, and each key press that enters the area
/// from outside, or depends on the bits there, as the machine follows them bit by bit,
/// is pressed again at the end with each of those values in their place. Each must
/// lead to a state already explored, or the press is a [`Finding::DeadRead`]: so the
/// states the exploration visits are those of play, and it misses none. This holds
/// when play in the area can give its bits each value they leave the area with, and
/// come back to where it entered: when a puzzle can be set to any of its positions
/// from within its own scenes.
///
/// The area's scenes must lie outside every [`Region`], and the bits must be in the
/// frame of every region and of the screens ([`Options::screen_frame`]), so that the
/// regions and screens neither read nor change them: the screens shown from the
/// area's scenes tell states apart by them.
///
/// Or the area's scenes lie within one region, and its bits are the region's own
/// state (an age's puzzle, say, which play resets on entering the age), in no frame
/// but the screens'. Then the bits tell apart neither the region's states outside
/// the area nor the screens' entries, and the region's moves that enter the area, or
/// depend on its bits, are pressed again at the end with each value the bits hold in
/// the region outside the area: each must be a move to a state the region's moves
/// lead to from every entry into the region they lead to the state pressed in from,
/// so that the ways out of the region are replayed from there with every frame.
///
/// Such an area may have *keys*: bits outside it, which tell states apart everywhere,
/// that summarise its bits (a panel's flag that a control is at the answer, which the
/// panel's check reads). Each value of the area's bits is noted with the keys it is
/// met with, and its moves are pressed again only with the values met with the keys
/// of the state pressed in. Of the keys given, those count that the region's moves
/// change only from the area's scenes: there play changes the summary with the bits,
/// and elsewhere the summary keeps the value it was left with; a move from outside
/// the area pressed again with another value must leave them as it does with its
/// own, or it is a [`Finding::DeadRead`].
///
/// A variable kept only in some scenes may share its place in the registers with one
/// kept only in others. Where some of the area's bits hold such another variable (a
/// lever of another part of the age, say), they are that variable's: there they tell
/// states apart, and are neither read nor kept as the area's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// The scenes.
    pub scenes: BTreeSet<SceneId>,
    /// The bits.
    pub bits: Bits,
    /// The keys that may summarise the bits; none for an area outside every region.
    pub keys: Bits,
    /// The scenes outside the area where some of its bits hold another variable, with
    /// those bits.
    pub elsewhere: BTreeMap<SceneId, Bits>,
}

/// A part of the game the exploration explores once for all the values of some
/// register bits, its *frame*, that play in it neither reads nor changes: the state of
/// the rest of the game, say, while play is in a part that resets its own state on
/// entry.
///
/// A state of the region is told apart from others without its frame. From each new
/// one, the exploration follows the key presses that keep the frame as it is and
/// depend on nothing in it, as the machine follows them bit by bit: the region's
/// moves. Any other key press is a way out. Each time play enters the region with a frame not met
/// before, the ways out the region's moves lead to from there are replayed with that
/// frame: so the region's states are explored once, and what play does past them for
/// every frame, as if every frame had been explored. A way out whose result does not
/// depend on the frame is followed once.
///
/// The disc's own screens shown from the region (play was last in one of its scenes,
/// as the scene register says) belong to it, unless their frame
/// ([`Options::screen_frame`]) holds the region's. Then they are explored apart, once
/// for each value of what they read (the scene register and the save code's state,
/// say), not once for every state of the region: a key press that shows them from a
/// region state is followed through each of their ways out, replayed with that state's
/// frame bits; each that leads back into the region keeping its frame, as the machine
/// follows it bit by bit, makes the way there and back a move of the region. If one
/// does not, the key press is a way out of the region.
///
/// A region may have *loose* bits: the bits of an [`Area`] outside every region whose
/// scenes are the region's (a puzzle of the island, say). Then the entries into the
/// region are not told apart by them: an entry whose state, but for its frame, is one
/// the region's moves lead to from an entry met before and lead back from to it (the
/// puzzle set to another position, which play can set it to and back from where it
/// entered) is taken as that entry, whose ways out are replayed with its frame. Any
/// other entry is explored as a new one. The paths into the region are found again
/// by the region's moves from the state each entry was in.
///
/// A region of *walks* (the scenes of the island that read none of its state, say)
/// takes its entries so too, though it has no loose bits: an entry is the region
/// state it is, which stands for every state the region's moves lead to from it and
/// back, so the walks are explored once and their ways out replayed once for each
/// such part of them and each frame met, whichever scene play enters them by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The scenes.
    pub scenes: BTreeSet<SceneId>,
    /// The frame.
    pub frame: Bits,
    /// The loose bits; none for a region whose entries are told apart by all their
    /// bits but the frame's.
    pub loose: Bits,
    /// Whether the region is one of walks, whose entries are taken as the part of
    /// the region's moves they are in, as with loose bits.
    pub walks: bool,
}

/// The registers a save code is typed into.
fn accumulators() -> Gprms {
    Gprms::NONE
        .with(ProgramRegister::SaveCode.gprm())
        .with(ProgramRegister::SaveCodeRest.gprm())
}

impl Default for Options {
    fn default() -> Self {
        Options {
            end_screens: BTreeSet::new(),
            allow: BTreeSet::new(),
            max_states: DEFAULT_MAX_STATES,
            untracked: accumulators(),
            codes: Vec::new(),
            keypad_once: true,
            dead: BTreeMap::new(),
            regions: Vec::new(),
            screen_frame: [0; GPRMS as usize],
            by_menu: false,
            areas: Vec::new(),
            components: Vec::new(),
        }
    }
}

/// What a menu shows, for telling apart the menus of a scene with more than one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Look {
    /// The still.
    pub still: MediaRef,
    /// The IR buttons shown, in button number order.
    pub buttons: Vec<ButtonId>,
}

/// A sequence of key presses from first play that shows a menu: the shortest, unless
/// the exploration took the state apart (see [`check`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MenuPath {
    /// The menu.
    pub menu: MenuRef,
    /// The scene of the menu.
    pub scene: SceneId,
    /// What the menu shows, if its scene has menus that show other things (the
    /// variant of the scene it is).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The keys, first pressed first; empty for the menu first play shows.
    pub keys: Vec<Key>,
    /// The registers once the keys are pressed, if the program uses any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gprms: Option<[u16; GPRMS as usize]>,
    /// Whether no play was found that shows the menu
    /// ([`Finding::UnconfirmedMenu`]): the keys are then the way the exploration
    /// found, which need not show it, and the registers those it explored the menu
    /// with.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unconfirmed: bool,
}

/// The result of checking a compiled disc.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    /// The menu shown when the disc is inserted, if any.
    pub start: Option<MenuRef>,
    /// The shortest key sequence to every reachable menu, in menu order.
    pub paths: Vec<MenuPath>,
    /// The number of states the exploration visited.
    pub states: usize,
    /// The findings that fail the checks, in a fixed order.
    pub findings: Vec<Finding>,
    /// The findings of an allowed kind, in a fixed order.
    pub allowed: Vec<Finding>,
}

impl Report {
    /// Whether no finding fails the checks.
    pub fn passed(&self) -> bool {
        self.findings.is_empty()
    }

    /// The report as pretty-printed JSON with object keys in sorted order and a
    /// trailing newline.
    pub fn to_json(&self) -> String {
        // Going through `Value` sorts the keys: its maps are ordered by key.
        let value = serde_json::to_value(self).expect("a report always serialises");
        let mut text = serde_json::to_string_pretty(&value).expect("a Value always serialises");
        text.push('\n');
        text
    }

    /// The shortest paths as text, one menu per line, for trying them on a player:
    /// `titleset 1 menu 2 (scene 20): Down Enter`. The menu of a scene with several
    /// looks names its variant by the start of its still's hash and the IR buttons it
    /// shows: `titleset 1 menu 3 (scene 10, still 0b0b0b0b0b0b, buttons 0 1 2): Enter`.
    pub fn paths_text(&self) -> String {
        let mut text = String::new();
        for path in &self.paths {
            let keys: Vec<&str> = path.keys.iter().map(|k| k.name()).collect();
            let keys = if keys.is_empty() {
                "(first play)".to_owned()
            } else {
                keys.join(" ")
            };
            let look = match &path.look {
                None => String::new(),
                Some(look) => {
                    let hash = look.still.hash.to_string();
                    let buttons: Vec<String> =
                        look.buttons.iter().map(|b| b.0.to_string()).collect();
                    format!(", still {}, buttons {}", &hash[..12], buttons.join(" "))
                }
            };
            let unconfirmed = if path.unconfirmed {
                " (unconfirmed)"
            } else {
                ""
            };
            text.push_str(&format!(
                "titleset {} menu {} ({}{look}): {keys}{unconfirmed}\n",
                path.menu.titleset, path.menu.menu, path.scene
            ));
        }
        text
    }
}

/// Checks the navigation of `disc`:
///
/// - every command jumps to a menu that exists, and every default button and arrow
///   key selects a button that exists;
/// - first play shows a menu, and every menu can be shown (or, for a chain of
///   commands only, entered) by pressing keys from there;
/// - on every menu, the arrow keys can select every button starting from the default
///   one;
/// - every menu, other than those of `options.end_screens`, has a button the arrow
///   keys can select that leads to another menu;
/// - no chain of commands only runs past its end, no command reads a register the
///   program has not written, and no register arithmetic leaves the range of a
///   register.
///
/// The exploration is breadth first over (menu, selected button, registers) states,
/// trying the keys in [`Key::ALL`] order, so each path is a shortest one and the same
/// disc always gives the same paths. With [`Options::by_menu`], [`Options::regions`]
/// or a screen frame, a path is the arrow keys and presses of the way the exploration
/// found, played out: it is still the same on every run, but may not be the shortest. It only visits register values the program
/// produces from first play, up to `options.max_states` states, and does not tell
/// states apart by the values of `options.untracked`.
pub fn check(disc: &CompiledDisc, options: &Options) -> Report {
    check_confirming(disc, options, |_| true)
}

/// Checks `disc` as [`check`] does, but with the state taken apart by components
/// ([`Options::components`]) looks for play on the machine that shows each menu (the
/// witness search) only if `confirm` asks for it, given the report without it, in which
/// every path is the way the exploration found and is unconfirmed. Only the paths and
/// the [`Finding::UnconfirmedMenu`] findings differ: a caller that needs only which
/// menus the exploration reached (to leave out the others, say) is spared the search.
/// Without components there is no search to ask for, and `confirm` is given the
/// report once the exploration is done.
pub fn check_confirming(
    disc: &CompiledDisc,
    options: &Options,
    confirm: impl FnOnce(&Report) -> bool,
) -> Report {
    let vm = Vm::new(disc);
    let mut found = BTreeSet::new();
    check_targets(disc, &mut found);
    let mut confirm = Some(confirm);
    let (explored, noted) = Explorer::new(vm, options).run(&mut |explored, noted| {
        let mut found = found.clone();
        found.extend(noted.iter().cloned());
        let report = report(disc, &vm, options, explored, found);
        confirm.take().is_some_and(|confirm| confirm(&report))
    });
    found.extend(noted);
    let done = report(disc, &vm, options, &explored, found);
    if let Some(confirm) = confirm.take() {
        confirm(&done);
    }
    done
}

/// The report of the exploration `explored` of `disc`, which found `found` on the way.
fn report(
    disc: &CompiledDisc,
    vm: &Vm<'_>,
    options: &Options,
    explored: &Explored,
    mut found: BTreeSet<Finding>,
) -> Report {
    let stateless = disc.gprms_used.is_empty();
    if explored.start == Err(Fault::NoStart) {
        found.insert(Finding::NoStart);
    }
    // The scenes play reaches: a menu shown, or a chain of commands only entered.
    let entered_chains = explored
        .entered
        .iter()
        .filter(|&&at| disc.menu(at).is_some_and(|m| !m.is_shown()));
    let shown_scenes: BTreeSet<SceneId> = explored
        .shown
        .keys()
        .chain(entered_chains)
        .map(|&at| disc.menu(at).expect("reached menus exist").scene)
        .collect();
    for (menu, m) in disc.menus() {
        let scene = m.scene;
        // Without registers, entering a menu always runs the same way, so a loop is
        // found even where no key leads.
        if stateless
            && !m.pre.is_empty()
            && matches!(vm.enter(vm.power_on(), menu), Err(Fault::JumpLoop(_)))
        {
            found.insert(Finding::JumpLoop { menu, scene });
        }
        let reached = if m.is_shown() {
            explored.shown.contains_key(&menu)
        } else {
            explored.entered.contains(&menu)
        };
        if !reached {
            found.insert(if shown_scenes.contains(&scene) {
                Finding::UnusedMenu { menu, scene }
            } else {
                Finding::UnreachableMenu { menu, scene }
            });
        }
        if !m.is_shown() {
            // A chain of commands only is never shown.
            continue;
        }
        if m.buttons.is_empty() {
            // A chain of clips goes on when they end.
            let plays_on = m.plays_clips()
                && (!reached
                    || explored.way_out.contains(&menu)
                    || explored.shown.get(&menu).is_some_and(|&node| {
                        vm.press(explored.nodes[node].state, Key::Wait)
                            .is_ok_and(|s| s.menu != menu)
                    }));
            if !plays_on && !options.end_screens.contains(&scene) {
                found.insert(Finding::NoWayOut { menu, scene });
            }
            continue;
        }
        if m.button(m.default_button).is_none() {
            // Reported as a missing button; nothing can be selected to go further.
            continue;
        }
        let selectable = selectable(m);
        for b in &m.buttons {
            if !selectable.contains(&b.number) {
                found.insert(Finding::UnreachableButton {
                    menu,
                    scene,
                    button: b.number,
                });
            }
        }
        let way_out = if reached {
            // A menu the exploration reached but stopped before leaving (at its bound)
            // is tried from the state it was first shown in.
            explored.way_out.contains(&menu)
                || explored.shown.get(&menu).is_some_and(|&node| {
                    let state = explored.nodes[node].state;
                    selectable.iter().any(|&button| {
                        vm.press(State { button, ..state }, Key::Enter)
                            .is_ok_and(|s| s.menu != menu)
                    })
                })
        } else if stateless {
            selectable.iter().any(|&button| {
                let state = State {
                    menu,
                    button,
                    registers: vm.power_on(),
                };
                vm.press(state, Key::Enter).is_ok_and(|s| s.menu != menu)
            })
        } else {
            // What the buttons of a menu no key leads to do depends on registers no
            // play gives; the menu is reported as unreachable.
            true
        };
        if !way_out && !options.end_screens.contains(&scene) {
            found.insert(Finding::NoWayOut { menu, scene });
        }
    }

    let paths = explored
        .shown
        .iter()
        .map(|(&menu, &node)| {
            let m = disc.menu(menu).expect("reached menus exist");
            let (keys, state, confirmed) = match &explored.found {
                Some(found) => found[&menu].clone(),
                // Not looked for: the way the exploration by components found.
                None if explored.components => {
                    let keys = components::Graph::steps(&explored.nodes, vm, node);
                    (keys, explored.nodes[node].state, false)
                }
                None => {
                    let (keys, state) = explored.path(vm, node);
                    (keys, state, true)
                }
            };
            MenuPath {
                menu,
                scene: m.scene,
                look: look(disc, menu),
                keys,
                gprms: (!stateless).then_some(state.registers.gprms),
                unconfirmed: !confirmed,
            }
        })
        .collect::<Vec<MenuPath>>();
    for path in paths.iter().filter(|p| p.unconfirmed) {
        found.insert(Finding::UnconfirmedMenu {
            menu: path.menu,
            scene: path.scene,
        });
    }
    let (allowed, findings) = found
        .into_iter()
        .partition(|f| options.allow.contains(&f.kind()));
    Report {
        start: explored.start.ok().map(|s| s.menu),
        paths,
        states: explored.nodes.len(),
        findings,
        allowed,
    }
}

/// What menu `at` shows, if another menu of its scene shows something else.
fn look(disc: &CompiledDisc, at: MenuRef) -> Option<Look> {
    let menu = disc.menu(at)?;
    let look_of = |m: &Menu| {
        m.still.map(|still| Look {
            still,
            buttons: m.buttons.iter().map(|b| b.source).collect(),
        })
    };
    let this = look_of(menu)?;
    let several = disc
        .menus()
        .any(|(_, m)| m.scene == menu.scene && look_of(m).is_some_and(|l| l != this));
    several.then_some(this)
}

/// Adds a finding for every command that jumps to a missing menu and every link to a
/// missing button.
fn check_targets(disc: &CompiledDisc, found: &mut BTreeSet<Finding>) {
    let mut command = |from: Origin, command: &Command| {
        let Command::JumpMenu(target) = *command else {
            return;
        };
        if disc.menu(target).is_none() {
            found.insert(Finding::DanglingCommand { from, target });
        }
    };
    for c in &disc.first_play {
        command(Origin::FirstPlay, c);
    }
    let remote = &disc.remote;
    for (key, c) in [
        (Key::Title, &remote.title),
        (Key::Menu, &remote.menu),
        (Key::Return, &remote.r#return),
    ] {
        if let Some(c) = c {
            command(Origin::Remote { key }, c);
        }
    }
    for (menu, m) in disc.menus() {
        for c in &m.pre {
            command(Origin::Pre { menu }, c);
        }
        for c in &m.post {
            command(Origin::Post { menu }, c);
        }
        for b in &m.buttons {
            for c in &b.commands() {
                command(
                    Origin::Button {
                        menu,
                        button: b.number,
                    },
                    c,
                );
            }
        }
    }

    for (menu, m) in disc.menus() {
        let mut link = |from: Link, number: u32| {
            if m.button(number).is_none() {
                found.insert(Finding::MissingButton {
                    menu,
                    scene: m.scene,
                    from,
                    number,
                });
            }
        };
        if !m.buttons.is_empty() {
            link(Link::Default, m.default_button);
        }
        for b in &m.buttons {
            for (key, to) in [
                (Key::Up, b.up),
                (Key::Down, b.down),
                (Key::Left, b.left),
                (Key::Right, b.right),
            ] {
                link(
                    Link::Arrow {
                        button: b.number,
                        key,
                    },
                    to,
                );
            }
        }
    }
}

/// The buttons of `menu` the arrow keys can select, starting from its default button.
fn selectable(menu: &Menu) -> BTreeSet<u32> {
    let mut seen = BTreeSet::from([menu.default_button]);
    let mut queue = VecDeque::from([menu.default_button]);
    while let Some(number) = queue.pop_front() {
        let b = menu
            .button(number)
            .expect("only existing buttons are queued");
        for to in [b.up, b.down, b.left, b.right] {
            if menu.button(to).is_some() && seen.insert(to) {
                queue.push_back(to);
            }
        }
    }
    seen
}

/// How a node of the exploration came about.
#[derive(Clone, Copy, Debug)]
enum Parent {
    /// The state first play leads to.
    Start,
    /// `key` pressed in node `from`'s state with button `button` selected (which the
    /// arrow keys select from the button selected there).
    Press { from: usize, button: u32, key: Key },
    /// An exit of a region replayed for another value of its frame: node `entry`'s
    /// state has the same key as node `via` but another frame; from it, the keys that
    /// lead within the region from `via` to node `exit`, then `key` with `button`
    /// selected. In a region with loose bits, `via` is the region state the entry is,
    /// from which the region's moves lead to `exit`.
    Replay {
        entry: usize,
        via: usize,
        exit: usize,
        button: u32,
        key: Key,
    },
    /// Node `from`'s state, in a region, through the disc's own screens and back, as
    /// the `call`th [`Call`] says.
    Call { from: usize, call: u32 },
}

/// A way through the disc's own screens from a region state and back: `key` pressed
/// with button `button` selected shows a screen whose entry has the same key as node
/// `via`; from it, the keys that lead within the screens from `via` to node `exit`,
/// then `back_key` with `back_button` selected leads back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Call {
    button: u32,
    key: Key,
    via: usize,
    exit: usize,
    back_button: u32,
    back_key: Key,
}

/// No [`Call`]: for an [`Edge`] that is one key press.
const NO_CALL: u32 = u32::MAX;

/// A move within a region, from one of its states to another: `key` pressed with
/// button `button` selected, or the `call`th [`Call`], leads to node `to`.
#[derive(Clone, Copy, Debug)]
struct Edge {
    to: usize,
    button: u32,
    call: u32,
    key: Key,
}

/// A state the exploration visited.
#[derive(Clone, Copy, Debug)]
struct Node {
    state: State,
    parent: Parent,
}

/// What the exploration from first play found.
struct Explored {
    /// The state first play leads to.
    start: Result<State, Fault>,
    /// Every state visited, in the order first reached.
    nodes: Vec<Node>,
    /// For each menu shown, the first state visited on it.
    shown: BTreeMap<MenuRef, usize>,
    /// Every menu entered, shown or not.
    entered: BTreeSet<MenuRef>,
    /// The menus on which some button leads to another menu.
    way_out: BTreeSet<MenuRef>,
    /// The moves within each region from each of its states.
    edges: BTreeMap<usize, Vec<Edge>>,
    /// The ways through the screens and back that some moves take.
    calls: Vec<Call>,
    /// Whether the exploration explored menu by menu, so that paths need the arrow
    /// keys that select each button.
    by_menu: bool,
    /// With the state taken apart by components, the path found to each menu shown,
    /// if looked for.
    found: Option<BTreeMap<MenuRef, components::Found>>,
    /// Whether the state was taken apart by components.
    components: bool,
}

impl Explored {
    /// The buttons selected and keys pressed that first reach node `node` from first
    /// play, first pressed first.
    fn steps(&self, mut node: usize) -> (Vec<(u32, Key)>, bool) {
        let mut steps = Vec::new();
        let mut replayed = false;
        loop {
            match self.nodes[node].parent {
                Parent::Start => break,
                Parent::Press { from, button, key } => {
                    steps.push((button, key));
                    node = from;
                }
                Parent::Replay {
                    entry,
                    via,
                    exit,
                    button,
                    key,
                } => {
                    steps.push((button, key));
                    steps.extend(self.within(via, exit).into_iter().rev());
                    replayed = true;
                    node = entry;
                }
                Parent::Call { from, call } => {
                    steps.extend(self.call_steps(call).into_iter().rev());
                    replayed = true;
                    node = from;
                }
            }
        }
        steps.reverse();
        (steps, replayed)
    }

    /// The moves that lead within a region from node `from` to node `to`, breadth
    /// first.
    fn within(&self, from: usize, to: usize) -> Vec<(u32, Key)> {
        let mut back = BTreeMap::from([(from, None)]);
        let mut queue = VecDeque::from([from]);
        while let Some(n) = queue.pop_front() {
            if n == to {
                break;
            }
            for &edge in self.edges.get(&n).into_iter().flatten() {
                if let std::collections::btree_map::Entry::Vacant(e) = back.entry(edge.to) {
                    e.insert(Some((n, edge)));
                    queue.push_back(edge.to);
                }
            }
        }
        let mut moves = Vec::new();
        let mut n = to;
        while let Some(&Some((from, edge))) = back.get(&n) {
            if edge.call == NO_CALL {
                moves.push((edge.button, edge.key));
            } else {
                // Backwards, as the moves are put in order at the end.
                moves.extend(self.call_steps(edge.call).into_iter().rev());
            }
            n = from;
        }
        moves.reverse();
        moves
    }

    /// The buttons selected and keys pressed of the `call`th [`Call`], first pressed
    /// first.
    fn call_steps(&self, call: u32) -> Vec<(u32, Key)> {
        let call = self.calls[call as usize];
        let mut steps = vec![(call.button, call.key)];
        steps.extend(self.within(call.via, call.exit));
        steps.push((call.back_button, call.back_key));
        steps
    }

    /// The keys that first reach node `node` from first play, and the state they lead
    /// to.
    fn path(&self, vm: &Vm<'_>, node: usize) -> (Vec<Key>, State) {
        let (steps, replayed) = self.steps(node);
        let start = self.start.expect("a node is reached from the start");
        if !self.by_menu && !replayed {
            return (
                steps.into_iter().map(|(_, k)| k).collect(),
                self.nodes[node].state,
            );
        }
        // Play the steps again, with the arrow keys that select each button.
        let mut state = start;
        let mut keys = Vec::new();
        for (button, key) in steps {
            if state.button != button {
                let menu = vm.disc().menu(state.menu).expect("reached menus exist");
                keys.extend(arrows(menu, state.button, button));
                state.button = button;
            }
            keys.push(key);
            state = vm.press(state, key).expect("a path replays as explored");
        }
        (keys, state)
    }
}

/// The arrow keys that select button `to` of `menu` from button `from`: the fewest,
/// trying the keys in [`Key::ARROWS`] order.
fn arrows(menu: &Menu, from: u32, to: u32) -> Vec<Key> {
    let mut back = BTreeMap::from([(from, None)]);
    let mut queue = VecDeque::from([from]);
    while let Some(number) = queue.pop_front() {
        if number == to {
            break;
        }
        let Some(b) = menu.button(number) else {
            continue;
        };
        for (key, next) in Key::ARROWS.into_iter().zip([b.up, b.down, b.left, b.right]) {
            if menu.button(next).is_some()
                && let std::collections::btree_map::Entry::Vacant(e) = back.entry(next)
            {
                e.insert(Some((number, key)));
                queue.push_back(next);
            }
        }
    }
    let mut keys = Vec::new();
    let mut n = to;
    while let Some(&Some((from, key))) = back.get(&n) {
        keys.push(key);
        n = from;
    }
    keys.reverse();
    keys
}

/// No bits.
const NO_BITS: Bits = [0; GPRMS as usize];

/// How the exploration treats a state: the region it is in, if that region has a
/// frame, and the bits that do not tell states apart.
#[derive(Clone, Copy, Debug)]
struct Context {
    /// The scene, or for the disc's own screens the scene play was last in, if known.
    scene: Option<SceneId>,
    /// The region, as its index in [`Options::regions`], or one past the last for the
    /// disc's own screens explored apart from the regions.
    region: Option<usize>,
    /// The region's frame; none outside a region.
    frame: Bits,
    /// The dead bits.
    dead: Bits,
    /// Outside regions, the bits of the areas the state is not in.
    free: Bits,
    /// The areas the state is in, as bits (bit `n` for the `n`th area): those of its
    /// scene, or for the disc's own screens of the scene play was last in.
    areas: u64,
}

impl Context {
    /// The registers wholly dead, as bits (bit `n` for `gn`): whether they were
    /// written does not matter either.
    fn dead_registers(&self) -> u16 {
        (0..GPRMS)
            .filter(|&g| self.dead[usize::from(g)] == u16::MAX)
            .fold(0, |bits, g| bits | 1 << g)
    }
}

/// The first jump a key press makes, with the registers then but for the frame.
type Jump = (MenuRef, Registers);

/// A way out of a region to replay: the region state, the button selected and the
/// key, the jump it makes first if it keeps the frame until then, and the areas whose
/// bits it depends on (see [`Explorer::entered_areas`]).
type Replay = (usize, u32, Key, Option<Jump>, u64);

/// A way out of a region from one of its states: the button selected, the key, the
/// jump it makes first and the areas whose bits it depends on.
type WayOut = (u32, Key, Option<Jump>, u64);

/// What tells replays apart: the jump, which with the same frame leads to the same
/// state, or else the way out itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Replayed {
    Jump(MenuRef, Registers),
    Exit(usize, u32, Key),
}

/// A way out of a region from one of its states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    /// Its result depends on the frame: it is replayed for each value of the frame.
    Replayed,
    /// Its result does not depend on the frame, or it leaves a keypad explored once:
    /// it is followed once.
    Once,
}

/// What the exploration notes as it goes.
#[derive(Default)]
struct Notes {
    entered: BTreeSet<MenuRef>,
    found: BTreeSet<Finding>,
    faults: Vec<Fault>,
    way_out: BTreeSet<MenuRef>,
}

impl Notes {
    fn note(&mut self, n: Note) {
        match n {
            Note::Entered(menu) => {
                self.entered.insert(menu);
            }
            Note::UnwrittenRead {
                from,
                command,
                gprm,
            } => {
                self.found.insert(Finding::UnwrittenRead {
                    from,
                    command,
                    gprm,
                });
            }
            Note::Overflow {
                from,
                command,
                gprm,
            } => {
                self.found.insert(Finding::Overflow {
                    from,
                    command,
                    gprm,
                });
            }
        }
    }
}

/// The exploration's work in progress.
#[allow(
    clippy::disallowed_types,
    reason = "the hash sets and maps are only looked up, or iterated into sorted lists"
)]
struct Explorer<'a, 'o> {
    vm: Vm<'a>,
    options: &'o Options,
    /// The keypads, by menu, with the number of symbols typed on each, and the "code
    /// not recognised" screen's menus (`None`).
    typing: BTreeMap<MenuRef, Option<usize>>,
    /// The words a prefix of each code given leaves in the save code's registers.
    prefixes: BTreeSet<(usize, [u16; ACCUMULATORS.len()])>,
    /// The scene of each value the scene register takes on a scene's menus.
    scene_of_number: HashMap<u16, SceneId>,
    /// The region of each scene in one.
    region_of_scene: HashMap<SceneId, usize>,
    /// The context of each scene's menus.
    scene_contexts: HashMap<SceneId, Context>,
    /// The context of the screens, by the value of the scene register.
    screen_contexts: HashMap<u16, Context>,
    /// For each menu, titleset by titleset, the buttons the arrow keys select from
    /// each of its buttons, as bits in button order, when exploring menu by menu.
    reach: Vec<Vec<Vec<u64>>>,
    nodes: Vec<Node>,
    shown: BTreeMap<MenuRef, usize>,
    /// The keys of the states visited outside regions.
    seen: HashSet<State>,
    /// The states visited in each region, by region and key.
    region_nodes: HashMap<(usize, State), usize>,
    /// The node each entry into a region starts from, by region and entry key: the key
    /// of [`Explorer::entry_key`], which tells apart entries that the region's moves
    /// may not take alike.
    entries: HashMap<(usize, State), usize>,
    /// The moves within its region from each region state.
    edges: BTreeMap<usize, Vec<Edge>>,
    /// The ways through the screens and back that some moves take, and the number of
    /// each.
    calls: Vec<Call>,
    call_numbers: HashMap<Call, u32>,
    /// The ways out of its region from each region state: the button selected, the
    /// key, the jump it makes first and the areas whose bits it depends on.
    exits: HashMap<usize, Vec<WayOut>>,
    /// The ways out to replay from the region state each entry reaches first.
    replays: HashMap<usize, Rc<Vec<Replay>>>,
    /// The (region, key, frame) of every entry into a region followed.
    pairs: HashSet<(usize, State, Bits)>,
    /// The ways out replayed, with their frame, for the state outside the regions being
    /// expanded: its keys may enter the screens in several places that lead to the
    /// same ways out.
    replayed: HashSet<Replayed>,
    /// The frame those ways out were replayed with.
    replayed_frame: Bits,
    /// The states outside regions waiting to be expanded.
    queue: VecDeque<usize>,
    /// The states waiting to be followed, with their context and how they came about.
    pending: VecDeque<(State, Context, Parent)>,
    notes: Notes,
    /// Where the jumps of the ways out replayed for one entry led.
    recall: Recall,
    bounded: bool,
    /// The bits of each area taken.
    area_bits: Vec<Bits>,
    /// The bits of the areas outside every region.
    outside_area_bits: Bits,
    /// The areas of each scene in some, as bits.
    areas_of_scene: HashMap<SceneId, u64>,
    /// The keys each area's bits may be summarised by ([`Area::keys`]).
    area_keys: Vec<Bits>,
    /// Where some of each area's bits hold another variable ([`Area::elsewhere`]).
    area_elsewhere: Vec<HashMap<SceneId, Bits>>,
    /// The values each area's bits hold in the states visited outside it, each with
    /// the bits of its keys there.
    area_values: Vec<BTreeSet<(Bits, Bits)>>,
    /// The bits the moves within its region change from the area's scenes, and from
    /// its region's other scenes, for each area within a region.
    changed_within: Vec<Bits>,
    changed_outside: Vec<Bits>,
    /// The keys that summarise each area's bits, once the exploration is done: those
    /// of its keys that only the moves from its scenes change.
    summaries: Vec<Bits>,
    /// The key presses to try again with each value of the areas' bits: the state,
    /// with the button selected, the key and the areas, in the order met.
    entries_to_check: Vec<(State, Key, u64)>,
    /// The same, for telling them apart.
    entries_checked: HashSet<(State, Key, u64)>,
    /// The region each area lies in, for those within one.
    area_regions: Vec<Option<usize>>,
    /// The moves within a region to try again with each value of the bits of the
    /// areas within it: the node, the button selected, the key and the areas, in the
    /// order met.
    region_entries: Vec<(usize, u32, Key, u64)>,
    /// Whether each region takes its entries as the part of its moves they are in:
    /// those with loose bits ([`Region::loose`]) and those of walks ([`Region::walks`]).
    parts: Vec<bool>,
    /// For the states of regions with loose bits or of walks, the node standing for the states
    /// the region's moves lead to and back from (its strongly connected part).
    class_of: HashMap<usize, usize>,
    /// The (node of [`Explorer::class_of`], frame bits as [`Explorer::frame_key`] gives
    /// them) of every entry into a region with loose bits or of walks followed.
    loose_pairs: HashSet<(usize, Bits)>,
    /// Once the exploration is done, for each node of [`Explorer::class_of`], those
    /// whose states the region's moves lead to it from.
    class_preds: HashMap<usize, Vec<usize>>,
    /// The exploration by components, if the options give some.
    components: Option<components::Components>,
}

impl<'a, 'o> Explorer<'a, 'o> {
    fn new(vm: Vm<'a>, options: &'o Options) -> Self {
        let disc = vm.disc();
        let typing = disc
            .menus()
            .filter_map(|(at, m)| {
                let typed =
                    (0..=SceneId::SAVE_CODE_SYMBOLS).find(|&t| SceneId::keypad(t) == m.scene);
                (typed.is_some() || m.scene == SceneId::CODE_NOT_RECOGNISED).then_some((at, typed))
            })
            .collect();
        let prefixes = options
            .codes
            .iter()
            .flat_map(|code| (0..=code.len()).map(move |t| (t, typed_words(&code[..t]))))
            .collect();
        // Each scene's menus first store its number in the scene register.
        let scene_register = ProgramRegister::Scene.gprm();
        let scene_of_number = disc
            .menus()
            .filter(|(_, m)| !m.scene.is_screen())
            .filter_map(|(_, m)| match m.pre.first() {
                Some(Command::Set(Set {
                    gprm,
                    op: SetOp::Mov,
                    operand: Operand::Constant(n),
                })) if *gprm == scene_register => Some((*n, m.scene)),
                _ => None,
            })
            .collect();
        let region_of_scene: BTreeMap<SceneId, usize> = options
            .regions
            .iter()
            .enumerate()
            .filter(|(_, r)| r.frame != NO_BITS)
            .flat_map(|(i, r)| r.scenes.iter().map(move |&s| (s, i)))
            .collect();
        // An area whose region holds its bits loose lies outside the regions as the
        // others' do: its bits do not tell states apart elsewhere.
        let area_regions = options
            .areas
            .iter()
            .take(64)
            .map(|a| {
                let mut regions = a.scenes.iter().map(|s| region_of_scene.get(s).copied());
                let first = regions.next().flatten();
                regions
                    .all(|r| r == first)
                    .then_some(first)
                    .flatten()
                    .filter(|&r| options.regions[r].loose == NO_BITS)
            })
            .collect();
        let area_bits: Vec<Bits> = options.areas.iter().take(64).map(|a| a.bits).collect();
        let mut areas: BTreeMap<SceneId, u64> = BTreeMap::new();
        for (i, area) in options.areas.iter().take(64).enumerate() {
            for &scene in &area.scenes {
                *areas.entry(scene).or_default() |= 1 << i;
            }
        }
        let areas_of_scene = areas.into_iter().collect();
        let area_values = vec![BTreeSet::new(); area_bits.len()];
        let area_keys: Vec<Bits> = options.areas.iter().take(64).map(|a| a.keys).collect();
        let area_elsewhere = options
            .areas
            .iter()
            .take(64)
            .map(|a| a.elsewhere.iter().map(|(&s, &b)| (s, b)).collect())
            .collect();
        let reach = if options.by_menu {
            disc.titlesets
                .iter()
                .map(|ts| ts.menus.iter().map(reach).collect())
                .collect()
        } else {
            Vec::new()
        };
        let mut explorer = Explorer {
            vm,
            options,
            typing,
            prefixes,
            scene_of_number,
            region_of_scene: region_of_scene.into_iter().collect(),
            scene_contexts: Default::default(),
            screen_contexts: Default::default(),
            reach,
            nodes: Vec::new(),
            shown: BTreeMap::new(),
            seen: Default::default(),
            region_nodes: Default::default(),
            entries: Default::default(),
            edges: BTreeMap::new(),
            calls: Vec::new(),
            call_numbers: Default::default(),
            exits: Default::default(),
            replays: Default::default(),
            pairs: Default::default(),
            replayed: Default::default(),
            replayed_frame: NO_BITS,
            queue: VecDeque::new(),
            pending: VecDeque::new(),
            notes: Notes::default(),
            recall: Recall::default(),
            bounded: false,
            changed_within: vec![NO_BITS; area_bits.len()],
            changed_outside: vec![NO_BITS; area_bits.len()],
            summaries: vec![NO_BITS; area_bits.len()],
            area_bits,
            area_keys,
            area_elsewhere,
            areas_of_scene,
            area_values,
            entries_to_check: Vec::new(),
            entries_checked: Default::default(),
            outside_area_bits: NO_BITS,
            area_regions,
            region_entries: Vec::new(),
            parts: options
                .regions
                .iter()
                .map(|r| r.loose != NO_BITS || r.walks)
                .collect(),
            class_of: Default::default(),
            loose_pairs: Default::default(),
            class_preds: Default::default(),
            components: components::Components::new(disc, options),
        };
        for (i, b) in explorer.area_bits.iter().enumerate() {
            if explorer.area_regions[i].is_none() {
                for g in 0..GPRMS as usize {
                    explorer.outside_area_bits[g] |= b[g];
                }
            }
        }
        let scenes: BTreeSet<SceneId> = disc.menus().map(|(_, m)| m.scene).collect();
        explorer.scene_contexts = scenes
            .into_iter()
            .filter(|s| !s.is_screen())
            .map(|s| (s, explorer.make_context(false, Some(s))))
            .collect();
        explorer.screen_contexts = explorer
            .scene_of_number
            .iter()
            .map(|(&n, &s)| (n, explorer.make_context(true, Some(s))))
            .collect();
        explorer
    }

    /// The region of the screens explored apart from the regions: those shown from a
    /// scene outside every region, or from a region whose frame theirs holds.
    fn screen_region(&self) -> usize {
        self.options.regions.len()
    }

    fn context(&self, state: &State) -> Context {
        let scene = self
            .vm
            .disc()
            .menu(state.menu)
            .expect("reached menus exist")
            .scene;
        if scene.is_screen() {
            // The disc's own screens go with the scene play was last in.
            let number = state.registers.gprms[usize::from(ProgramRegister::Scene.gprm())];
            match self.screen_contexts.get(&number) {
                Some(context) => *context,
                None => self.make_context(true, None),
            }
        } else {
            match self.scene_contexts.get(&scene) {
                Some(context) => *context,
                None => self.make_context(false, Some(scene)),
            }
        }
    }

    /// The context of a scene's menus, or of a screen shown from scene `home`.
    fn make_context(&self, screen: bool, home: Option<SceneId>) -> Context {
        let mut dead = home
            .and_then(|s| self.options.dead.get(&s).copied())
            .unwrap_or(NO_BITS);
        if screen {
            // The screens keep the save code in its registers.
            for r in ACCUMULATORS {
                dead[usize::from(r.gprm())] = 0;
            }
        }
        if let Some(parts) = &self.components {
            // Every component's bits are free: they tell no states apart.
            return Context {
                scene: home,
                region: None,
                frame: NO_BITS,
                dead,
                free: parts.all(),
                areas: 0,
            };
        }
        let areas = home
            .and_then(|s| self.areas_of_scene.get(&s).copied())
            .unwrap_or(0);
        let (region, frame) = match home.and_then(|s| self.region_of_scene.get(&s)) {
            // The screens shown from a region whose frame they keep too are a frame of
            // their own, entered from the region's states as calls.
            Some(&r) if screen && self.calls(r) => {
                (Some(self.screen_region()), self.options.screen_frame)
            }
            Some(&r) => (Some(r), self.options.regions[r].frame),
            // The screens shown from outside every region are explored apart too, the
            // areas' bits held in their frame: a way back to the area is replayed with
            // the bits it was left with.
            None if screen && self.options.screen_frame != NO_BITS => {
                (Some(self.screen_region()), self.options.screen_frame)
            }
            None => (None, NO_BITS),
        };
        // Outside regions, the bits of the areas outside them; in a region, of the areas
        // within it.
        let mut free = NO_BITS;
        if region != Some(self.screen_region()) {
            for i in 0..self.area_bits.len() {
                if self.area_regions[i] == region && areas & 1 << i == 0 {
                    let b = self.area_bits_at(i, home);
                    for g in 0..GPRMS as usize {
                        free[g] |= b[g];
                    }
                }
            }
        }
        Context {
            scene: home,
            region,
            frame,
            dead,
            free,
            areas,
        }
    }

    /// Whether the disc's own screens shown from region `region` are explored apart
    /// from it: when they have a frame. The region's frame bits outside theirs (the
    /// save code's state, which they read) tell their states apart, and a way through
    /// them and back that changes them is no move of the region.
    fn calls(&self, _region: usize) -> bool {
        self.options.screen_frame != NO_BITS
    }

    /// The bits of area `i` in scene `scene`: all of them, but those that hold another
    /// variable there ([`Area::elsewhere`]).
    fn area_bits_at(&self, i: usize, scene: Option<SceneId>) -> Bits {
        let b = self.area_bits[i];
        match scene.and_then(|s| self.area_elsewhere[i].get(&s)) {
            Some(other) => std::array::from_fn(|g| b[g] & !other[g]),
            None => b,
        }
    }

    /// The bits of the areas `areas` in scene `scene`.
    fn bits_of(&self, areas: u64, scene: Option<SceneId>) -> Bits {
        let mut bits = NO_BITS;
        for i in 0..self.area_bits.len() {
            if areas & 1 << i != 0 {
                let b = self.area_bits_at(i, scene);
                for g in 0..GPRMS as usize {
                    bits[g] |= b[g];
                }
            }
        }
        bits
    }

    /// Every area taken, as bits.
    fn all_areas(&self) -> u64 {
        match self.area_bits.len() {
            64 => u64::MAX,
            n => (1 << n) - 1,
        }
    }

    /// The areas a key press from a state in context `from` to one in context `to`
    /// enters or depends on, as `taint`, which started from the frame and free bits of
    /// `from`, followed them: those `from` is outside of whose bits the press read, or
    /// kept in their place into a state in the area. A value made from any of those
    /// bits and read, or left where it is not dead, counts for every area.
    fn entered_areas(&self, from: &Context, to: &Context, taint: &Taint) -> u64 {
        // The areas within a region count only from the region's states: elsewhere
        // their bits are in a frame that tells states apart by them.
        let outside = (0..self.area_bits.len())
            .filter(|&i| self.area_regions[i].is_none_or(|r| from.region == Some(r)))
            .fold(0, |areas, i| areas | 1 << i)
            & !from.areas;
        if outside == 0 {
            return 0;
        }
        let derived = (0..GPRMS as usize).any(|g| taint.derived[g] & !to.dead[g] != 0);
        if taint.read_derived || derived {
            return outside;
        }
        let mut entered = 0;
        for (i, b) in self.area_bits.iter().enumerate() {
            if outside & 1 << i == 0 {
                continue;
            }
            let read = (0..GPRMS as usize).any(|g| taint.read_kept[g] & b[g] != 0);
            let kept =
                to.areas & 1 << i != 0 && (0..GPRMS as usize).any(|g| taint.kept[g] & b[g] != 0);
            if read || kept {
                entered |= 1 << i;
            }
        }
        entered
    }

    /// Notes a key press to try again at the end with each value of the bits of the
    /// areas `areas`.
    fn note_entry(&mut self, from: State, key: Key, areas: u64) {
        if areas != 0 && self.entries_checked.insert((from, key, areas)) {
            self.entries_to_check.push((from, key, areas));
        }
    }

    /// Notes the values the bits of the areas `state` is outside of hold: of the areas
    /// outside every region, and of those within the region `state` is in.
    fn note_values(&mut self, state: &State, context: &Context) {
        let outside = self.all_areas() & !context.areas;
        for i in 0..self.area_bits.len() {
            let at = self.area_regions[i];
            if outside & 1 << i != 0 && (at.is_none() || at == context.region) {
                let b = self.area_bits_at(i, context.scene);
                let value = std::array::from_fn(|g| state.registers.gprms[g] & b[g]);
                let keys = &self.area_keys[i];
                let key = std::array::from_fn(|g| state.registers.gprms[g] & keys[g]);
                self.area_values[i].insert((key, value));
            }
        }
    }

    /// Notes the bits a move within the region of context `here` changed from `from`
    /// to `to`, for the areas within the region: from their scenes or from others.
    fn note_changes(&mut self, here: &Context, from: &State, to: &State) {
        let Some(region) = here.region else {
            return;
        };
        for i in 0..self.area_bits.len() {
            if self.area_regions[i] != Some(region) {
                continue;
            }
            let changed = if here.areas & 1 << i != 0 {
                &mut self.changed_within[i]
            } else {
                &mut self.changed_outside[i]
            };
            for g in 0..GPRMS as usize {
                changed[g] |= from.registers.gprms[g] ^ to.registers.gprms[g];
            }
        }
    }

    /// Notes the keys of the areas outside every region that a key press from `from`,
    /// in context `context`, to `to` changed, as `taint` followed the area's bits: from
    /// the area's scenes, or from elsewhere while leaving the area's bits where they
    /// were or making something of them (a press that sets them anew, as loading a
    /// save code does, leaves no value of them behind).
    fn note_key_changes(&mut self, from: &State, to: &State, context: &Context, taint: &Taint) {
        for i in 0..self.area_bits.len() {
            if self.area_regions[i].is_some() {
                continue;
            }
            let (keys, bits) = (self.area_keys[i], self.area_bits[i]);
            let changed: Bits = std::array::from_fn(|g| {
                (from.registers.gprms[g] ^ to.registers.gprms[g]) & keys[g]
            });
            if changed == NO_BITS {
                continue;
            }
            let carried =
                (0..GPRMS as usize).any(|g| (taint.kept[g] | taint.derived[g]) & bits[g] != 0);
            let into = if context.areas & 1 << i != 0 {
                &mut self.changed_within[i]
            } else if carried {
                &mut self.changed_outside[i]
            } else {
                continue;
            };
            for g in 0..GPRMS as usize {
                into[g] |= changed[g];
            }
        }
    }

    /// Sets [`Explorer::summaries`] from the changes the moves made.
    fn find_summaries(&mut self) {
        for i in 0..self.area_bits.len() {
            let (keys, within, outside) = (
                self.area_keys[i],
                self.changed_within[i],
                self.changed_outside[i],
            );
            self.summaries[i] = std::array::from_fn(|g| keys[g] & within[g] & !outside[g]);
        }
    }

    /// The values of area `i`'s bits met outside it with the summary `state` has.
    fn values_for(&self, i: usize, state: &State) -> Vec<Bits> {
        let summary = &self.summaries[i];
        self.area_values[i]
            .iter()
            .filter(|(key, _)| {
                (0..GPRMS as usize).all(|g| (key[g] ^ state.registers.gprms[g]) & summary[g] == 0)
            })
            .map(|&(_, value)| value)
            .collect()
    }

    /// The frame bits of `state` in `context` that tell entries into a region apart:
    /// all but those of the areas outside every region, whose values the region keeps
    /// and the areas' entries are checked with.
    fn frame_key(&self, state: &State, context: &Context) -> Bits {
        std::array::from_fn(|g| {
            state.registers.gprms[g] & context.frame[g] & !self.outside_area_bits[g]
        })
    }

    /// Presses each key press noted by [`Explorer::note_entry`] again with every value
    /// of the bits of its areas met outside them: each must lead to a state already
    /// followed, or the states taken as one there may differ.
    fn check_entries(&mut self) {
        let entries = std::mem::take(&mut self.entries_to_check);
        for (from, key, areas) in entries {
            if self.leads_to_known(from, key, areas) {
                continue;
            }
            let scene = self
                .vm
                .disc()
                .menu(from.menu)
                .expect("reached menus exist")
                .scene;
            self.notes.found.insert(Finding::DeadRead {
                menu: from.menu,
                scene,
            });
        }
    }

    /// Presses each move within a region noted as entering an area within it, or
    /// depending on its bits, again with every value of the bits of its areas met in
    /// the region outside them: each must be a move to a state of the region already
    /// explored, which the region's moves lead to from every entry into the region that
    /// they lead to the state pressed in from (so that its ways out are replayed with
    /// every frame that state is met with). Otherwise the states taken as one there may
    /// differ.
    fn check_region_entries(&mut self) {
        let entries = std::mem::take(&mut self.region_entries);
        if entries.is_empty() {
            return;
        }
        // The entries into each region, and the region states each leads to.
        let mut vias: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (&(region, _), &via) in &self.entries {
            vias.entry(region).or_default().push(via);
        }
        let mut reached: BTreeMap<usize, Vec<Vec<u64>>> = BTreeMap::new();
        let mut known = BTreeMap::new();
        for (from, button, key, areas) in entries {
            let state = State {
                button,
                ..self.nodes[from].state
            };
            let context = self.context(&state);
            let Some(region) = context.region else {
                continue;
            };
            let reach = reached.entry(region).or_insert_with(|| {
                let mut list = vias.get(&region).cloned().unwrap_or_default();
                list.sort_unstable();
                list.into_iter().map(|via| self.reach_from(via)).collect()
            });
            if self.region_keeps_within(state, key, areas, &context, from, reach, &mut known) {
                continue;
            }
            if self.region_leads_within(state, key, areas, &context, from, reach) {
                continue;
            }
            let scene = self
                .vm
                .disc()
                .menu(state.menu)
                .expect("reached menus exist")
                .scene;
            self.notes.found.insert(Finding::DeadRead {
                menu: state.menu,
                scene,
            });
        }
    }

    /// Whether `key` pressed in `from` (node `node`'s state, in context `context`,
    /// within a region) keeps the bits of the areas `areas` in their place without
    /// reading them, and so leads, with each of their values met outside them, to the
    /// state it leads to with its own but for those bits: a move of the region to a
    /// state it explored, which every entry of `reach` that leads to `node` leads to.
    /// `known` remembers the answer for the states the press leads to, by the entries
    /// that lead to the node. `false` also where the press does not keep the bits so.
    #[allow(clippy::too_many_arguments, reason = "the parts of one check")]
    #[allow(clippy::disallowed_types, reason = "the map is only looked up")]
    fn region_keeps_within(
        &self,
        from: State,
        key: Key,
        areas: u64,
        context: &Context,
        node: usize,
        reach: &[Vec<u64>],
        known: &mut BTreeMap<(State, u64, Vec<bool>), bool>,
    ) -> bool {
        let Some(region) = context.region else {
            return false;
        };
        let bits = self.bits_of(areas, context.scene);
        let mut kept = Taint::new(&bits, &NO_BITS);
        let Ok(next) = self.vm.press_tainted(from, key, &mut |_| {}, &mut kept) else {
            return false;
        };
        let mut framed = Taint::new(&context.frame, &NO_BITS);
        if !kept.keeps(&bits)
            || self
                .vm
                .press_tainted(from, key, &mut |_| {}, &mut framed)
                .is_err()
            || !framed.keeps(&context.frame)
        {
            return false;
        }
        let to = self.context(&next);
        if to.region != Some(region) {
            return false;
        }
        let has = |bits: &Vec<u64>, n: usize| bits[n / 64] & 1 << (n % 64) != 0;
        let entries: Vec<bool> = reach.iter().map(|r| has(r, node)).collect();
        let mut bare = next;
        for g in 0..GPRMS as usize {
            bare.registers.gprms[g] &= !bits[g];
        }
        let memo = (self.key(bare, &to), areas, entries);
        if let Some(&holds) = known.get(&memo) {
            return holds;
        }
        let holds = self
            .with_values(next, areas, usize::MAX)
            .is_some_and(|states| {
                states.iter().all(|&s| {
                    self.region_nodes
                        .get(&(region, self.key(s, &to)))
                        .is_some_and(|&target| {
                            reach
                                .iter()
                                .zip(&memo.2)
                                .all(|(bits, &from)| !from || has(bits, target))
                        })
                })
            });
        known.insert(memo, holds);
        holds
    }

    /// The nodes the moves of its region lead to from node `via`, as bits.
    fn reach_from(&self, via: usize) -> Vec<u64> {
        let mut seen = vec![0u64; self.nodes.len().div_ceil(64)];
        seen[via / 64] |= 1 << (via % 64);
        let mut queue = VecDeque::from([via]);
        while let Some(n) = queue.pop_front() {
            for edge in self.edges.get(&n).into_iter().flatten() {
                let t = edge.to;
                if seen[t / 64] & 1 << (t % 64) == 0 {
                    seen[t / 64] |= 1 << (t % 64);
                    queue.push_back(t);
                }
            }
        }
        seen
    }

    /// Whether `key` pressed in `from` (node `node`'s state, in context `context`,
    /// within a region) with every value of the bits of the areas `areas` met outside
    /// them in the region is a move of the region to a state it explored, which every
    /// entry of `reach` that leads to `node` leads to.
    fn region_leads_within(
        &self,
        from: State,
        key: Key,
        areas: u64,
        context: &Context,
        node: usize,
        reach: &[Vec<u64>],
    ) -> bool {
        /// The most combinations of values tried for one key press.
        const MOST: usize = 1 << 16;
        let Some(region) = context.region else {
            return false;
        };
        let Some(states) = self.with_values(from, areas, MOST) else {
            return false;
        };
        // The summaries of the areas the state is outside of, which the press must
        // leave as it does with the state's own values.
        let mut summaries = NO_BITS;
        for (i, summary) in self.summaries.iter().enumerate() {
            if self.area_regions[i] == Some(region) && context.areas & 1 << i == 0 {
                for g in 0..GPRMS as usize {
                    summaries[g] |= summary[g];
                }
            }
        }
        let own = self.vm.press(from, key).ok();
        let has = |bits: &Vec<u64>, n: usize| bits[n / 64] & 1 << (n % 64) != 0;
        states.iter().all(|&s| {
            if s == from {
                return true;
            }
            let mut taint = Taint::new(&context.frame, &NO_BITS);
            let Ok(next) = self.vm.press_tainted(s, key, &mut |_| {}, &mut taint) else {
                // A fault is reported where play meets it.
                return true;
            };
            let to = self.context(&next);
            if to.region != Some(region) || !taint.keeps(&context.frame) {
                return false;
            }
            let kept = own.is_some_and(|own| {
                (0..GPRMS as usize)
                    .all(|g| (own.registers.gprms[g] ^ next.registers.gprms[g]) & summaries[g] == 0)
            });
            if !kept {
                return false;
            }
            let Some(&target) = self.region_nodes.get(&(region, self.key(next, &to))) else {
                return false;
            };
            reach
                .iter()
                .all(|bits| !has(bits, node) || has(bits, target))
        })
    }

    /// Whether `key` pressed in `from` with every value of the bits of the areas
    /// `areas` met outside them leads to a state already followed.
    fn leads_to_known(&self, from: State, key: Key, areas: u64) -> bool {
        /// The most combinations of values tried for one key press.
        const MOST: usize = 1 << 16;
        let Some(states) = self.with_values(from, areas, MOST) else {
            return false;
        };
        let own = self.vm.press(from, key).ok();
        let summaries = self.summaries.iter().fold(NO_BITS, |mut all, s| {
            for g in 0..GPRMS as usize {
                all[g] |= s[g];
            }
            all
        });
        states.iter().all(|&s| {
            s == from
                || match self.vm.press(s, key) {
                    Ok(next) => {
                        self.known_at_end(next, &self.context(&next))
                            && own.is_some_and(|own| {
                                (0..GPRMS as usize).all(|g| {
                                    (own.registers.gprms[g] ^ next.registers.gprms[g])
                                        & summaries[g]
                                        == 0
                                })
                            })
                    }
                    // A fault is reported where play meets it.
                    Err(_) => true,
                }
        })
    }

    /// `state` with each combination of the values of the bits of the areas `areas`
    /// met outside them with its summaries; `None` if there are more than `most`.
    fn with_values(&self, state: State, areas: u64, most: usize) -> Option<Vec<State>> {
        let scene = self.context(&state).scene;
        let mut states = vec![state];
        for i in 0..self.area_bits.len() {
            if areas & 1 << i == 0 {
                continue;
            }
            let b = self.area_bits_at(i, scene);
            let values: Vec<Bits> = self
                .values_for(i, &state)
                .into_iter()
                .map(|v| std::array::from_fn(|g| v[g] & b[g]))
                .collect::<BTreeSet<Bits>>()
                .into_iter()
                .collect();
            if states.len() * values.len() > most {
                return None;
            }
            states = states
                .iter()
                .flat_map(|s| {
                    values.iter().map(move |v| {
                        let mut s = *s;
                        for g in 0..GPRMS as usize {
                            s.registers.gprms[g] = s.registers.gprms[g] & !b[g] | v[g];
                        }
                        s
                    })
                })
                .collect();
        }
        Some(states)
    }

    /// The state as the exploration tells it apart from others: untracked registers
    /// at 0 (but whether they were written, kept), and on the keypads, if they are
    /// explored once, every register but the save code's at 0, and those at 0 unless
    /// they hold a prefix of a code given; dead, frame and free bits at 0; and when
    /// exploring menu by menu, the button as the first of those the arrow keys select
    /// from it that select it back.
    fn key(&self, mut state: State, context: &Context) -> State {
        let accumulators = ACCUMULATORS.map(|r| usize::from(r.gprm()));
        let gprms = &mut state.registers.gprms;
        let typed = self.typing.get(&state.menu);
        let words = typed.copied().flatten().map(|t| {
            let mut words = accumulators.map(|g| gprms[g]);
            for (w, word) in words.iter_mut().enumerate() {
                if t <= w * SYMBOLS_PER_WORD {
                    *word = 0;
                }
            }
            (t, words)
        });
        let keep = words.filter(|w| self.prefixes.contains(w));
        if self.options.keypad_once && typed.is_some() {
            for (g, value) in gprms.iter_mut().enumerate() {
                if !accumulators.contains(&g) {
                    *value = 0;
                }
            }
        }
        for g in self.options.untracked.iter() {
            let g = usize::from(g);
            gprms[g] = match (&keep, accumulators.iter().position(|&a| a == g)) {
                (Some((_, words)), Some(w)) => words[w],
                _ => 0,
            };
        }
        for (g, value) in gprms.iter_mut().enumerate() {
            *value &= !(context.dead[g] | context.frame[g] | context.free[g]);
        }
        state.registers.written &= !context.dead_registers();
        if let Some(reach) = self.reach_of(state.menu) {
            let menu = self
                .vm
                .disc()
                .menu(state.menu)
                .expect("reached menus exist");
            if let Some(i) = menu.buttons.iter().position(|b| b.number == state.button) {
                let first = (0..reach.len())
                    .find(|&j| reach[i] & 1 << j != 0 && reach[j] & 1 << i != 0)
                    .expect("a button selects itself");
                state.button = menu.buttons[first].number;
            }
        }
        state
    }

    /// The key of an entry into a region: the state without its dead and frame bits,
    /// and with the button as [`Explorer::key`] gives it, but with every other register
    /// as it is, so that the moves from the region state the entry is taken as lead
    /// the same way from it.
    fn entry_key(&self, mut state: State, context: &Context) -> State {
        let button = self.key(state, context).button;
        for (g, value) in state.registers.gprms.iter_mut().enumerate() {
            *value &= !(context.dead[g] | context.frame[g]);
        }
        state.registers.written &= !context.dead_registers();
        state.button = button;
        state
    }

    fn reach_of(&self, at: MenuRef) -> Option<&Vec<u64>> {
        self.reach
            .get(usize::try_from(at.titleset).ok()?.checked_sub(1)?)?
            .get(usize::try_from(at.menu).ok()?.checked_sub(1)?)
    }

    /// The moves to try from `state`: the button to select (by the arrow keys from the
    /// one selected) and the key to press.
    fn moves(&self, state: &State) -> Vec<(u32, Key)> {
        let menu = self
            .vm
            .disc()
            .menu(state.menu)
            .expect("reached menus exist");
        let position = menu.buttons.iter().position(|b| b.number == state.button);
        let (Some(reach), Some(i)) = (self.reach_of(state.menu), position) else {
            return Key::ALL.map(|k| (state.button, k)).to_vec();
        };
        // Enter on every button the arrow keys select, and the arrow keys only where
        // they select a button from which this one cannot be selected back.
        let reached: Vec<&MenuButton> = (0..menu.buttons.len())
            .filter(|&j| reach[i] & 1 << j != 0)
            .map(|j| &menu.buttons[j])
            .collect();
        let mut moves: Vec<(u32, Key)> = reached.iter().map(|b| (b.number, Key::Enter)).collect();
        for b in &reached {
            for (key, to) in Key::ARROWS.into_iter().zip([b.up, b.down, b.left, b.right]) {
                let back = menu
                    .buttons
                    .iter()
                    .position(|t| t.number == to)
                    .is_some_and(|j| reach[j] & 1 << i == 0);
                if back {
                    moves.push((b.number, key));
                }
            }
        }
        moves.extend([Key::Title, Key::Menu, Key::Return].map(|k| (state.button, k)));
        if !menu.clips.is_empty() {
            moves.push((state.button, Key::Wait));
        }
        moves
    }

    /// Adds a node, unless the exploration is at its bound.
    fn push(&mut self, state: State, parent: Parent) -> Option<usize> {
        if self.nodes.len() >= self.options.max_states {
            self.bounded = true;
            return None;
        }
        let n = self.nodes.len();
        self.nodes.push(Node { state, parent });
        self.shown.entry(state.menu).or_insert(n);
        Some(n)
    }

    /// Presses `key` in `state`, in context `context`: the state it leads to, with its
    /// context, what the press did with the frame, and the areas it enters or depends
    /// on ([`Explorer::entered_areas`]).
    fn press(
        &mut self,
        state: State,
        key: Key,
        context: &Context,
    ) -> Option<(State, Context, Taint, u64)> {
        // In a region, the frame and the bits of the areas within it are followed apart:
        // a value made from the areas' bits is not one made from the frame.
        let apart = context.region.is_some() && context.free != NO_BITS;
        let watched: Bits = if apart {
            context.frame
        } else {
            std::array::from_fn(|g| context.frame[g] | context.free[g])
        };
        let mut taint = Taint::new(&watched, &context.dead);
        let traced = watched != NO_BITS || context.dead != NO_BITS;
        let notes = &mut self.notes;
        let mut note = |n: Note| notes.note(n);
        let result = if traced {
            self.vm.press_tainted(state, key, &mut note, &mut taint)
        } else {
            self.vm.press_noting(state, key, &mut note)
        };
        let next = match result {
            Ok(next) => next,
            Err(fault) => {
                // A key whose command fails for a missing menu or button is reported
                // by the static checks.
                self.notes.faults.push(fault);
                return None;
            }
        };
        if matches!(key, Key::Enter | Key::Wait) && next.menu != state.menu {
            self.notes.way_out.insert(state.menu);
        }
        let to = self.context(&next);
        // Dead bits left in an untracked register are as untracked as its value.
        let mut kept_dead = to.dead;
        for g in self.options.untracked.iter() {
            kept_dead[usize::from(g)] = u16::MAX;
        }
        let mut entered = if traced {
            self.entered_areas(context, &to, &taint)
        } else {
            0
        };
        if apart {
            let mut free = Taint::new(&context.free, &NO_BITS);
            // The same press again, for what it did with the areas' bits.
            let _ = self.vm.press_tainted(state, key, &mut |_| {}, &mut free);
            entered |= self.entered_areas(context, &to, &free);
        }
        if traced {
            self.note_key_changes(&state, &next, context, &taint);
        }
        if traced && taint.uses_dead(&kept_dead) {
            let scene = self
                .vm
                .disc()
                .menu(state.menu)
                .expect("reached menus exist")
                .scene;
            self.notes.found.insert(Finding::DeadRead {
                menu: state.menu,
                scene,
            });
        }
        Some((next, to, taint, entered))
    }

    /// The bits dead in the scene of menu `at`, if `next`, reached by a jump to `at`,
    /// is in that scene too, which is none of the disc's own screens; otherwise none.
    fn dead_in(&self, at: MenuRef, next: &State) -> Bits {
        let disc = self.vm.disc();
        let (Some(menu), Some(last)) = (disc.menu(at), disc.menu(next.menu)) else {
            return NO_BITS;
        };
        if menu.scene.is_screen() || menu.scene != last.scene {
            return NO_BITS;
        }
        self.context(next).dead
    }

    /// The frame bits of `state` in `context`.
    fn frame(state: &State, context: &Context) -> Bits {
        std::array::from_fn(|g| state.registers.gprms[g] & context.frame[g])
    }

    /// Whether region `region` takes its entries as the part of its moves they are in:
    /// it has loose bits, or is one of walks.
    fn is_loose(&self, region: usize) -> bool {
        self.parts.get(region).copied().unwrap_or(false)
    }

    /// The node that stands for node `n`, a state of a region with loose bits, and for
    /// every state of the region its moves lead to from `n` and back: the first of them
    /// asked for.
    #[allow(clippy::disallowed_types, reason = "the sets are only looked up")]
    fn class(&mut self, n: usize) -> usize {
        if let Some(&class) = self.class_of.get(&n) {
            return class;
        }
        let mut ahead = HashSet::from([n]);
        let mut queue = VecDeque::from([n]);
        let mut back: HashMap<usize, Vec<usize>> = HashMap::new();
        while let Some(m) = queue.pop_front() {
            for edge in self.edges.get(&m).into_iter().flatten() {
                back.entry(edge.to).or_default().push(m);
                if ahead.insert(edge.to) {
                    queue.push_back(edge.to);
                }
            }
        }
        let mut both = vec![n];
        let mut seen = HashSet::from([n]);
        let mut queue = VecDeque::from([n]);
        while let Some(m) = queue.pop_front() {
            for &p in back.get(&m).into_iter().flatten() {
                if seen.insert(p) {
                    both.push(p);
                    queue.push_back(p);
                }
            }
        }
        for m in both {
            self.class_of.insert(m, n);
        }
        n
    }

    /// Sets [`Explorer::class_preds`] once the exploration is done, finding the node
    /// that stands for every state of the regions with loose bits.
    fn find_class_preds(&mut self) {
        let mut nodes: Vec<usize> = self
            .region_nodes
            .iter()
            .filter(|((r, _), _)| self.is_loose(*r))
            .map(|(_, &n)| n)
            .collect();
        nodes.sort_unstable();
        for &n in &nodes {
            self.class(n);
        }
        let mut preds: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for &n in &nodes {
            let from = self.class_of[&n];
            for edge in self.edges.get(&n).into_iter().flatten() {
                let to = self.class_of.get(&edge.to).copied().unwrap_or(from);
                if to != from {
                    preds.entry(to).or_default().insert(from);
                }
            }
        }
        self.class_preds = preds
            .into_iter()
            .map(|(to, from)| (to, from.into_iter().collect()))
            .collect();
    }

    /// Whether a state reached, once the exploration is done, is one followed already:
    /// in a region with loose bits, a state the region's moves lead to from an entry
    /// followed with the same frame.
    fn known_at_end(&self, state: State, context: &Context) -> bool {
        let Some(r) = context.region.filter(|&r| self.is_loose(r)) else {
            return self.known(state, context);
        };
        let Some(&class) = self
            .region_nodes
            .get(&(r, self.key(state, context)))
            .and_then(|n| self.class_of.get(n))
        else {
            return false;
        };
        let frame = self.frame_key(&state, context);
        let mut seen = BTreeSet::from([class]);
        let mut queue = VecDeque::from([class]);
        while let Some(c) = queue.pop_front() {
            if self.loose_pairs.contains(&(c, frame)) {
                return true;
            }
            for &p in self.class_preds.get(&c).into_iter().flatten() {
                if seen.insert(p) {
                    queue.push_back(p);
                }
            }
        }
        false
    }

    /// Whether a state reached is one followed already.
    fn known(&self, state: State, context: &Context) -> bool {
        match context.region {
            None => self.seen.contains(&self.key(state, context)),
            Some(r) if self.is_loose(r) => self
                .region_nodes
                .get(&(r, self.key(state, context)))
                .and_then(|n| self.class_of.get(n))
                .is_some_and(|&class| {
                    self.loose_pairs
                        .contains(&(class, self.frame_key(&state, context)))
                }),
            Some(r) => self.pairs.contains(&(
                r,
                self.entry_key(state, context),
                self.frame_key(&state, context),
            )),
        }
    }

    /// Follows `state`, reached as `parent` says: outside regions, visits it if it is
    /// new; in a region, explores the region from it if its key is new, and replays
    /// the region's ways out for its frame. `from_outside` is set for a state reached
    /// by a key pressed outside every region, which is pressed once.
    fn follow(&mut self, state: State, context: Context, parent: Parent, from_outside: bool) {
        self.note_values(&state, &context);
        let key = self.key(state, &context);
        let Some(region) = context.region else {
            if !self.seen.contains(&key)
                && let Some(n) = self.push(state, parent)
            {
                self.seen.insert(key);
                self.queue.push_back(n);
            }
            return;
        };
        let frame = Self::frame(&state, &context);
        let frame_key = self.frame_key(&state, &context);
        // The ways out are replayed from those of node `via`, and the paths found from
        // node `start`, whose state is the entry's but for the frame.
        let (via, start) = if self.is_loose(region) {
            // An entry into a region with loose bits is taken as the region state its
            // key is, which stands for those the region's moves lead to and back from.
            let start = match self.region_nodes.get(&(region, key)) {
                Some(&n) => n,
                None => {
                    let Some(n) = self.push(state, parent) else {
                        return;
                    };
                    self.region_nodes.insert((region, key), n);
                    self.explore_region(region, n, &context);
                    if self.bounded {
                        return;
                    }
                    n
                }
            };
            let class = self.class(start);
            if !self.loose_pairs.insert((class, frame_key)) {
                return;
            }
            (class, start)
        } else {
            let entry_key = self.entry_key(state, &context);
            // The screens are entered once from each state outside the regions, so their
            // entries need no record.
            if !(from_outside && region == self.screen_region())
                && !self.pairs.insert((region, entry_key, frame_key))
            {
                return;
            }
            let via = match self.entries.get(&(region, entry_key)) {
                Some(&via) => via,
                None => {
                    let Some(via) = self.push(state, parent) else {
                        return;
                    };
                    self.entries.insert((region, entry_key), via);
                    // An entry taken as a region state met before (but for registers the
                    // exploration does not track) still has its own moves.
                    self.region_nodes.entry((region, key)).or_insert(via);
                    self.explore_region(region, via, &context);
                    via
                }
            };
            (via, via)
        };
        let replays = self.replays_from(via);
        if !from_outside {
            self.recall.clear();
        }
        let mut entry = (self.nodes[start].state == state).then_some(start);
        for &(exit, button, key, jump, entered) in replays.iter() {
            if self.bounded {
                return;
            }
            if from_outside && self.replayed_frame != frame {
                self.replayed.clear();
                self.replayed_frame = frame;
            }
            let replayed = match jump {
                Some((at, registers)) => Replayed::Jump(at, registers),
                None => Replayed::Exit(exit, button, key),
            };
            if from_outside && !self.replayed.insert(replayed) {
                continue;
            }
            let mut from = self.nodes[exit].state;
            from.button = button;
            for (g, value) in from.registers.gprms.iter_mut().enumerate() {
                *value = *value & !context.frame[g] | frame[g];
            }
            let notes = &mut self.notes;
            let next =
                match self
                    .vm
                    .press_recalling(from, key, &mut |n| notes.note(n), &mut self.recall)
                {
                    Ok(next) => next,
                    Err(fault) => {
                        self.notes.faults.push(fault);
                        continue;
                    }
                };
            let to = self.context(&next);
            // The values the bits of the areas outside regions leave the region with,
            // which a region with loose bits changes.
            self.note_values(&next, &to);
            if self.area_keys.iter().any(|k| {
                (0..GPRMS as usize)
                    .any(|g| (from.registers.gprms[g] ^ next.registers.gprms[g]) & k[g] != 0)
            }) {
                let mut taint = Taint::new(&self.outside_area_bits, &NO_BITS);
                if self
                    .vm
                    .press_tainted(from, key, &mut |_| {}, &mut taint)
                    .is_ok()
                {
                    let mut outside = context;
                    outside.areas = 0;
                    self.note_key_changes(&from, &next, &outside, &taint);
                }
            }
            // Taken to keep the bits of the areas it enters.
            self.note_entry(from, key, entered | to.areas & !context.areas);
            if self.known(next, &to) {
                continue;
            }
            let entry = match entry {
                Some(n) => n,
                None => {
                    let Some(n) = self.push(state, parent) else {
                        return;
                    };
                    entry = Some(n);
                    n
                }
            };
            self.pending.push_back((
                next,
                to,
                Parent::Replay {
                    entry,
                    via: start,
                    exit,
                    button,
                    key,
                },
            ));
        }
    }

    /// Explores region `region` from node `start`, which is in it, as far as moves
    /// that keep its frame `context.frame` lead, noting its ways out. Ways out
    /// followed once are queued.
    fn explore_region(&mut self, region: usize, start: usize, context: &Context) {
        let frame = context.frame;
        let mut queue = VecDeque::from([start]);
        while let Some(n) = queue.pop_front() {
            let state = self.nodes[n].state;
            let here = self.context(&state);
            let keypad = self.options.keypad_once && self.typing.contains_key(&state.menu);
            let mut edges = Vec::new();
            let mut exits = Vec::new();
            let mut jumps = BTreeSet::new();
            for (button, key) in self.moves(&state) {
                let Some((next, to, taint, entered)) =
                    self.press(State { button, ..state }, key, &here)
                else {
                    continue;
                };
                if region != self.screen_region()
                    && to.region == Some(self.screen_region())
                    && taint.keeps(&frame)
                    && entered == 0
                {
                    let call = (n, button, key);
                    let (more, new, back) =
                        self.call(region, call, next, (&here, &to), &frame, &mut jumps);
                    queue.extend(new);
                    if self.bounded {
                        return;
                    }
                    if back {
                        // One way to each state is enough for the paths.
                        for edge in more {
                            if edges.iter().all(|e: &Edge| e.to != edge.to) {
                                edges.push(edge);
                            }
                        }
                        continue;
                    }
                    // Otherwise taken as a way out of the region.
                }
                // A keypad explored once is left once, whatever the state it was entered
                // in: its moves stay on the keypads.
                let leaves_keypad = keypad && !self.typing.contains_key(&next.menu);
                if to.region == Some(region) && taint.keeps(&frame) && !leaves_keypad {
                    self.note_values(&next, &to);
                    self.note_changes(&here, &state, &next);
                    // Each node's moves are met once.
                    if entered != 0 {
                        self.region_entries.push((n, button, key, entered));
                    }
                    let next_key = self.key(next, &to);
                    let target = match self.region_nodes.get(&(region, next_key)) {
                        Some(&t) => t,
                        None => {
                            let Some(t) = self.push(
                                next,
                                Parent::Press {
                                    from: n,
                                    button,
                                    key,
                                },
                            ) else {
                                return;
                            };
                            self.region_nodes.insert((region, next_key), t);
                            queue.push_back(t);
                            t
                        }
                    };
                    edges.push(Edge {
                        to: target,
                        button,
                        call: NO_CALL,
                        key,
                    });
                    continue;
                }
                // A keypad explored once leaves it once, whatever the frame.
                let exit = if keypad || taint.forgets(&to.dead) {
                    Exit::Once
                } else {
                    Exit::Replayed
                };
                match exit {
                    Exit::Once => {
                        self.note_entry(State { button, ..state }, key, entered);
                        self.pending.push_back((
                            next,
                            to,
                            Parent::Press {
                                from: n,
                                button,
                                key,
                            },
                        ));
                    }
                    Exit::Replayed => {
                        // Ways out that jump to the same menu with the same registers but
                        // for the frame, which they keep, lead to the same state; and so
                        // do those that jump to a scene's menu and stay in the scene, with
                        // the same registers but for bits dead there (the state of the
                        // part of the game left, say).
                        let jump = taint.jump.map(|(at, mut registers)| {
                            let dead = self.dead_in(at, &next);
                            for (g, value) in registers.gprms.iter_mut().enumerate() {
                                *value &= !(frame[g] | dead[g]);
                            }
                            (at, registers)
                        });
                        exits.push((button, key, jump, entered));
                    }
                }
            }
            self.edges.insert(n, edges);
            self.exits.insert(n, exits);
        }
    }

    /// Follows `call`, a key press (the node, the button selected and the key) in region
    /// `region` that shows the disc's own screens at `next`, in context `to`: the screens
    /// are explored once for each entry key, without their frame (which holds the
    /// region's, `frame`), and their ways out are replayed with the frame of `next`.
    /// Each that leads back into the region keeping its frame, as the machine follows
    /// it bit by bit, is a move of the region, and so is the call: the moves, the
    /// region nodes first met, to explore, and whether every way out leads back so
    /// (otherwise, or at the bound, the call is a way out of the region). `jumps` are
    /// those the ways out replayed for other calls from the same node made, which lead
    /// to the same states.
    fn call(
        &mut self,
        region: usize,
        call: (usize, u32, Key),
        next: State,
        contexts: (&Context, &Context),
        frame: &Bits,
        jumps: &mut BTreeSet<Jump>,
    ) -> (Vec<Edge>, Vec<usize>, bool) {
        let (from, button, key) = call;
        let (here, to) = contexts;
        let screens = self.screen_region();
        let entry_key = self.entry_key(next, to);
        let mut edges = Vec::new();
        let mut new = Vec::new();
        let via = match self.entries.get(&(screens, entry_key)) {
            Some(&via) => via,
            None => {
                let Some(via) = self.push(next, Parent::Press { from, button, key }) else {
                    return (edges, new, false);
                };
                self.entries.insert((screens, entry_key), via);
                let key = self.key(next, to);
                self.region_nodes.entry((screens, key)).or_insert(via);
                self.explore_region(screens, via, to);
                if self.bounded {
                    return (edges, new, false);
                }
                via
            }
        };
        let replays = self.replays_from(via);
        let screen_frame = Self::frame(&next, to);
        for &(exit, back_button, back_key, jump, _) in replays.iter() {
            if let Some(jump) = jump
                && !jumps.insert(jump)
            {
                continue;
            }
            let mut back = self.nodes[exit].state;
            back.button = back_button;
            for (g, value) in back.registers.gprms.iter_mut().enumerate() {
                *value = *value & !to.frame[g] | screen_frame[g];
            }
            let mut taint = Taint::new(frame, &NO_BITS);
            let notes = &mut self.notes;
            let result = self
                .vm
                .press_tainted(back, back_key, &mut |n| notes.note(n), &mut taint);
            let Ok(result) = result else {
                // Reported where the screens' exploration meets it.
                continue;
            };
            let there = self.context(&result);
            // The bits of the areas within the region that the state the screens were
            // shown from is outside of.
            let mut free = Taint::new(&here.free, &NO_BITS);
            let _ = self
                .vm
                .press_tainted(back, back_key, &mut |_| {}, &mut free);
            // Back in the region, keeping its frame (the bits of it the screens read
            // as they were), and depending on no area's bits but those of the areas
            // the state the screens were shown from is in.
            let read = (0..GPRMS as usize).any(|g| {
                (next.registers.gprms[g] ^ result.registers.gprms[g])
                    & frame[g]
                    & !self.options.screen_frame[g]
                    != 0
            });
            if there.region != Some(region)
                || !taint.keeps(frame)
                || read
                || self.entered_areas(here, &there, &free) != 0
            {
                return (edges, new, false);
            }
            self.note_values(&result, &there);
            let start = self.nodes[from].state;
            self.note_changes(here, &start, &result);
            let result_key = self.key(result, &there);
            let call = Call {
                button,
                key,
                via,
                exit,
                back_button,
                back_key,
            };
            let call = match self.call_numbers.get(&call) {
                Some(&number) => number,
                None => {
                    let number = u32::try_from(self.calls.len()).expect("fewer calls than 2^32");
                    self.calls.push(call);
                    self.call_numbers.insert(call, number);
                    number
                }
            };
            let target = match self.region_nodes.get(&(region, result_key)) {
                Some(&t) => t,
                None => {
                    let Some(t) = self.push(result, Parent::Call { from, call }) else {
                        return (edges, new, false);
                    };
                    self.region_nodes.insert((region, result_key), t);
                    new.push(t);
                    t
                }
            };
            edges.push(Edge {
                to: target,
                button,
                call,
                key,
            });
        }
        (edges, new, true)
    }

    /// The ways out to replay for an entry that first reaches region node `via`:
    /// those of every node its region's moves lead to from there.
    fn replays_from(&mut self, via: usize) -> Rc<Vec<Replay>> {
        if let Some(replays) = self.replays.get(&via) {
            return Rc::clone(replays);
        }
        let mut seen = BTreeSet::from([via]);
        let mut queue = VecDeque::from([via]);
        let mut replays = Vec::new();
        let mut jumps = BTreeSet::new();
        while let Some(n) = queue.pop_front() {
            for &(button, key, jump, entered) in self.exits.get(&n).into_iter().flatten() {
                if jump.is_none_or(|j| jumps.insert(j)) {
                    replays.push((n, button, key, jump, entered));
                }
            }
            for edge in self.edges.get(&n).into_iter().flatten() {
                if seen.insert(edge.to) {
                    queue.push_back(edge.to);
                }
            }
        }
        let replays = Rc::new(replays);
        self.replays.insert(via, Rc::clone(&replays));
        replays
    }

    /// Explores from first play, and with the state taken apart by components looks for
    /// play that shows each menu if `confirm` asks for it, given what was explored and
    /// found.
    fn run(
        mut self,
        confirm: &mut dyn FnMut(&Explored, &BTreeSet<Finding>) -> bool,
    ) -> (Explored, BTreeSet<Finding>) {
        let vm = self.vm;
        let start = {
            let notes = &mut self.notes;
            vm.start_noting(&mut |n| notes.note(n))
        };
        match start {
            Ok(first) if self.components.is_some() => self.explore_components(first),
            Ok(first) => {
                let context = self.context(&first);
                self.follow(first, context, Parent::Start, false);
            }
            Err(fault) => self.notes.faults.push(fault),
        }
        'explore: loop {
            if self.components.is_some() {
                break;
            }
            while let Some((state, context, parent)) = self.pending.pop_front() {
                if self.bounded {
                    break 'explore;
                }
                self.follow(state, context, parent, false);
            }
            if self.bounded {
                break;
            }
            let Some(n) = self.queue.pop_front() else {
                break;
            };
            let state = self.nodes[n].state;
            let context = self.context(&state);
            self.replayed.clear();
            self.recall.clear();
            for (button, key) in self.moves(&state) {
                if self.bounded {
                    break 'explore;
                }
                let Some((next, to, _, entered)) =
                    self.press(State { button, ..state }, key, &context)
                else {
                    continue;
                };
                self.note_entry(State { button, ..state }, key, entered);
                self.follow(
                    next,
                    to,
                    Parent::Press {
                        from: n,
                        button,
                        key,
                    },
                    true,
                );
            }
        }
        if !self.bounded && self.components.is_none() {
            self.find_class_preds();
            self.find_summaries();
            self.check_entries();
            self.check_region_entries();
        }
        let mut found = std::mem::take(&mut self.notes.found);
        if self.bounded {
            found.insert(Finding::StateBound {
                states: self.options.max_states,
            });
        }
        let disc = vm.disc();
        for fault in &self.notes.faults {
            let menu = match *fault {
                Fault::NoStill(menu) => menu,
                Fault::JumpLoop(menu) => menu,
                _ => continue,
            };
            let scene = disc.menu(menu).expect("entered menus exist").scene;
            found.insert(match fault {
                Fault::NoStill(_) => Finding::RunsPastEnd { menu, scene },
                _ => Finding::JumpLoop { menu, scene },
            });
        }
        let mut explored = Explored {
            start,
            found: None,
            components: self.components.is_some(),
            nodes: std::mem::take(&mut self.nodes),
            shown: std::mem::take(&mut self.shown),
            entered: std::mem::take(&mut self.notes.entered),
            way_out: std::mem::take(&mut self.notes.way_out),
            edges: std::mem::take(&mut self.edges),
            calls: std::mem::take(&mut self.calls),
            by_menu: self.options.by_menu,
        };
        if explored.components && confirm(&explored, &found) {
            let graph = self.take_graph(&explored.nodes);
            let explorer = &self;
            explored.found = Some(components::paths(
                &explored.nodes,
                &explored.shown,
                &vm,
                &graph,
                &|s| {
                    let context = explorer.context(&s);
                    explorer.key(s, &context)
                },
            ));
        }
        (explored, found)
    }
}

/// For each button of `menu`, in button order, the buttons the arrow keys select from
/// it, as bits in button order.
fn reach(menu: &Menu) -> Vec<u64> {
    let index = |number: u32| menu.buttons.iter().position(|b| b.number == number);
    (0..menu.buttons.len())
        .map(|i| {
            let mut bits = 1u64 << i;
            let mut queue = VecDeque::from([i]);
            while let Some(j) = queue.pop_front() {
                let b = &menu.buttons[j];
                for to in [b.up, b.down, b.left, b.right] {
                    if let Some(k) = index(to)
                        && bits & 1 << k == 0
                    {
                        bits |= 1 << k;
                        queue.push_back(k);
                    }
                }
            }
            bits
        })
        .collect()
}
