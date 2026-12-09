//! Reachability checks: explore the menu program breadth first from first play and
//! report what cannot be reached or left.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::str::FromStr;

use ld_compile::enter_code::{ACCUMULATORS, typed_words};
use ld_compile::savecode::SYMBOLS_PER_WORD;
use ld_compile::{Command, CompiledDisc, GPRMS, Gprms, Menu, MenuRef, ProgramRegister};
use ld_ir::{ButtonId, MediaRef, SceneId};
use serde::Serialize;
use thiserror::Error;

use crate::machine::{Fault, Key, Note, Origin, State, Vm};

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
    /// [`Finding::StateBound`].
    StateBound,
}

impl FindingKind {
    /// Every kind.
    pub const ALL: [FindingKind; 12] = [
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
pub const DEFAULT_MAX_STATES: usize = 1_000_000;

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

/// The shortest sequence of key presses from first play that shows a menu.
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
            text.push_str(&format!(
                "titleset {} menu {} ({}{look}): {keys}\n",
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
/// disc always gives the same paths. It only visits register values the program
/// produces from first play, up to `options.max_states` states, and does not tell
/// states apart by the values of `options.untracked`.
pub fn check(disc: &CompiledDisc, options: &Options) -> Report {
    let vm = Vm::new(disc);
    let stateless = disc.gprms_used.is_empty();
    let mut found = BTreeSet::new();
    check_targets(disc, &mut found);

    let explored = explore(&vm, options, &mut found);
    if explored.start == Err(Fault::NoStart) {
        found.insert(Finding::NoStart);
    }
    // The scenes play reaches: a menu shown, or a chain of commands only entered.
    let entered_chains = explored
        .entered
        .iter()
        .filter(|&&at| disc.menu(at).is_some_and(|m| m.still.is_none()));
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
        let reached = if m.still.is_some() {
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
        if m.still.is_none() {
            // A chain of commands only is never shown.
            continue;
        }
        if m.buttons.is_empty() {
            if !options.end_screens.contains(&scene) {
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
                    let state = explored.nodes[node].0;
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
            let state = explored.nodes[node].0;
            MenuPath {
                menu,
                scene: m.scene,
                look: look(disc, menu),
                keys: explored.keys(node),
                gprms: (!stateless).then_some(state.registers.gprms),
            }
        })
        .collect();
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

/// What the exploration from first play found.
struct Explored {
    /// The state first play leads to.
    start: Result<State, Fault>,
    /// Every state visited, in the order first reached, with the state and key it was
    /// first reached from.
    nodes: Vec<(State, Option<(usize, Key)>)>,
    /// For each menu shown, the first state visited on it.
    shown: BTreeMap<MenuRef, usize>,
    /// Every menu entered, shown or not.
    entered: BTreeSet<MenuRef>,
    /// The menus on which some button leads to another menu.
    way_out: BTreeSet<MenuRef>,
}

impl Explored {
    /// The keys that first reach node `node` from first play.
    fn keys(&self, mut node: usize) -> Vec<Key> {
        let mut keys = Vec::new();
        while let Some((from, key)) = self.nodes[node].1 {
            keys.push(key);
            node = from;
        }
        keys.reverse();
        keys
    }
}

/// Explores every state the keys reach from first play, breadth first, visiting at
/// most `options.max_states` and telling states apart by every register but
/// `options.untracked`, and adds to `found` what goes wrong on the way: chains that
/// run past their end, entry loops, reads of unwritten registers and overflows.
fn explore(vm: &Vm<'_>, options: &Options, found: &mut BTreeSet<Finding>) -> Explored {
    let max_states = options.max_states;
    let disc = vm.disc();
    // The keypads, by menu, with the number of symbols typed on each, and the "code
    // not recognised" screen's menus (`None`).
    let typing: BTreeMap<MenuRef, Option<usize>> = disc
        .menus()
        .filter_map(|(at, m)| {
            let typed = (0..=SceneId::SAVE_CODE_SYMBOLS).find(|&t| SceneId::keypad(t) == m.scene);
            (typed.is_some() || m.scene == SceneId::CODE_NOT_RECOGNISED).then_some((at, typed))
        })
        .collect();
    // The words a prefix of each code given leaves in the save code's registers.
    let prefixes: BTreeSet<(usize, [u16; ACCUMULATORS.len()])> = options
        .codes
        .iter()
        .flat_map(|code| (0..=code.len()).map(move |t| (t, typed_words(&code[..t]))))
        .collect();
    let accumulators = ACCUMULATORS.map(|r| usize::from(r.gprm()));
    // The state as the exploration tells it apart from others: untracked registers
    // at 0 (but whether they were written, kept), and on the keypads, if they are
    // explored once, every register but the save code's at 0, and those at 0 unless
    // they hold a prefix of a code given.
    let tracked = |mut state: State| {
        let gprms = &mut state.registers.gprms;
        let typed = typing.get(&state.menu);
        let words = typed.copied().flatten().map(|t| {
            let mut words = accumulators.map(|g| gprms[g]);
            for (w, word) in words.iter_mut().enumerate() {
                if t <= w * SYMBOLS_PER_WORD {
                    *word = 0;
                }
            }
            (t, words)
        });
        let keep = words.filter(|w| prefixes.contains(w));
        if options.keypad_once && typed.is_some() {
            for (g, value) in gprms.iter_mut().enumerate() {
                if !accumulators.contains(&g) {
                    *value = 0;
                }
            }
        }
        for g in options.untracked.iter() {
            let g = usize::from(g);
            gprms[g] = match (&keep, accumulators.iter().position(|&a| a == g)) {
                (Some((_, words)), Some(w)) => words[w],
                _ => 0,
            };
        }
        state
    };
    let mut entered = BTreeSet::new();
    let mut noted = BTreeSet::new();
    let mut note = |n: Note| match n {
        Note::Entered(menu) => {
            entered.insert(menu);
        }
        Note::UnwrittenRead {
            from,
            command,
            gprm,
        } => {
            noted.insert(Finding::UnwrittenRead {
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
            noted.insert(Finding::Overflow {
                from,
                command,
                gprm,
            });
        }
    };
    let mut faults = Vec::new();
    let start = vm.start_noting(&mut note);
    let mut nodes = Vec::new();
    let mut shown = BTreeMap::new();
    let mut way_out = BTreeSet::new();
    match start {
        Ok(first) => {
            let mut seen = BTreeSet::from([tracked(first)]);
            nodes.push((first, None));
            shown.insert(first.menu, 0);
            let mut next_node = 0;
            'explore: while next_node < nodes.len() {
                let (state, _) = nodes[next_node];
                for key in Key::ALL {
                    // A key whose command fails for a missing menu or button is
                    // reported by the static checks.
                    let next = match vm.press_noting(state, key, &mut note) {
                        Ok(next) => next,
                        Err(fault) => {
                            faults.push(fault);
                            continue;
                        }
                    };
                    if key == Key::Enter && next.menu != state.menu {
                        way_out.insert(state.menu);
                    }
                    if seen.contains(&tracked(next)) {
                        continue;
                    }
                    if nodes.len() >= max_states {
                        found.insert(Finding::StateBound { states: max_states });
                        break 'explore;
                    }
                    seen.insert(tracked(next));
                    shown.entry(next.menu).or_insert(nodes.len());
                    nodes.push((next, Some((next_node, key))));
                }
                next_node += 1;
            }
        }
        Err(fault) => faults.push(fault),
    }
    found.append(&mut noted);
    for fault in faults {
        let menu = match fault {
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
    Explored {
        start,
        nodes,
        shown,
        entered,
        way_out,
    }
}
