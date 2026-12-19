//! Lowering with game state: every card reachable in some state becomes a scene with a
//! still for each look its state can give it, and every hotspot becomes one button for
//! each thing it does (the state it changes, then the card it goes to), shown only in
//! the states where it does that. `docs/lowering.md` (Lowering with state) describes
//! the rules.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Seek};

use ld_cache::Digest;
use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Condition, ContentHash, Disc, Effect, Life,
    MediaKind, MediaRef, Scene, SceneId, SourceRect, SourceSize, VariableId, Variant,
};
use ld_mohawk::{Action as HotspotAction, Archive, CardImage, CardTarget, Opcode, ScriptEntry};

use crate::actions::{
    Band, Case, ControlButton, Left, TRAPPED_ENDINGS, When, Write, control_buttons, handler_cases,
    hotspot_buttons, hover_buttons, named_control_buttons, operated_by, puzzle_of, script_buttons,
    set_cases, take_from_vault, take_page, target_buttons, toggle_cases, vault_page,
};
use crate::background;
use crate::book::{BOOK_INIT, BOOK_PAGE, BOOKS};
use crate::checkpoints::checkpoints;
use crate::click_sounds::{self, ClickSound, Hearing, Plays, chosen, handler_sound};
use crate::clock;
use crate::code_lock;
use crate::copies;
use crate::drawers;
use crate::fireplace;
use crate::gears;
use crate::generator;
use crate::handlers::{HOVER_KIND, control_handlers, control_words};
use crate::imager;
use crate::links::link_target;
use crate::loops::{self, CardLoop, LoopMovie};
use crate::lower::{hint, read_still, source_rect};
use crate::music::{self, Background};
use crate::nav::{
    HANDLER_KINDS, NO_VARIABLE, changes_state, default_cursor, entries, first_change, zoom_sources,
};
use crate::observatory;
use crate::pages::pages;
use crate::receiver;
use crate::rocket::{self, SliderPanel};
use crate::safe;
use crate::sound_lock;
use crate::state::{ReadKey, StateModel, Tri, factor, in_set};
use crate::tower::{MAP_BUILDINGS, TOWER, map_line};
use crate::tree::{MATCH_HOTSPOT, MATCHBOX_CARD};
use crate::variants::{IMAGE_SWITCH_KINDS, SCRATCH, THIS_HOTSPOT};
use crate::{
    Card, Error, HotspotClass, ImageRef, Kind, Lowering, MAX_BUTTONS, NavGraph, Report, Stack,
    Still, StillLayer, StillLine, StillMovie, VariableIndex, lookup,
};

/// The most combinations of values that the reads of one card's look, or of one
/// scene's buttons, may have.
pub const MAX_STATES: usize = 1 << 16;

/// What a further button of the same hotspot adds to the hotspot's position to make its
/// ID.
pub const BUTTON_ID_STEP: u32 = 100;

/// The flag bit of a hotspot whose image list is drawn.
const DRAWS_IMAGES: u16 = 1;
/// The flag bit of a hotspot that can be clicked.
const ENABLED: u16 = 2;
/// The flag bit of a zip-mode hotspot.
const ZIP_MODE: u16 = 8;
/// The image ID in an image list that stands for the card's own image.
const CARD_IMAGE: u16 = 0xFFFF;
/// The image ID in an image list that draws nothing (*guess*: no image has it, and the
/// tree's list uses it for the positions where the tree is out of sight).
const NO_IMAGE: u16 = 0;

/// How an `INIT` handler enables its target hotspot.
#[derive(Clone, Copy, Debug)]
enum Enables {
    /// While the variable is not 0.
    WhenSet(u16),
    /// While the variable is within the handler's two arguments, inclusive.
    InRange(u16),
    /// While the variable the handler's variable word names is not 0, whether or not
    /// the data enables the hotspot.
    WordSet,
}

/// `INIT` handlers that enable their target hotspot under a condition, by archive and
/// handler: Myst Island's ship (204) and tree alcove (217); Mechanical's thrones' ways
/// through, by their panels (200).
const HANDLER_ENABLES: &[(&str, u16, Enables)] = &[
    ("myst", 204, Enables::WhenSet(10)),
    ("myst", 217, Enables::InRange(72)),
    ("mechan", 200, Enables::WordSet),
];

/// Hotspots that the disc takes as enabled, by archive, card and hotspot, though the
/// data enables them only by a script of their card that sets no variable: opening
/// something whose open state is only a picture. Myst Island's matchbox (`tree.rs`):
/// the match is taken once the lid is opened. Channelwood's book room elevator, from
/// below (card 3230): its car is stepped into once its door is opened.
const OPENED: &[(&str, u16, u16)] = &[("myst", MATCHBOX_CARD, MATCH_HOTSPOT), ("channel", 3230, 2)];

/// Hotspots that a script of their card turns on or off as it changes a variable
/// through a handler or a toggle, which the disc takes as enabled while the variable
/// has a value, by archive, card, hotspot, variable and value: Stoneship's way into a
/// brother's room once its door is opened (cards 2255 and 2294, var 18), and the Myst
/// book on the ship's cabin's table once it is raised (card 2080, var 20); Channelwood's
/// Sirrus's bed drawer (card 3318, var 18), opened while shut, and its red page and
/// shutting it while open.
const ENABLED_WITH: &[(&str, u16, u16, u16, u16)] = &[
    ("stone", 2255, 2, 18, 1),
    ("stone", 2294, 1, 18, 1),
    ("stone", 2080, 0, 20, 1),
    ("channel", 3318, 0, 18, 0),
    ("channel", 3318, 1, 18, 1),
    ("channel", 3318, 11, 18, 1),
];

/// `INIT` handlers that draw image lists their card does not draw itself, by archive and
/// handler: the variables whose lists the disc draws. Myst Island's tower map (202) draws
/// a building for each marker switch; the disc draws those of the four that the tower's
/// positions are lined up with (`tower.rs`). Selenitic's receiver (203) draws the
/// arrows' lights (`receiver.rs`).
const HANDLER_DRAWS: &[(&str, u16, &[u16])] = &[
    ("myst", 202, &MAP_BUILDINGS),
    ("selen", receiver::RECEIVER_INIT, &receiver::LIGHTS),
];

/// `INIT` handlers that draw a line by a variable, by archive and handler: the variable,
/// and the line for each of its values. Myst Island's tower map (202) draws the tower's
/// line.
const HANDLER_LINES: &[(&str, u16, u16, LineOf)] = &[("myst", 202, TOWER, map_line)];

/// Book cards whose `INIT` book handler draws the page shown by a variable, by archive:
/// the cards with where the page's top-left corner goes, and the variable. The
/// handler's first two arguments are the number of pages and the first page's image,
/// the others following it. Myst Island's combination book and journals (`book.rs`).
const BOOK_PAGES: &[(&str, &[BookCard], u16)] = &[("myst", &BOOKS, BOOK_PAGE)];

/// A book card, and where its pages' top-left corner goes, in source pixels.
type BookCard = (u16, (i32, i32));

/// The controls a card of a combination panel draws at rest, by archive and card: each
/// card of the panel (its own and the close-ups of its controls) draws only its own
/// control, the others at their initial values, where drawing them all would give a
/// look for each combination. Myst Island's cabin safe, generator, rocket and
/// observatory, Mechanical's code lock and Selenitic's sound lock; `None` where a card
/// is no such card.
fn at_rest(stack: &str, card: u16) -> Vec<Option<Vec<u16>>> {
    match stack {
        "myst" => vec![
            clock::at_rest(card),
            safe::at_rest(card),
            generator::at_rest(card),
            rocket::at_rest(card),
            observatory::at_rest(card),
        ],
        "mechan" => vec![code_lock::at_rest(card)],
        "selen" => vec![sound_lock::at_rest(card)],
        _ => Vec::new(),
    }
}

/// The panels of sliders drawn at their notes, by archive: Myst Island's rocket and
/// Selenitic's sound lock.
fn slider_panel(stack: &str) -> Option<&'static SliderPanel> {
    match stack {
        "myst" => Some(&rocket::SLIDER_PANEL),
        "selen" => Some(&sound_lock::SLIDER_PANEL),
        _ => None,
    }
}

/// The state a card of a panel keeps for the panel's other cards, though it does not
/// read it, so that going from one of the panel's cards to another keeps it, by archive
/// and card: Myst Island's fireplace grid, whose halves each read only their own rows,
/// the observatory, of whose cards only the panel's reads the flags that the parts'
/// close-ups keep, each its own, and Selenitic's receiver, each of whose cards reads
/// only its own source's angle.
fn kept_on(stack: &str, card: u16) -> &'static [u16] {
    match stack {
        "myst" if observatory::is_panel(card) => {
            &[observatory::AT_CLUES, observatory::YEAR_AT_CLUES]
        }
        "myst" => fireplace::kept_on(card),
        "selen" => receiver::kept_on(card),
        _ => &[],
    }
}

/// The line drawn for each value of a variable, if any.
type LineOf = fn(u16) -> Option<StillLine>;

/// A restriction of reads to sets of values, all of which must hold; `None` never holds.
type Guard = Option<Vec<(ReadKey, BTreeSet<u16>)>>;

fn and(a: &Guard, b: &Guard) -> Guard {
    let (a, b) = (a.as_ref()?, b.as_ref()?);
    let mut out = a.clone();
    for (key, set) in b {
        match out.iter_mut().find(|(k, _)| k == key) {
            Some((_, have)) => {
                *have = have.intersection(set).copied().collect();
                if have.is_empty() {
                    return None;
                }
            }
            None => out.push((*key, set.clone())),
        }
    }
    Some(out)
}

/// Where a hotspot leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum To {
    /// Nowhere: the card is shown again in the new state.
    Stay,
    /// To the card.
    Card(u16),
    /// To the card, remembering this one.
    ZoomIn(u16),
    /// Back to the card remembered.
    Back,
    /// To another age on the disc: the scene a link to it arrives in.
    Link(SceneId),
}

/// A button a hotspot gives, before scenes are known.
#[derive(Clone, Debug)]
struct Planned {
    index: u16,
    rect: SourceRect,
    hint: ButtonHint,
    effects: Vec<Effect>,
    to: To,
    guard: Vec<(ReadKey, BTreeSet<u16>)>,
    /// The sounds the click plays.
    sounds: Vec<ClickSound>,
}

impl Planned {
    /// Whether the button only plays sounds: it changes nothing and stays on its card.
    fn idle(&self) -> bool {
        self.to == To::Stay && self.effects.is_empty()
    }
}

/// What clicking does in the states where a guard holds: the effects, in order, then
/// the move, and the sounds it plays.
#[derive(Clone, Debug)]
struct Branch {
    guard: Vec<(ReadKey, BTreeSet<u16>)>,
    effects: Vec<Effect>,
    to: To,
    sounds: Vec<ClickSound>,
}

/// A branch while a script's entries are run: the move is known once an entry makes it.
#[derive(Clone, Debug)]
struct Partial {
    guard: Vec<(ReadKey, BTreeSet<u16>)>,
    effects: Vec<Effect>,
    to: Option<To>,
    hearing: Hearing,
}

impl Partial {
    /// Before the first entry: every state, nothing done.
    fn start() -> Self {
        Self {
            guard: Vec::new(),
            effects: Vec::new(),
            to: None,
            hearing: Hearing::default(),
        }
    }
}

/// The buttons of one card, and what it left out.
#[derive(Default)]
struct CardPlan {
    buttons: Vec<Planned>,
    /// The effects of the card's `INIT` script.
    on_enter: Vec<Effect>,
    zip: usize,
    /// The hotspots that change state and whose every branch was lowered.
    lowered: usize,
    /// The hotspots that change state and that were left, at least in part, and why.
    left: Vec<Left>,
    never_enabled: usize,
}

/// A scene: a card, and for a card zoomed into from several cards, the card it was
/// zoomed into from.
type SceneKey = (u16, Option<u16>);

fn scene_id((card, origin): SceneKey) -> SceneId {
    SceneId(origin.map_or(0, |o| u32::from(o) << 16) | u32::from(card))
}

/// What the stateful lowering adds to the report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateReport {
    /// The IR variables.
    pub variables: usize,
    /// The buttons shown only when a condition holds.
    pub guarded_buttons: usize,
    /// The scenes with more than one still.
    pub varying_scenes: usize,
    /// The variants over all scenes: the stills each scene shows beyond its default.
    pub variants: usize,
    /// The distinct stills drawn over with parts of other images.
    pub composited: usize,
    /// The scenes added for cards zoomed into from several cards: one per card beyond
    /// the first.
    pub zoom_copies: usize,
    /// The scenes added by splitting scenes into hidden copies by a range of their
    /// state: one per copy beyond the first.
    pub copies: usize,
    /// The zip-mode hotspots of the lowered cards, which become no button.
    pub zip_hotspots: usize,
    /// The hotspots of the lowered cards that change state, or are controls, and whose
    /// every branch became buttons.
    pub actions_lowered: usize,
    /// The hotspots of the lowered cards that change state, or are controls, and that
    /// were left without a button, at least in one branch, by the puzzle they belong to
    /// (or `links to other ages`).
    pub actions_left: BTreeMap<&'static str, usize>,
    /// Those left because what they do is not understood or not expressed yet.
    pub actions_unknown: usize,
    /// The hotspots of the lowered cards that are disabled and that nothing the
    /// lowering follows enables.
    pub never_enabled: usize,
    /// The states of the scenes' button variables in which no button is shown, over
    /// every combination of their values: states that only a hotspot left without a
    /// button could leave.
    pub dead_states: usize,
    /// The scenes with such states, in ID order.
    pub waiting: Vec<SceneId>,
    /// The computed variables read at their initial value, as the lowering cannot yet
    /// express them, with the number of places that read each.
    pub unlowered: BTreeMap<u16, usize>,
    /// The movies the scenes play as clips, by name, each with the number of places
    /// that play it: a scene that plays it on arrival or as a look's motion, or a
    /// button.
    pub movies: BTreeMap<String, usize>,
    /// The buttons that play the sounds of their clicks.
    pub click_sounds: usize,
    /// The buttons whose clicks' sounds were left out, as the looks they are held over
    /// depend on too much state.
    pub click_sounds_left: usize,
    /// The looks that start music on arrival: those with a cue of music.
    pub cues: usize,
    /// The still looks that hold a sound under them.
    pub held_sounds: usize,
}

/// The movies `disc`'s scenes play, by name, each with the number of places that play
/// it, from how each clip is made (`clips`).
fn movies_played(
    disc: &Disc,
    clips: &BTreeMap<ContentHash, crate::ClipSource>,
) -> BTreeMap<String, usize> {
    let mut movies = BTreeMap::new();
    for scene in &disc.scenes {
        let arrival = scene.clips.iter().chain(&scene.motion);
        let looks = scene.variants.iter().filter_map(|v| v.motion.as_ref());
        let mut places: Vec<BTreeSet<&str>> = vec![
            arrival
                .chain(looks)
                .filter_map(|c| clips.get(&c.media.hash))
                .flat_map(crate::ClipSource::movies)
                .collect(),
        ];
        for b in &scene.buttons {
            places.push(
                b.action
                    .clips
                    .iter()
                    .filter_map(|c| clips.get(&c.media.hash))
                    .flat_map(crate::ClipSource::movies)
                    .collect(),
            );
        }
        for movie in places.into_iter().flatten() {
            *movies.entry(movie.to_owned()).or_default() += 1;
        }
    }
    movies
}

/// An image resource read for a still.
#[derive(Clone, Copy)]
struct ImageInfo {
    image: ImageRef,
    hash: ContentHash,
    size: SourceSize,
}

struct Lowerer<'a, R> {
    stack: &'a Stack,
    /// The stack as its archive gives it, before the redesigns add cards and hotspots.
    original: &'a Stack,
    /// The archives of the ages on the disc, which links may go to.
    ages: &'a [&'a str],
    archive: &'a mut Archive<R>,
    model: StateModel<'a>,
    reads: BTreeMap<ReadKey, crate::state::Read>,
    images: BTreeMap<u16, ImageInfo>,
    stills: BTreeMap<ContentHash, Still>,
}

impl<R: Read + Seek> Lowerer<'_, R> {
    fn read(&mut self, card: &Card, number: u16) -> (ReadKey, crate::state::Read) {
        let key = self.model.key(card.id, number);
        if let Some(read) = self.reads.get(&key) {
            return (key, *read);
        }
        let read = self.model.read(card, number);
        self.reads.insert(key, read);
        (key, read)
    }

    /// A guard that a read gives one of `set`; `Some(empty)` if the read is fixed and
    /// gives one, `None` if it is fixed and does not.
    fn guard(&mut self, card: &Card, number: u16, set: BTreeSet<u16>) -> Guard {
        let (key, read) = self.read(card, number);
        match read.source {
            crate::state::Source::Fixed(value) => set.contains(&value).then(Vec::new),
            _ => {
                let set: BTreeSet<u16> = set.into_iter().filter(|&v| v < read.values).collect();
                (!set.is_empty()).then(|| vec![(key, set)])
            }
        }
    }

    fn image(&mut self, card: u16, id: u16) -> Result<ImageInfo, Error> {
        if let Some(info) = self.images.get(&id) {
            return Ok(*info);
        }
        let (image, hash, size) = read_still(self.archive, card, id)?;
        let info = ImageInfo { image, hash, size };
        self.images.insert(id, info);
        Ok(info)
    }

    /// The guard that `when`, read as the card's state after `effects`, puts on the
    /// state before them: `Ok(None)` if it can never hold.
    fn before(&mut self, card: &Card, when: &When, effects: &[Effect]) -> Result<Guard, Left> {
        let mut guard: Guard = Some(Vec::new());
        for (number, set) in when {
            let (key, read) = self.read(card, *number);
            let sources = self.model.sources_of(&read);
            let touched: Vec<&Effect> = effects
                .iter()
                .filter(|e| sources.contains(&e.variable()))
                .collect();
            let part = match read.source {
                _ if touched.is_empty() => self.guard(card, *number, set.clone()),
                crate::state::Source::Stored(id) => {
                    let values = self.model.range(id).0;
                    let set: BTreeSet<u16> = (0..values)
                        .filter(|&v| {
                            set.contains(&touched.iter().fold(v, |v, e| e.apply(v, values)))
                        })
                        .collect();
                    if set.len() == usize::from(values) {
                        Some(Vec::new())
                    } else {
                        (!set.is_empty()).then(|| vec![(key, set)])
                    }
                }
                _ => return Err(Left::Unknown),
            };
            guard = and(&guard, &part);
            if guard.is_none() {
                break;
            }
        }
        Ok(guard)
    }

    /// The effect of a write on `card`; `Ok(None)` for a write to a number the disc
    /// keeps nothing for.
    fn effect(&mut self, card: &Card, write: Write) -> Result<Option<Effect>, Left> {
        let number = match write {
            Write::Set(n, _)
            | Write::Toggle(n)
            | Write::FlipBits(n, _)
            | Write::AddBit(n, _)
            | Write::Add(n, _)
            | Write::Subtract(n, _)
            | Write::Turn(n, _) => n,
        };
        let Some(variable) = self.model.variable(card, number) else {
            return match lookup(&self.stack.name, number).map(|v| v.kind) {
                Some(Kind::Constant(_)) => Ok(None),
                _ => Err(Left::Unknown),
            };
        };
        // Not `Lowerer::read`: a write is not a read, and state that is only written
        // is left out. State that only times an animation reads as fixed.
        if let crate::state::Source::Fixed(_) = self.model.read(card, number).source {
            return Ok(None);
        }
        let values = self.model.range(variable).0;
        Ok(Some(match write {
            Write::Set(_, value) if value < values => Effect::Set { variable, value },
            Write::Toggle(_) if values == 2 => Effect::Toggle { variable },
            Write::FlipBits(_, mask) if values.is_power_of_two() && mask < values => {
                Effect::FlipBits { variable, mask }
            }
            // A bit known to be clear is set by flipping it, which leaves the others as
            // they are rather than carrying into them.
            Write::AddBit(_, bit)
                if values.is_power_of_two() && bit.is_power_of_two() && bit < values =>
            {
                Effect::FlipBits {
                    variable,
                    mask: bit,
                }
            }
            Write::AddBit(_, amount) | Write::Add(_, amount) if amount < values => Effect::Add {
                variable,
                amount,
                at_end: AtEnd::Clamp,
            },
            Write::Turn(_, amount) if amount < values => Effect::Add {
                variable,
                amount,
                at_end: AtEnd::Wrap,
            },
            Write::Subtract(_, amount) if amount < values => Effect::Subtract {
                variable,
                amount,
                at_end: AtEnd::Clamp,
            },
            _ => return Err(Left::Unknown),
        }))
    }

    /// The cases of one script entry, in the state it runs in, `Ok(None)` for an entry
    /// that changes no state.
    fn cases(&mut self, card: &Card, entry: &ScriptEntry) -> Result<Option<Vec<Case>>, Left> {
        let stack = self.stack.name.as_str();
        let one = |write| {
            Some(vec![Case {
                when: Vec::new(),
                writes: vec![write],
                to: None,
            }])
        };
        Ok(match entry.opcode {
            Opcode::SetVariable => {
                let value = *entry.args.first().ok_or(Left::Unknown)?;
                set_cases(stack, entry.var, value).or_else(|| one(Write::Set(entry.var, value)))
            }
            Opcode::ToggleVariable => {
                toggle_cases(stack, entry.var).or_else(|| one(Write::Toggle(entry.var)))
            }
            Opcode::TakePage => {
                let (_, read) = self.read(card, entry.var);
                if let Some((page, there, gone)) = self.model.page_of(&read) {
                    Some(take_page(entry.var, page, there, gone))
                } else if let Some(page) = vault_page(stack, entry.var) {
                    Some(take_from_vault(page))
                } else {
                    return Err(Left::Unknown);
                }
            }
            Opcode::ChangeStack => return Err(Left::Link),
            Opcode::Handler(n) => match handler_cases(stack, n, entry) {
                Some(cases) => Some(cases),
                None if !changes_state(stack, entry) => None,
                None => return Err(puzzle_of(stack, n).map_or(Left::Unknown, Left::Puzzle)),
            },
            // Hotspots turned on and off follow the variable the same script sets.
            _ => None,
        })
    }

    /// The partial branches after what `entry` does to their sounds: a sound chosen by a
    /// variable (opcode 31) splits them by the value it has there.
    fn hear(&mut self, card: &Card, partials: Vec<Partial>, entry: &ScriptEntry) -> Vec<Partial> {
        if entry.opcode != Opcode::PlaySoundForVariable {
            return partials
                .into_iter()
                .map(|mut p| {
                    p.hearing.hear(entry);
                    p
                })
                .collect();
        }
        let (_, read) = self.read(card, entry.var);
        let mut next = Vec::new();
        'partials: for partial in partials {
            let mut split = Vec::new();
            for value in read.domain() {
                let when: When = vec![(entry.var, BTreeSet::from([value]))];
                let Ok(before) = self.before(card, &when, &partial.effects) else {
                    // A variable the lowering cannot follow chooses no sound.
                    next.push(partial);
                    continue 'partials;
                };
                let Some(guard) = and(&Some(partial.guard.clone()), &before) else {
                    continue;
                };
                let mut hearing = partial.hearing.clone();
                hearing.start(chosen(entry, value));
                split.push(Partial {
                    guard,
                    hearing,
                    ..partial.clone()
                });
            }
            next.extend(split);
        }
        next
    }

    /// The parts of `guard` where none of `cases` holds, as guards that do not overlap.
    fn rest(&mut self, guard: &[(ReadKey, BTreeSet<u16>)], cases: &[Guard]) -> Vec<Guard> {
        let mut rest: Vec<Guard> = vec![Some(guard.to_vec())];
        for case in cases.iter().flatten() {
            let mut next = Vec::new();
            for part in rest.iter().flatten() {
                let mut prefix: Guard = Some(part.clone());
                for (key, set) in case {
                    let values = self.reads[key].values;
                    let others: BTreeSet<u16> = (0..values).filter(|v| !set.contains(v)).collect();
                    let outside = and(&prefix, &(!others.is_empty()).then(|| vec![(*key, others)]));
                    if outside.is_some() {
                        next.push(outside);
                    }
                    prefix = and(&prefix, &Some(vec![(*key, set.clone())]));
                    if prefix.is_none() {
                        break;
                    }
                }
            }
            rest = next;
        }
        rest
    }

    /// What a script does: its branches, or why it is left. A script left as not
    /// understood that calls a handler of a puzzle is left for that puzzle.
    fn run(
        &mut self,
        card: &Card,
        destination: u16,
        entries: &[ScriptEntry],
    ) -> Result<Vec<Branch>, Left> {
        self.run_entries(card, destination, entries).map_err(|why| {
            let stack = self.stack.name.as_str();
            let puzzle = entries.iter().find_map(|e| match e.opcode {
                Opcode::Handler(n) => puzzle_of(stack, n),
                _ => None,
            });
            match (why, puzzle) {
                (Left::Unknown, Some(name)) => Left::Puzzle(name),
                _ => why,
            }
        })
    }

    /// The partial branches after one entry's cases, from those before it.
    fn step(
        &mut self,
        card: &Card,
        partials: &[Partial],
        cases: &[Case],
    ) -> Result<Vec<Partial>, Left> {
        self.step_with(card, partials, cases, None)
    }

    /// [`step`](Self::step), where a case that changes something plays `sound`.
    fn step_with(
        &mut self,
        card: &Card,
        partials: &[Partial],
        cases: &[Case],
        sound: Option<u16>,
    ) -> Result<Vec<Partial>, Left> {
        let mut next = Vec::new();
        for partial in partials {
            let mut guards = Vec::new();
            for case in cases {
                let before = self.before(card, &case.when, &partial.effects)?;
                let guard = and(&Some(partial.guard.clone()), &before);
                guards.push(guard.clone());
                let Some(guard) = guard else { continue };
                let mut effects = partial.effects.clone();
                for &write in &case.writes {
                    effects.extend(self.effect(card, write)?);
                }
                let to = partial.to.or_else(|| {
                    case.to
                        .filter(|c| self.stack.cards.contains_key(c))
                        .map(To::Card)
                });
                let mut hearing = partial.hearing.clone();
                if let Some(id) = sound.filter(|_| !case.writes.is_empty() || case.to.is_some()) {
                    hearing.start(id);
                }
                next.push(Partial {
                    guard,
                    effects,
                    to,
                    hearing,
                });
            }
            for guard in self.rest(&partial.guard, &guards).into_iter().flatten() {
                next.push(Partial {
                    guard,
                    ..partial.clone()
                });
            }
        }
        Ok(next)
    }

    /// The branches of a control carried as a button: its cases, each shown again in
    /// its new state unless it goes to a card.
    fn run_control(&mut self, card: &Card, cases: &[Case]) -> Result<Vec<Branch>, Left> {
        let mut branches: Vec<Branch> = self
            .step(card, &[Partial::start()], cases)?
            .into_iter()
            .map(|p| Branch {
                guard: p.guard,
                effects: p.effects,
                to: p.to.unwrap_or(To::Stay),
                sounds: Vec::new(),
            })
            .collect();
        branches.retain(|b| b.to != To::Stay || !b.effects.is_empty());
        Ok(branches)
    }

    fn run_entries(
        &mut self,
        card: &Card,
        destination: u16,
        entries: &[ScriptEntry],
    ) -> Result<Vec<Branch>, Left> {
        let mut partials = vec![Partial::start()];
        for entry in entries {
            // A handler plays its own sound, if any, then its movie.
            let handler = matches!(entry.opcode, Opcode::Handler(_));
            let sound = match entry.opcode {
                Opcode::Handler(n) => handler_sound(&self.stack.name, n, entry),
                _ => None,
            };
            if !handler {
                partials = self.hear(card, partials, entry);
            }
            if let Some((id, Plays::Always)) = sound {
                for partial in &mut partials {
                    partial.hearing.start(id);
                }
            }
            if entry.opcode == Opcode::ChangeStack {
                let to = entry
                    .args
                    .first()
                    .and_then(|&age| link_target(age, self.ages))
                    .ok_or(Left::Link)?;
                for partial in &mut partials {
                    partial.to.get_or_insert(To::Link(to));
                }
                continue;
            }
            if let Some(cases) = self.cases(card, entry)? {
                let on_change =
                    sound.and_then(|(id, plays)| (plays == Plays::OnChange).then_some(id));
                partials = self.step_with(card, &partials, &cases, on_change)?;
            }
            if handler {
                for partial in &mut partials {
                    partial.hearing.movie();
                }
            }
        }
        let moves = self.moves(card, destination, entries);
        let mut branches = Vec::new();
        for partial in partials {
            let sounds = partial.hearing.sounds();
            match partial.to {
                Some(to) => branches.push(Branch {
                    guard: partial.guard,
                    effects: partial.effects,
                    to,
                    sounds,
                }),
                None if moves.is_empty() => branches.push(Branch {
                    guard: partial.guard,
                    effects: partial.effects,
                    to: To::Stay,
                    sounds,
                }),
                None => {
                    for (guard, to) in &moves {
                        if let Some(guard) = and(&Some(partial.guard.clone()), guard) {
                            branches.push(Branch {
                                guard,
                                effects: partial.effects.clone(),
                                to: *to,
                                sounds: sounds.clone(),
                            });
                        }
                    }
                }
            }
        }
        branches.retain(|b| b.to != To::Stay || !b.effects.is_empty() || !b.sounds.is_empty());
        Ok(branches)
    }

    /// The unconditional effects of an `INIT` or `EXIT` script; entries that change
    /// state under a condition, or in ways not understood, are left out.
    fn card_script_effects(&mut self, card: &Card, entries: &[ScriptEntry]) -> Vec<Effect> {
        let mut effects = Vec::new();
        for entry in entries {
            let Ok(Some(cases)) = self.cases(card, entry) else {
                continue;
            };
            if let [case] = cases.as_slice()
                && case.when.is_empty()
                && case.to.is_none()
            {
                for &write in &case.writes {
                    if let Ok(Some(effect)) = self.effect(card, write) {
                        effects.push(effect);
                    }
                }
            }
        }
        effects
    }

    /// The cases of each entry of an `EXIT` script that changes state in a way the
    /// lowering carries, in order; entries left out change nothing.
    fn exit_cases(&mut self, card: &Card, entries: &[ScriptEntry]) -> Vec<Vec<Case>> {
        entries
            .iter()
            .filter_map(|entry| self.cases(card, entry).ok().flatten())
            .collect()
    }

    /// `branch`, which leaves the card, with the card's `EXIT` cases `on_exit` run
    /// after its own effects: one branch per case that can hold, and one for the
    /// states no case covers.
    fn leave(
        &mut self,
        card: &Card,
        branch: Branch,
        on_exit: &[Vec<Case>],
    ) -> Result<Vec<Branch>, Left> {
        let to = branch.to;
        let mut partials = vec![Partial {
            guard: branch.guard,
            effects: branch.effects,
            to: Some(to),
            hearing: Hearing::default(),
        }];
        for cases in on_exit {
            partials = self.step(card, &partials, cases)?;
        }
        Ok(partials
            .into_iter()
            .map(|p| Branch {
                guard: p.guard,
                effects: p.effects,
                to,
                sounds: branch.sounds.clone(),
            })
            .collect())
    }

    /// The cases of each entry of card `to`'s `INIT` script that changes state under a
    /// condition on state the moves into the card can read, in order: the moves into
    /// the card run them, as the card's entry would, while `on_enter` keeps the entries
    /// that change state in every state.
    fn arrival_cases(&mut self, to: &Card) -> Vec<Vec<Case>> {
        let Some(init) = &to.init else {
            return Vec::new();
        };
        init.entries
            .iter()
            .filter_map(|entry| self.cases(to, entry).ok().flatten())
            .filter(|cases| {
                let always = matches!(cases.as_slice(), [c] if c.when.is_empty() && c.to.is_none());
                let own = cases
                    .iter()
                    .any(|c| c.when.iter().any(|(n, _)| *n == SCRATCH));
                !always && !cases.is_empty() && !own
            })
            .collect()
    }

    /// `branch`, which goes to a card of the stack, with the card's arrival cases
    /// ([`arrival_cases`](Self::arrival_cases)) run after its effects: one branch per
    /// case that can hold, and one for the states no case covers.
    fn arrive(&mut self, branch: Branch) -> Result<Vec<Branch>, Left> {
        let (To::Card(card) | To::ZoomIn(card)) = branch.to else {
            return Ok(vec![branch]);
        };
        let stack = self.stack;
        let Some(to) = stack.cards.get(&card) else {
            return Ok(vec![branch]);
        };
        let on_arrival = self.arrival_cases(to);
        let mut partials = vec![Partial {
            guard: branch.guard,
            effects: branch.effects,
            to: Some(branch.to),
            hearing: Hearing::default(),
        }];
        for cases in &on_arrival {
            partials = self.step(to, &partials, cases)?;
        }
        Ok(partials
            .into_iter()
            .map(|p| Branch {
                guard: p.guard,
                effects: p.effects,
                to: branch.to,
                sounds: branch.sounds.clone(),
            })
            .collect())
    }

    /// Where a script's card change goes, each under a guard.
    fn moves(
        &mut self,
        card: &Card,
        destination: u16,
        entries: &[ScriptEntry],
    ) -> Vec<(Guard, To)> {
        let Some(change) = first_change(entries) else {
            return Vec::new();
        };
        let zoom = entries
            .iter()
            .find(|e| e.card_change().is_some())
            .is_some_and(|e| e.opcode == Opcode::ZoomIn);
        let exists = |c: u16| self.stack.cards.contains_key(&c);
        let moves = match change.target {
            CardTarget::Destination => vec![(Some(Vec::new()), destination)],
            CardTarget::Card(to) => vec![(Some(Vec::new()), to)],
            CardTarget::Remembered => return vec![(Some(Vec::new()), To::Back)],
            CardTarget::DestinationOr {
                variable,
                card: other,
            } => {
                let (_, read) = self.read(card, variable);
                let rest: BTreeSet<u16> = (1..read.values.max(2)).collect();
                vec![
                    (self.guard(card, variable, BTreeSet::from([0])), destination),
                    (self.guard(card, variable, rest), other),
                ]
            }
        };
        moves
            .into_iter()
            .filter(|&(_, to)| exists(to))
            .map(|(g, to)| (g, if zoom { To::ZoomIn(to) } else { To::Card(to) }))
            .collect()
    }

    /// The guard under which a hotspot is enabled, and whether it can never be.
    fn enabled(&mut self, card: &Card, index: u16, flags: u16) -> Guard {
        if OPENED.contains(&(self.stack.name.as_str(), card.id, index)) {
            return Some(Vec::new());
        }
        if let Some(&(_, _, _, variable, value)) = ENABLED_WITH
            .iter()
            .find(|e| e.0 == self.stack.name && e.1 == card.id && e.2 == index)
        {
            return self.guard(card, variable, BTreeSet::from([value]));
        }
        let mut on = flags & ENABLED != 0;
        for entry in card.init.iter().flat_map(|s| &s.entries) {
            if let Opcode::Handler(n) = entry.opcode
                && entry.target == Some(index)
                && let Some(&(_, _, how)) = HANDLER_ENABLES
                    .iter()
                    .find(|r| r.0 == self.stack.name && r.1 == n)
            {
                if on && !matches!(how, Enables::WordSet) {
                    return Some(Vec::new());
                }
                return match how {
                    Enables::WordSet => {
                        let (_, read) = self.read(card, entry.var);
                        self.guard(card, entry.var, (1..read.values.max(2)).collect())
                    }
                    Enables::WhenSet(var) => {
                        let (_, read) = self.read(card, var);
                        self.guard(card, var, (1..read.values.max(2)).collect())
                    }
                    Enables::InRange(var) => {
                        let low = entry.args.first().copied().unwrap_or(0);
                        let high = entry.args.get(1).copied().unwrap_or(low);
                        self.guard(card, var, (low..=high).collect())
                    }
                };
            }
            if let Some(effect) = switch_effect(entry, index, None) {
                on = effect.apply(on);
            }
        }
        // Scripts on the card that switch the hotspot, and the variable each sets.
        let mut switches = Vec::new();
        for hotspot in &card.hotspots {
            let Ok(action) = &hotspot.action else {
                continue;
            };
            for script in action.scripts() {
                let effects: Vec<SwitchEffect> = script
                    .entries
                    .iter()
                    .filter_map(|e| switch_effect(e, index, Some(hotspot.index())))
                    .collect();
                if let Some(&effect) = effects.last() {
                    let set = script
                        .entries
                        .iter()
                        .find(|e| e.opcode == Opcode::SetVariable)
                        .and_then(|e| Some((e.var, *e.args.first()?)));
                    switches.push((effect, set));
                }
            }
        }
        if switches.is_empty() {
            return on.then(Vec::new);
        }
        let variable = switches[0].1.map(|(v, _)| v);
        let tied = variable.is_some()
            && switches
                .iter()
                .all(|(e, set)| *e != SwitchEffect::Toggle && set.map(|(v, _)| v) == variable);
        let Some(variable) = variable.filter(|_| tied) else {
            return on.then(Vec::new);
        };
        let (_, read) = self.read(card, variable);
        let value_of = |effect| {
            switches
                .iter()
                .filter(move |(e, _)| *e == effect)
                .filter_map(|(_, set)| set.map(|(_, k)| k))
        };
        let set: BTreeSet<u16> = if on {
            let off: BTreeSet<u16> = value_of(SwitchEffect::Off).collect();
            (0..read.values).filter(|v| !off.contains(v)).collect()
        } else {
            value_of(SwitchEffect::On).collect()
        };
        self.guard(card, variable, set)
    }

    /// The hotspots of `card` that no player can use ([`covered`]), judged on the card
    /// as the archive gives it, or for a copy that a redesign adds (its ID the card's
    /// times ten and more) on the card it copies: those the card keeps as they are,
    /// under a hotspot it also keeps.
    fn covered(&self, card: &Card) -> BTreeSet<u16> {
        let base = self
            .original
            .cards
            .get(&card.id)
            .or_else(|| self.original.cards.get(&(card.id / 10)));
        let Some(base) = base else {
            return BTreeSet::new();
        };
        let kept = |index: u16| {
            fn find(c: &Card, index: u16) -> Option<&ld_mohawk::Hotspot> {
                c.hotspots
                    .iter()
                    .find(|h| h.index() == index)
                    .map(|h| &h.record)
            }
            find(base, index).is_some_and(|r| find(card, index) == Some(r))
        };
        covered(&self.stack.name, base)
            .into_iter()
            .filter(|&(hotspot, under)| kept(hotspot) && kept(under))
            .map(|(hotspot, _)| hotspot)
            .collect()
    }

    /// The buttons of a control (kinds 10–12) or a hover area (13) that the lowering
    /// carries to the disc.
    fn control_buttons(
        &self,
        card: &Card,
        index: u16,
        kind: u16,
        action: &HotspotAction,
    ) -> Option<Vec<ControlButton>> {
        match action {
            HotspotAction::Switch { rest, .. } if kind != HOVER_KIND => {
                let handlers = control_handlers(rest)?;
                // A control that the card's `INIT` names, with a variable word.
                let named = card
                    .init
                    .iter()
                    .flat_map(|s| &s.entries)
                    .filter(|e| e.target == Some(index))
                    .find_map(|e| match e.opcode {
                        Opcode::Handler(n) => {
                            named_control_buttons(&self.stack.name, n, e.var, handlers)
                        }
                        _ => None,
                    });
                named.or_else(|| {
                    control_buttons(&self.stack.name, card.id, handlers, *rest.first()?)
                })
            }
            HotspotAction::Words(words) if kind == HOVER_KIND => {
                hover_buttons(&self.stack.name, words.as_slice().try_into().ok()?)
            }
            _ => None,
        }
    }

    /// The buttons of a hotspot clicked to run a script that the lowering carries as
    /// buttons of its own.
    fn script_buttons(&self, card: &Card, action: &HotspotAction) -> Option<Vec<ControlButton>> {
        match action {
            HotspotAction::Script(script) => {
                script_buttons(&self.stack.name, card, &script.entries)
            }
            _ => None,
        }
    }

    /// The buttons that the card's `INIT` handlers give hotspot `index` as their target,
    /// or that a puzzle's redesign gives it in place of its script.
    fn target_buttons(&self, card: &Card, index: u16) -> Option<Vec<ControlButton>> {
        card.init
            .iter()
            .flat_map(|s| &s.entries)
            .filter(|e| e.target == Some(index))
            .find_map(|e| match e.opcode {
                Opcode::Handler(n) => target_buttons(&self.stack.name, n),
                _ => None,
            })
            .or_else(|| hotspot_buttons(&self.stack.name, card.id, index))
    }

    /// The hotspot of `card` whose script a control runs, if it is one that does.
    fn operated<'c>(
        &self,
        card: &'c Card,
        kind: u16,
        action: &HotspotAction,
    ) -> Option<&'c crate::Hotspot> {
        let HotspotAction::Switch { rest, .. } = action else {
            return None;
        };
        if !HANDLER_KINDS.contains(&kind) {
            return None;
        }
        let init = operated_by(&self.stack.name, control_handlers(rest)?)?;
        let target = card
            .init
            .iter()
            .flat_map(|s| &s.entries)
            .find(|e| e.opcode == Opcode::Handler(init))?
            .target?;
        card.hotspots.iter().find(|h| h.index() == target)
    }

    /// Why a control (kinds 10–12) or a hover area (13) is left: the puzzle of the
    /// first of its handlers that names one.
    fn control_left(&self, kind: u16, action: &HotspotAction) -> Left {
        let words: Vec<u16> = match action {
            HotspotAction::Switch { rest, .. } if kind != HOVER_KIND => {
                control_handlers(rest).map(Vec::from).unwrap_or_default()
            }
            HotspotAction::Words(words) => words.clone(),
            _ => Vec::new(),
        };
        words
            .iter()
            .find_map(|&n| puzzle_of(&self.stack.name, n))
            .map_or(Left::Unknown, Left::Puzzle)
    }

    /// The buttons a card's hotspots give.
    fn plan(&mut self, card: &Card) -> CardPlan {
        let mut plan = CardPlan::default();
        for &number in kept_on(&self.stack.name, card.id) {
            self.model.variable(card, number);
        }
        if let Some(init) = &card.init {
            plan.on_enter = self.card_script_effects(card, &init.entries);
        }
        let on_exit = match &card.exit {
            Some(exit) => self.exit_cases(card, &exit.entries),
            None => Vec::new(),
        };
        let covered = self.covered(card);
        for hotspot in &card.hotspots {
            let record = &hotspot.record;
            if record.flags & ZIP_MODE != 0 {
                plan.zip += 1;
                continue;
            }
            let Ok(action) = &hotspot.action else {
                continue;
            };
            if covered.contains(&hotspot.index()) {
                continue;
            }
            // A control that runs another hotspot's script, which the player cannot
            // click, has that hotspot's buttons, on the control.
            let operated = self.operated(card, record.kind, action);
            let (destination, action) = match operated {
                Some(other) => match &other.action {
                    Ok(action) => (other.record.destination, action),
                    Err(_) => continue,
                },
                None => (record.destination, action),
            };
            // A hover area, or a hotspot an `INIT` handler gives buttons, is used
            // whether or not the data enables it.
            let targeted = self.target_buttons(card, hotspot.index());
            let always_on = targeted.is_some() || record.kind == HOVER_KIND || operated.is_some();
            let control = operated.is_none()
                && (targeted.is_some()
                    || HANDLER_KINDS.contains(&record.kind)
                    || matches!(action, HotspotAction::Words(_)));
            let control_buttons = if targeted.is_some() {
                targeted
            } else if control {
                match self.control_buttons(card, hotspot.index(), record.kind, action) {
                    Some(buttons) => Some(buttons),
                    None => {
                        plan.left.push(self.control_left(record.kind, action));
                        continue;
                    }
                }
            } else {
                self.script_buttons(card, action)
            };
            let changes = control
                || action
                    .scripts()
                    .iter()
                    .any(|s| s.entries.iter().any(|e| changes_state(&self.stack.name, e)));
            let mut left = None;
            let mut keep = |result: Result<Vec<Branch>, Left>| match result {
                Ok(branches) => branches,
                Err(why) => {
                    left.get_or_insert(why);
                    Vec::new()
                }
            };
            // The branches, each with the part of the hotspot its button takes.
            let whole = |branches: Vec<Branch>| -> Vec<(Branch, Band)> {
                branches.into_iter().map(|b| (b, Band::WHOLE)).collect()
            };
            let branches: Vec<(Branch, Band)> = match action {
                _ if let Some(buttons) = &control_buttons => {
                    let mut out = Vec::new();
                    for button in buttons {
                        let branches = keep(self.run_control(card, &button.cases));
                        out.extend(branches.into_iter().map(|b| (b, button.band)));
                    }
                    out
                }
                HotspotAction::None => whole(
                    operated
                        .map_or(record, |other| &other.record)
                        .go_to_card()
                        .filter(|to| self.stack.cards.contains_key(to))
                        .map(|to| Branch {
                            guard: Vec::new(),
                            effects: Vec::new(),
                            to: To::Card(to),
                            sounds: Vec::new(),
                        })
                        .into_iter()
                        .collect(),
                ),
                HotspotAction::Script(_) | HotspotAction::Movie { .. } => {
                    whole(keep(self.run(card, destination, entries(action))))
                }
                HotspotAction::Switch {
                    variable, branches, ..
                } => {
                    if *variable == NO_VARIABLE {
                        match branches.as_slice() {
                            [only] => whole(keep(self.run(card, destination, entries(only)))),
                            _ => continue,
                        }
                    } else {
                        let (_, read) = self.read(card, *variable);
                        let mut out = Vec::new();
                        for value in read.domain() {
                            let branch = if branches.len() == 1 {
                                (value != 0).then(|| &branches[0])
                            } else {
                                branches.get(usize::from(value))
                            };
                            let Some(branch) = branch else { continue };
                            let outer = self.guard(card, *variable, BTreeSet::from([value]));
                            for b in keep(self.run(card, destination, entries(branch))) {
                                if let Some(guard) = and(&outer, &Some(b.guard)) {
                                    out.push(Branch { guard, ..b });
                                }
                            }
                        }
                        whole(out)
                    }
                }
                HotspotAction::Words(_) => continue,
            };
            if changes || branches.iter().any(|(b, _)| !b.effects.is_empty()) {
                match left {
                    Some(why) => plan.left.push(why),
                    None => plan.lowered += 1,
                }
            }
            if branches.is_empty() {
                continue;
            }
            let enabled = if always_on {
                Some(Vec::new())
            } else {
                self.enabled(card, hotspot.index(), record.flags)
            };
            if enabled.is_none() {
                plan.never_enabled += 1;
                continue;
            }
            let cursor_hint = hint(hotspot.cursor.as_ref().and_then(default_cursor));
            let mut left_card = Vec::new();
            for (branch, band) in branches {
                if branch.to == To::Stay {
                    left_card.push((branch, band));
                    continue;
                }
                let split = match self.leave(card, branch.clone(), &on_exit) {
                    Ok(split) => split,
                    Err(_) => vec![branch],
                };
                for branch in split {
                    match self.arrive(branch.clone()) {
                        Ok(arrived) => left_card.extend(arrived.into_iter().map(|b| (b, band))),
                        Err(_) => left_card.push((branch, band)),
                    }
                }
            }
            for (branch, band) in left_card {
                if let Some(guard) = and(&enabled, &Some(branch.guard)) {
                    let effects = branch.effects;
                    let hint = match (branch.to, cursor_hint) {
                        (To::Stay, ButtonHint::Forward) => ButtonHint::Use,
                        (_, hint) => hint,
                    };
                    plan.buttons.push(Planned {
                        index: hotspot.index(),
                        rect: band_of(source_rect(record.rect), band),
                        hint,
                        effects,
                        to: branch.to,
                        guard,
                        sounds: branch.sounds,
                    });
                }
            }
        }
        // A trapped ending has no way on in the game; its first hotspot shows the card
        // again, so that play can reach it.
        if self.stack.name == "myst"
            && TRAPPED_ENDINGS.contains(&card.id)
            && plan.buttons.is_empty()
            && let Some(hotspot) = card.hotspots.first()
        {
            plan.buttons.push(Planned {
                index: hotspot.index(),
                rect: source_rect(hotspot.record.rect),
                hint: ButtonHint::Use,
                effects: Vec::new(),
                to: To::Card(card.id),
                guard: Vec::new(),
                sounds: Vec::new(),
            });
        }
        plan
    }
}

/// The part of `rect` that `band` takes.
fn band_of(rect: SourceRect, band: Band) -> SourceRect {
    let height = rect.bottom - rect.top;
    let at = |i: u16| rect.top + height * i32::from(i) / i32::from(band.of);
    SourceRect {
        top: at(band.index),
        bottom: at(band.index + 1),
        ..rect
    }
}

/// What a script entry does to whether hotspot `index` is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SwitchEffect {
    On,
    Off,
    Toggle,
}

impl SwitchEffect {
    fn apply(self, on: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Toggle => !on,
        }
    }
}

/// The effect of `entry` on hotspot `index`, if it switches it; `owner` is the hotspot
/// whose script the entry is in, which `0xFFFF` stands for.
fn switch_effect(entry: &ScriptEntry, index: u16, owner: Option<u16>) -> Option<SwitchEffect> {
    let effect = match entry.opcode {
        Opcode::EnableHotspots => SwitchEffect::On,
        Opcode::DisableHotspots => SwitchEffect::Off,
        Opcode::ToggleHotspots => SwitchEffect::Toggle,
        _ => return None,
    };
    let count = usize::from(*entry.args.first()?);
    entry
        .args
        .iter()
        .skip(1)
        .take(count)
        .any(|&t| (if t == THIS_HOTSPOT { owner } else { Some(t) }) == Some(index))
        .then_some(effect)
}

/// One entry of an image list: the image and, if given, the part of it, counted from
/// the image's bottom row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ListEntry {
    image: u16,
    rect: Option<[i16; 4]>,
}

/// The variable and entries of the image list that starts `rest`.
fn image_list(rest: &[u16]) -> Option<(u16, Vec<ListEntry>)> {
    let var = *rest.first()?;
    let count = *rest.get(1)?;
    let mut at = 2;
    let mut list = Vec::new();
    for _ in 0..count {
        let image = *rest.get(at)?;
        let left = *rest.get(at + 1)?;
        if left == 0xFFFF {
            list.push(ListEntry { image, rect: None });
            at += 2;
        } else {
            let w = |i: usize| rest.get(at + 1 + i).map(|&v| v as i16);
            list.push(ListEntry {
                image,
                rect: Some([w(0)?, w(1)?, w(2)?, w(3)?]),
            });
            at += 5;
        }
    }
    Some((var, list))
}

/// A place of a card that depends on a read: the image block, a drawn image list, or a
/// line an `INIT` handler draws.
enum LookPlace {
    Base {
        number: u16,
        images: Vec<u16>,
    },
    List {
        number: Option<u16>,
        entries: Vec<ListEntry>,
        at: SourceRect,
    },
    Line {
        number: u16,
        line: LineOf,
    },
    /// A slider's knob, drawn where each value puts it.
    Slider {
        number: u16,
        knob: ListEntry,
        at: Vec<SourceRect>,
    },
    /// A movie held at the picture each value chooses, over the card's own picture.
    Movie {
        number: u16,
        held: gears::Held,
        at: (i32, i32),
    },
    /// A movie that loops on the look, picked by a read's value as a switch picks its
    /// branch.
    Loop(CardLoop),
    /// What the card's sound field does to the background sound, by a read's value or
    /// always.
    Sound {
        number: Option<u16>,
        by_value: Vec<Background>,
    },
}

/// The place of a slider of `panel`, on `variable`, whose image list has `entries` and
/// whose control words follow it in `rest`: its knob (the list's second entry, as the
/// engine draws it at rest) at the height of each note, at the left of `rect`.
fn slider_place(
    panel: &SliderPanel,
    variable: u16,
    entries: &[ListEntry],
    rest: &[u16],
    rect: ld_mohawk::Rect,
) -> Option<LookPlace> {
    let knob = *entries.get(1)?;
    let [left, top, right, bottom] = knob.rect?;
    let words = control_words(rest)?;
    let (width, height) = (i32::from(right - left), i32::from(bottom - top));
    let left = i32::from(rect.left);
    let at = (panel.heights)(*words.get(3)?, *words.get(4)?)
        .into_iter()
        .map(|centre| {
            let top = i32::from(centre) - height / 2;
            SourceRect {
                left,
                top,
                right: left + width,
                bottom: top + height,
            }
        })
        .collect();
    Some(LookPlace::Slider {
        number: variable,
        knob,
        at,
    })
}

/// The hotspots of `card` that the data enables, with an area, that lie wholly under an
/// earlier one that is always enabled, each with the first such: the engine finds the
/// earlier one first wherever the player clicks, so no player can use them. A hotspot
/// is always enabled if the data enables it, outside zip mode, and nothing on the card
/// turns it off: no script names it to enable, disable or flip, no `INIT` handler takes
/// it as its target, and the disc does not tie it to a variable. Hotspots that an
/// `INIT` handler or a redesign gives buttons of their own are kept.
fn covered(stack: &str, card: &Card) -> Vec<(u16, u16)> {
    let mut switched = BTreeSet::new();
    let scripts = card.hotspots.iter().flat_map(|h| {
        let entries = h
            .action
            .iter()
            .flat_map(|a| a.scripts())
            .flat_map(|s| &s.entries);
        entries.map(|e| (Some(h.index()), e))
    });
    let card_scripts = card.init.iter().chain(&card.exit).flat_map(|s| &s.entries);
    for (owner, entry) in scripts.chain(card_scripts.map(|e| (None, e))) {
        match entry.opcode {
            Opcode::EnableHotspots | Opcode::DisableHotspots | Opcode::ToggleHotspots => {
                let count = usize::from(entry.args.first().copied().unwrap_or(0));
                for &t in entry.args.iter().skip(1).take(count) {
                    switched.extend(if t == THIS_HOTSPOT { owner } else { Some(t) });
                }
            }
            Opcode::Handler(_) => switched.extend(entry.target),
            _ => {}
        }
    }
    let tied = ENABLED_WITH
        .iter()
        .map(|e| (e.0, e.1, e.2))
        .chain(OPENED.iter().copied())
        .filter(|e| e.0 == stack && e.1 == card.id)
        .map(|e| e.2);
    switched.extend(tied);
    let always = |h: &crate::Hotspot| {
        h.record.flags & ENABLED != 0
            && h.record.flags & ZIP_MODE == 0
            && !switched.contains(&h.index())
    };
    let within = |inner: ld_mohawk::Rect, outer: ld_mohawk::Rect| {
        outer.left <= inner.left
            && outer.top <= inner.top
            && outer.right >= inner.right
            && outer.bottom >= inner.bottom
    };
    let targets: BTreeSet<u16> = card
        .init
        .iter()
        .flat_map(|s| &s.entries)
        .filter_map(|e| e.target)
        .collect();
    let candidate = |h: &crate::Hotspot| {
        let r = h.record.rect;
        h.record.flags & ENABLED != 0
            && r.right > r.left
            && r.bottom > r.top
            && !targets.contains(&h.index())
            && hotspot_buttons(stack, card.id, h.index()).is_none()
    };
    let hotspots = &card.hotspots;
    (0..hotspots.len())
        .filter(|&j| candidate(&hotspots[j]))
        .filter_map(|j| {
            let under = hotspots[..j]
                .iter()
                .find(|h| always(h) && within(hotspots[j].record.rect, h.record.rect))?;
            Some((hotspots[j].index(), under.index()))
        })
        .collect()
}

/// A dimension over which a card's looks are tried: one read, or one stored value that
/// several reads are worked out from.
#[derive(Clone, Copy, Debug)]
enum FactorDim {
    Read(usize),
    Var(VariableId),
}

/// The most combinations of stored values over which reads that share them are tried
/// together.
const MAX_JOINT: usize = 1 << 12;

/// The looks of a card: the default, the variants and the size of every one. A look is
/// a still and the movies that loop on it.
struct CardLooks {
    still: Look,
    variants: Vec<(Condition, Look)>,
    size: SourceSize,
}

/// A still, the movies that loop on it, and what showing it on arrival does to the
/// music.
type Look = (ContentHash, Vec<LoopMovie>, Background);

impl<R: Read + Seek> Lowerer<'_, R> {
    /// The looks a card's state can give it.
    fn looks(&mut self, card: &Card) -> Result<CardLooks, Error> {
        let default_image = card.default_image().ok_or(Error::NoImage(card.id))?;
        let mut places = Vec::new();
        if let CardImage::Conditional { variable, images } = &card.view.image {
            places.push(LookPlace::Base {
                number: *variable,
                images: images.clone(),
            });
        }
        let init_handlers: Vec<u16> = card
            .init
            .iter()
            .flat_map(|s| &s.entries)
            .filter_map(|e| match e.opcode {
                Opcode::Handler(n) => Some(n),
                _ => None,
            })
            .collect();
        let stack = self.stack.name.as_str();
        let drawn_by_init: Vec<u16> = HANDLER_DRAWS
            .iter()
            .filter(|r| r.0 == stack && init_handlers.contains(&r.1))
            .flat_map(|r| r.2.iter().copied())
            .collect();
        for hotspot in &card.hotspots {
            if let Ok(HotspotAction::Switch { rest, .. }) = &hotspot.action
                && IMAGE_SWITCH_KINDS.contains(&hotspot.record.kind)
                && let Some((var, entries)) = image_list(rest)
                && !entries.is_empty()
                && (hotspot.record.flags & DRAWS_IMAGES != 0 || drawn_by_init.contains(&var))
            {
                if let Some(panel) = slider_panel(stack)
                    && panel.is_slider(var)
                    && let Some(place) =
                        slider_place(panel, var, &entries, rest, hotspot.record.rect)
                {
                    places.push(place);
                    continue;
                }
                places.push(LookPlace::List {
                    number: (var != NO_VARIABLE).then_some(var),
                    entries,
                    at: source_rect(hotspot.record.rect),
                });
            }
        }
        // A drawer that a script of the card slides open is drawn while it is open,
        // unless its list's variable is computed from the drawer open already.
        if stack == "stone" {
            for (drawer, index) in drawers::opened(card) {
                let Some(hotspot) = card.hotspots.iter().find(|h| h.index() == index) else {
                    continue;
                };
                if let Ok(HotspotAction::Switch { rest, .. }) = &hotspot.action
                    && let Some((var, entries)) = image_list(rest)
                    && !lookup(stack, var).is_some_and(|v| v.kind == Kind::Computed)
                    && let Some(&open) = entries.first()
                {
                    let mut entries = vec![
                        ListEntry {
                            image: NO_IMAGE,
                            rect: None,
                        };
                        usize::from(drawer) + 1
                    ];
                    entries[usize::from(drawer)] = open;
                    places.push(LookPlace::List {
                        number: Some(drawers::OPEN),
                        entries,
                        at: source_rect(hotspot.record.rect),
                    });
                }
            }
        }
        for &(_, _, number, line) in HANDLER_LINES
            .iter()
            .filter(|r| r.0 == stack && init_handlers.contains(&r.1))
        {
            places.push(LookPlace::Line { number, line });
        }
        let book = card
            .init
            .iter()
            .flat_map(|s| &s.entries)
            .find(|e| e.opcode == Opcode::Handler(BOOK_INIT));
        if let Some((number, (left, top))) =
            BOOK_PAGES
                .iter()
                .filter(|r| r.0 == stack)
                .find_map(|&(_, cards, number)| {
                    cards
                        .iter()
                        .find(|c| c.0 == card.id)
                        .map(|&(_, at)| (number, at))
                })
            && let Some(&[count, first, ..]) = book.map(|e| e.args.as_slice())
        {
            let size = self.image(card.id, first)?.size;
            let (width, height) = (
                i16::try_from(size.width).unwrap_or(i16::MAX),
                i16::try_from(size.height).unwrap_or(i16::MAX),
            );
            let entries = (first..first.saturating_add(count))
                .map(|image| ListEntry {
                    image,
                    rect: Some([0, 0, width, height]),
                })
                .collect();
            places.push(LookPlace::List {
                number: Some(number),
                entries,
                at: SourceRect {
                    left,
                    top,
                    right: left + i32::from(width),
                    bottom: top + i32::from(height),
                },
            });
        }
        for held in gears::held(stack, card.id) {
            places.push(LookPlace::Movie {
                number: held.number,
                held,
                at: gears::place(held.movie),
            });
        }
        places.extend(
            loops::card_loops(stack, card)
                .into_iter()
                .map(LookPlace::Loop),
        );
        if let Some((number, by_value)) = music::card_background(self.archive, &card.view.sound) {
            places.push(LookPlace::Sound { number, by_value });
        }
        // The reads, in order of first use, that are not fixed.
        let mut dims: Vec<(ReadKey, crate::state::Read)> = Vec::new();
        let mut place_values: Vec<Option<usize>> = Vec::new();
        let mut fixed: Vec<u16> = Vec::new();
        for place in &places {
            let number = match place {
                LookPlace::Base { number, .. }
                | LookPlace::Line { number, .. }
                | LookPlace::Slider { number, .. }
                | LookPlace::Movie { number, .. } => Some(*number),
                LookPlace::List { number, .. } | LookPlace::Sound { number, .. } => *number,
                LookPlace::Loop(card_loop) => card_loop.number,
            };
            let Some(number) = number else {
                place_values.push(None);
                fixed.push(1);
                continue;
            };
            let (key, read) = self.read(card, number);
            let at_rest = at_rest(stack, card.id)
                .into_iter()
                .flatten()
                .any(|drawn| drawn.contains(&number));
            if let crate::state::Source::Fixed(value) = read.source {
                place_values.push(None);
                fixed.push(value);
                continue;
            }
            if at_rest {
                place_values.push(None);
                fixed.push(read.initial);
                continue;
            }
            // A sound that is not music, chosen by state the card's look does not read
            // otherwise, is the one the state's initial value chooses: telling the looks
            // apart by it would make the look read more state.
            if let LookPlace::Sound { by_value, .. } = place
                && !by_value.iter().any(|b| matches!(b, Background::Music(_)))
            {
                let read_already: BTreeSet<VariableId> = dims
                    .iter()
                    .flat_map(|(_, r)| self.model.sources_of(r))
                    .collect();
                let new = self.model.sources_of(&read);
                if !new.iter().all(|v| read_already.contains(v)) {
                    place_values.push(None);
                    fixed.push(read.initial);
                    continue;
                }
            }
            let at = match dims.iter().position(|(k, _)| *k == key) {
                Some(at) => at,
                None => {
                    dims.push((key, read));
                    dims.len() - 1
                }
            };
            place_values.push(Some(at));
            fixed.push(0);
        }
        // Reads that share stored state are tried together, over that state, when it is
        // small enough and each of them can be worked out from it, and so is a read on
        // its own whose state has fewer values than it (a digit drawn from a part of
        // ten values, of eleven images); otherwise each read is tried on its own, as if
        // they were independent.
        let sources: Vec<BTreeSet<VariableId>> = dims
            .iter()
            .map(|(_, r)| self.model.sources_of(r).into_iter().collect())
            .collect();
        let mut groups: Vec<(BTreeSet<VariableId>, Vec<usize>)> = Vec::new();
        for (i, s) in sources.iter().enumerate() {
            let mut merged = (s.clone(), vec![i]);
            groups.retain(|(k, members)| {
                if k.is_disjoint(&merged.0) {
                    true
                } else {
                    merged.0.extend(k.iter().copied());
                    merged.1.extend(members.iter().copied());
                    false
                }
            });
            groups.push(merged);
        }
        groups.sort_by_key(|(_, members)| members.iter().copied().min());
        let mut factor_dims: Vec<FactorDim> = Vec::new();
        let mut read_dim: Vec<Option<usize>> = vec![None; dims.len()];
        for (vars, mut members) in groups {
            members.sort_unstable();
            let joint = vars.iter().fold(1usize, |n, &id| {
                n.saturating_mul(self.model.range(id).0.into())
            });
            let evaluable = members
                .iter()
                .all(|&i| self.model.eval(&dims[i].1, &|_| 0).is_some());
            let fewer = match members.as_slice() {
                &[i] => joint < dims[i].1.domain().len(),
                _ => true,
            };
            if fewer && evaluable && joint <= MAX_JOINT {
                factor_dims.extend(vars.into_iter().map(FactorDim::Var));
            } else {
                for i in members {
                    read_dim[i] = Some(factor_dims.len());
                    factor_dims.push(FactorDim::Read(i));
                }
            }
        }
        let domains: Vec<Vec<u16>> = factor_dims
            .iter()
            .map(|d| match *d {
                FactorDim::Read(i) => dims[i].1.domain(),
                FactorDim::Var(id) => (0..self.model.range(id).0).collect(),
            })
            .collect();
        let combinations = domains
            .iter()
            .fold(1usize, |n, d| n.saturating_mul(d.len()));
        if combinations > MAX_STATES {
            return Err(Error::TooManyStates {
                card: card.id,
                combinations,
            });
        }
        let initial: Vec<u16> = factor_dims
            .iter()
            .zip(&domains)
            .map(|(d, domain)| {
                let initial = match *d {
                    FactorDim::Read(i) => dims[i].1.initial,
                    FactorDim::Var(id) => self.model.range(id).1,
                };
                if domain.contains(&initial) {
                    initial
                } else {
                    domain[0]
                }
            })
            .collect();
        let mut by_still: Vec<(Look, BTreeSet<Vec<u16>>)> = Vec::new();
        let mut size = None;
        let mut default = None;
        for combination in product(&domains) {
            let read_value = |r: usize| match read_dim[r] {
                Some(d) => combination[d],
                None => {
                    let var = |id: VariableId| {
                        let d = factor_dims
                            .iter()
                            .position(|f| matches!(f, FactorDim::Var(v) if *v == id))
                            .expect("a source of the group");
                        combination[d]
                    };
                    self.model
                        .eval(&dims[r].1, &var)
                        .expect("an evaluable read")
                }
            };
            let values: Vec<u16> = (0..places.len())
                .map(|i| match place_values[i] {
                    Some(r) => read_value(r),
                    None => fixed[i],
                })
                .collect();
            let value = |i: usize| values[i];
            let mut base = default_image;
            let mut layers = Vec::new();
            let mut lines = Vec::new();
            let mut movies = Vec::new();
            let mut looping = Vec::new();
            let mut held = Vec::new();
            let mut sound = Background::Keep;
            for (i, place) in places.iter().enumerate() {
                match place {
                    LookPlace::Base { images, .. } => {
                        if let Some(&id) = images.get(usize::from(value(i))) {
                            base = id;
                        }
                    }
                    LookPlace::List { entries, at, .. } => {
                        let v = value(i);
                        let entry = if entries.len() == 1 {
                            (v != 0).then_some(entries[0])
                        } else {
                            entries.get(usize::from(v)).copied()
                        };
                        if let Some(entry) = entry {
                            layers.push((entry, *at));
                        }
                    }
                    LookPlace::Line { line, .. } => lines.extend(line(value(i))),
                    LookPlace::Slider { knob, at, .. } => {
                        if let Some(&at) = at.get(usize::from(value(i))) {
                            layers.push((*knob, at));
                        }
                    }
                    LookPlace::Movie { held, at, .. } => movies.push(StillMovie {
                        movie: held.movie.to_owned(),
                        millis: (held.millis)(value(i)),
                        left: at.0,
                        top: at.1,
                    }),
                    LookPlace::Loop(card_loop) => match card_loop.pick(value(i)) {
                        Some(m) if m.held => held.push(StillMovie {
                            movie: m.movie.clone(),
                            millis: m.span.from_millis,
                            left: m.left,
                            top: m.top,
                        }),
                        Some(m) => looping.push(m.clone()),
                        None => {}
                    },
                    LookPlace::Sound { number, by_value } => {
                        sound = music::pick(*number, by_value, value(i));
                    }
                }
            }
            // Movies are held over the card's own picture only: its others show the
            // machine otherwise.
            if base != default_image {
                movies.clear();
            }
            movies.extend(held);
            let (hash, still_size) = self.still(card.id, base, &layers, &lines, &movies)?;
            match size {
                None => size = Some(still_size),
                Some(s) if s != still_size => return Err(Error::StillSizes(card.id)),
                Some(_) => {}
            }
            let look = (hash, looping, sound);
            if combination == initial {
                default = Some(look.clone());
            }
            match by_still.iter_mut().find(|(l, _)| *l == look) {
                Some((_, rows)) => {
                    rows.insert(combination);
                }
                None => by_still.push((look, BTreeSet::from([combination]))),
            }
        }
        let still = default.expect("the initial state is one of the combinations");
        let mut variants = Vec::new();
        for (look, rows) in by_still {
            if look == still {
                continue;
            }
            let leaf = |d: usize, set: &BTreeSet<u16>| match factor_dims[d] {
                FactorDim::Read(i) => self.model.condition(&dims[i].1, set),
                FactorDim::Var(id) => in_set(id, self.model.range(id).0, set),
            };
            if let Tri::When(when) = factor(&domains, &rows, &leaf) {
                variants.push((when, look));
            }
        }
        Ok(CardLooks {
            still,
            variants,
            size: size.expect("at least one combination"),
        })
    }

    /// The still of image `base` with the image list entries, then the lines, then the
    /// movies' pictures, drawn over it, its hash and its size.
    fn still(
        &mut self,
        card: u16,
        base: u16,
        entries: &[(ListEntry, SourceRect)],
        lines: &[StillLine],
        movies: &[StillMovie],
    ) -> Result<(ContentHash, SourceSize), Error> {
        let base_info = self.image(card, base)?;
        let mut layers = Vec::new();
        let mut text = format!("still\n{}\n", base_info.hash);
        for &(entry, at) in entries {
            if entry.image == NO_IMAGE {
                continue;
            }
            let id = if entry.image == CARD_IMAGE {
                base
            } else {
                entry.image
            };
            let info = self.image(card, id)?;
            let height = i32::try_from(info.size.height).unwrap_or(i32::MAX);
            let source = match entry.rect {
                Some([left, top, right, bottom]) => SourceRect {
                    left: left.into(),
                    top: height - i32::from(bottom),
                    right: right.into(),
                    bottom: height - i32::from(top),
                },
                None => at,
            };
            if id == base && source == at {
                continue;
            }
            text.push_str(&format!(
                "{} {} {} {} {} {} {} {} {}\n",
                info.hash,
                source.left,
                source.top,
                source.right,
                source.bottom,
                at.left,
                at.top,
                at.right,
                at.bottom
            ));
            layers.push(StillLayer {
                image: info.image,
                source,
                at,
            });
        }
        for line in lines {
            text.push_str(&format!(
                "line {} {} {} {} {} {} {} {}\n",
                line.from.0,
                line.from.1,
                line.to.0,
                line.to.1,
                line.width,
                line.colour[0],
                line.colour[1],
                line.colour[2]
            ));
        }
        for m in movies {
            text.push_str(&format!(
                "movie {} {} {} {}\n",
                m.movie, m.millis, m.left, m.top
            ));
        }
        let still = Still {
            base: base_info.image,
            layers,
            lines: lines.to_vec(),
            movies: movies.to_vec(),
        };
        let hash = if still.is_composited() {
            ContentHash(Digest::of_bytes(text.as_bytes()).0)
        } else {
            base_info.hash
        };
        self.stills.entry(hash).or_insert(still);
        Ok((hash, base_info.size))
    }
}

/// Every combination of one value from each domain, the last domain changing fastest.
fn product(domains: &[Vec<u16>]) -> Vec<Vec<u16>> {
    let mut out = vec![Vec::new()];
    for domain in domains {
        out = out
            .into_iter()
            .flat_map(|prefix| {
                domain.iter().map(move |&v| {
                    let mut next = prefix.clone();
                    next.push(v);
                    next
                })
            })
            .collect();
    }
    out
}

/// Where a scene's button goes: a scene of the stack, by position, or a scene of
/// another age.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Here(usize),
    Away(SceneId),
}

/// A scene's buttons, resolved to scenes, before the dead states are taken out.
struct SceneButton {
    planned: Planned,
    target: Target,
}

/// Lowers the stack to an IR disc with state, reading each still's images from
/// `archive`, the stack's archive.
///
/// Every card reachable from the start card, in any state, becomes a scene; a card
/// zoomed into from several cards becomes one scene per card it is zoomed into from.
/// A scene's default still is its look in the state a new game starts in; each other
/// look its state can give it is a variant. Every hotspot becomes a button for each
/// thing it does in some state, shown only in those states: the state changes it
/// makes, then the card it goes to, or the same scene again. The card's `INIT` script
/// gives the scene's `on_enter` effects, and its `EXIT` script effects on every button
/// that leaves it. Hotspots that belong to a puzzle lowered on its own, that link to
/// other ages or whose state changes are not understood, zip-mode hotspots and
/// hotspots that are never enabled become no button. Scenes and buttons are then
/// taken out where no way on is left, over every state of the variables the buttons
/// read.
///
/// Myst Island's cabin safe gets a close-up of each dial, a copy of its card with an
/// ID of its own (`docs/puzzles.md`, the cabin safe), the dock imager's panel draws
/// its erase button lit by the step of the erase (`docs/puzzles.md`, the dock imager),
/// the generator gets a close-up of each button (`docs/puzzles.md`, the generator
/// and the circuit breakers), and the observatory's panel a close-up of each part of
/// its date and time (`docs/puzzles.md`, the observatory).
///
/// Scene IDs are card IDs, with the card zoomed into from in the upper 16 bits for the
/// copies of a zoomed card; button IDs are the hotspot's position in the card's `RLST`,
/// plus [`BUTTON_ID_STEP`] for each further thing the same hotspot does.
///
/// Fails as [`lower_stack`](crate::lower_stack) does, and if a card's look or a
/// scene's buttons read more than [`MAX_STATES`] combinations of values, or a card's
/// stills differ in size.
pub fn lower_stack_with_state<R: Read + Seek>(
    stack: &Stack,
    graph: &NavGraph,
    archive: &mut Archive<R>,
) -> Result<Lowering, Error> {
    lower_with_links(stack, graph, archive, &[])
}

/// [`lower_stack_with_state`], with links to the ages of `ages` as buttons to the
/// scenes they arrive in, which the disc of the stack alone does not have.
pub(crate) fn lower_with_links<R: Read + Seek>(
    stack: &Stack,
    graph: &NavGraph,
    archive: &mut Archive<R>,
    ages: &[&str],
) -> Result<Lowering, Error> {
    let original = stack;
    let with_hands = clock::with_close_ups(stack);
    let stack = with_hands.as_ref().unwrap_or(stack);
    let with_close_ups = safe::with_close_ups(stack);
    let stack = with_close_ups.as_ref().unwrap_or(stack);
    let with_wheels = code_lock::with_close_ups(stack);
    let stack = with_wheels.as_ref().unwrap_or(stack);
    let with_erase_light = imager::with_erase_light(stack);
    let stack = with_erase_light.as_ref().unwrap_or(stack);
    let with_buttons = generator::with_close_ups(stack);
    let stack = with_buttons.as_ref().unwrap_or(stack);
    let with_sliders = rocket::with_close_ups(stack);
    let stack = with_sliders.as_ref().unwrap_or(stack);
    let with_parts = observatory::with_close_ups(stack);
    let stack = with_parts.as_ref().unwrap_or(stack);
    let with_sources = receiver::with_cards(stack);
    let stack = with_sources.as_ref().unwrap_or(stack);
    let with_notes = sound_lock::with_close_ups(stack);
    let stack = with_notes.as_ref().unwrap_or(stack);
    let with_grid = fireplace::with_close_ups(stack);
    let stack = with_grid.as_ref().unwrap_or(stack);
    let mut lowerer = Lowerer {
        stack,
        original,
        ages,
        archive,
        model: StateModel::new(stack),
        reads: BTreeMap::new(),
        images: BTreeMap::new(),
        stills: BTreeMap::new(),
    };

    // The cards reachable in some state, and their buttons.
    let mut plans: BTreeMap<u16, CardPlan> = BTreeMap::new();
    let mut queue = VecDeque::from([graph.start]);
    while let Some(id) = queue.pop_front() {
        if plans.contains_key(&id) {
            continue;
        }
        let plan = lowerer.plan(&stack.cards[&id]);
        for button in &plan.buttons {
            if let To::Card(to) | To::ZoomIn(to) = button.to
                && !plans.contains_key(&to)
            {
                queue.push_back(to);
            }
        }
        plans.insert(id, plan);
    }

    // The looks of every card, and the effects on state that nothing reads left out.
    // The game's progress is read by save codes and the pages screen.
    let mut looks: BTreeMap<u16, CardLooks> = BTreeMap::new();
    for &id in plans.keys() {
        looks.insert(id, lowerer.looks(&stack.cards[&id])?);
    }
    // The state that chooses the clips the buttons play is read too.
    let chosen = crate::one_shots::chosen_by(stack, &mut lowerer.model);
    let read_variables: BTreeSet<VariableId> = lowerer
        .reads
        .values()
        .flat_map(|r| lowerer.model.sources_of(r))
        .chain(lowerer.model.progress())
        .chain(chosen)
        .collect();
    for plan in plans.values_mut() {
        plan.on_enter
            .retain(|e| read_variables.contains(&e.variable()));
        for button in &mut plan.buttons {
            button
                .effects
                .retain(|e| read_variables.contains(&e.variable()));
        }
        plan.buttons
            .retain(|b| b.to != To::Stay || !b.effects.is_empty() || !b.sounds.is_empty());
    }

    // The cards each card is zoomed into from.
    let mut origins: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    for (&card, plan) in &plans {
        for button in &plan.buttons {
            if let To::ZoomIn(to) = button.to {
                origins.entry(to).or_default().insert(card);
            }
        }
    }
    let all_sources = zoom_sources(stack);
    let copied = |card: u16| origins.get(&card).is_some_and(|o| o.len() > 1);
    let keys: Vec<SceneKey> = plans
        .keys()
        .flat_map(|&card| {
            if copied(card) {
                origins[&card].iter().map(|&o| (card, Some(o))).collect()
            } else {
                vec![(card, None)]
            }
        })
        .collect();
    let position: BTreeMap<SceneKey, usize> =
        keys.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let default_key = |card: u16| -> SceneKey {
        if copied(card) {
            (card, origins[&card].first().copied())
        } else {
            (card, None)
        }
    };
    let mut buttons: Vec<Vec<SceneButton>> = Vec::new();
    for &(card, origin) in &keys {
        let mut list = Vec::new();
        for planned in &plans[&card].buttons {
            if let To::Link(to) = planned.to {
                list.push(SceneButton {
                    planned: planned.clone(),
                    target: Target::Away(to),
                });
                continue;
            }
            let target = match planned.to {
                To::Link(_) => unreachable!("a link is taken above"),
                To::Stay => Some((card, origin)),
                To::Card(to) => Some(default_key(to)),
                To::ZoomIn(to) => Some(if copied(to) {
                    (to, Some(card))
                } else {
                    (to, None)
                }),
                To::Back => origin
                    .or_else(|| origins.get(&card).and_then(|o| o.first().copied()))
                    .or_else(|| {
                        all_sources
                            .get(&card)?
                            .iter()
                            .copied()
                            .find(|s| plans.contains_key(s))
                    })
                    .map(default_key),
            };
            if let Some(target) = target.and_then(|k| position.get(&k)) {
                list.push(SceneButton {
                    planned: planned.clone(),
                    target: Target::Here(*target),
                });
            }
        }
        buttons.push(list);
    }
    let on_enter: Vec<&[Effect]> = keys
        .iter()
        .map(|(card, _)| plans[card].on_enter.as_slice())
        .collect();

    // The life of each variable, for telling when a move resets it.
    let index = VariableIndex::build(stack);
    let mut scenes_of: BTreeMap<u16, Vec<SceneId>> = BTreeMap::new();
    for &key in &keys {
        scenes_of.entry(key.0).or_default().push(scene_id(key));
    }
    let lives: BTreeMap<VariableId, ld_ir::Variable> = lowerer
        .model
        .variables(&read_variables, &scenes_of, &index)
        .into_iter()
        .map(|v| (v.id, v))
        .collect();
    let local: Vec<(VariableId, BTreeSet<SceneId>, u16)> = lives
        .values()
        .filter_map(|v| match &v.life {
            Life::Local(list) => Some((v.id, list.iter().copied().collect(), v.initial)),
            _ => None,
        })
        .collect();

    // The reads each scene's buttons depend on, and their states.
    let dims: Vec<Vec<ReadKey>> = buttons
        .iter()
        .map(|list| {
            let mut keys: Vec<ReadKey> = Vec::new();
            for b in list {
                for (k, _) in &b.planned.guard {
                    if !keys.contains(k) {
                        keys.push(*k);
                    }
                }
            }
            keys
        })
        .collect();
    let domains: Vec<Vec<Vec<u16>>> = dims
        .iter()
        .map(|keys| keys.iter().map(|k| lowerer.reads[k].domain()).collect())
        .collect();
    for (i, d) in domains.iter().enumerate() {
        let combinations = d.iter().fold(1usize, |n, d| n.saturating_mul(d.len()));
        if combinations > MAX_STATES {
            return Err(Error::TooManyStates {
                card: keys[i].0,
                combinations,
            });
        }
    }
    let states: Vec<Vec<Vec<u16>>> = domains.iter().map(|d| product(d)).collect();
    let shown = |scene: usize, b: &SceneButton, state: &[u16]| {
        b.planned.guard.iter().all(|(k, set)| {
            let d = dims[scene].iter().position(|x| x == k).expect("a dim");
            set.contains(&state[d])
        })
    };
    let sources: BTreeMap<ReadKey, Vec<VariableId>> = lowerer
        .reads
        .iter()
        .map(|(k, r)| (*k, lowerer.model.sources_of(r)))
        .collect();
    // The values each variable can take: its initial value, and those that effects
    // set it to, or any for other effects. A read can then give only the values these
    // give it, when there are few enough combinations to try.
    let mut can_hold: BTreeMap<VariableId, BTreeSet<u16>> = lives
        .values()
        .map(|v| (v.id, BTreeSet::from([v.initial])))
        .collect();
    let every_effect = plans.values().flat_map(|p| {
        p.on_enter
            .iter()
            .chain(p.buttons.iter().flat_map(|b| &b.effects))
    });
    for e in every_effect {
        let values = can_hold.get_mut(&e.variable()).expect("a variable read");
        match *e {
            Effect::Set { value, .. } => {
                values.insert(value);
            }
            _ => values.extend(0..lowerer.model.range(e.variable()).0),
        }
    }
    let can_give: BTreeMap<ReadKey, Vec<u16>> = lowerer
        .reads
        .iter()
        .map(|(k, read)| {
            let srcs = &sources[k];
            let sets: Vec<Vec<u16>> = srcs
                .iter()
                .map(|id| can_hold[id].iter().copied().collect())
                .collect();
            let combinations = sets.iter().fold(1usize, |n, s| n.saturating_mul(s.len()));
            let values: Vec<u16> = if combinations <= MAX_JOINT {
                let given: BTreeSet<u16> = product(&sets)
                    .iter()
                    .map(|c| {
                        let value = |id: VariableId| {
                            c[srcs.iter().position(|s| *s == id).expect("a source")]
                        };
                        lowerer.model.eval_any(read, &value)
                    })
                    .collect();
                given.into_iter().collect()
            } else {
                read.domain()
            };
            (*k, values)
        })
        .collect();
    // The index of a state of a scene, from the value of each read; every domain of a
    // dimension is 0 to its number of values.
    let state_index = |scene: usize, values: &[u16]| -> usize {
        values
            .iter()
            .zip(&domains[scene])
            .fold(0, |i, (&v, d)| i * d.len() + usize::from(v))
    };
    // The states of the target that a button can arrive in from a state of its scene.
    // A read of the target whose stored values are all known after the move (read by
    // the scene left, written by the button, reset by the move or set by the target's
    // `on_enter`) has the value they give; one that the move does not touch keeps the
    // value it had, if the scene left reads it; any other can have any value it can
    // give.
    let arrivals = |from: usize, state: &[u16], b: &SceneButton| -> Vec<usize> {
        let mut known: BTreeMap<VariableId, u16> = BTreeMap::new();
        for (d, k) in dims[from].iter().enumerate() {
            if let crate::state::Source::Stored(id) = lowerer.reads[k].source {
                known.insert(id, state[d]);
            }
        }
        let mut touched: BTreeSet<VariableId> = BTreeSet::new();
        let apply = |effects: &[Effect],
                     known: &mut BTreeMap<VariableId, u16>,
                     touched: &mut BTreeSet<VariableId>| {
            for e in effects {
                let id = e.variable();
                touched.insert(id);
                match *e {
                    Effect::Set { value, .. } => {
                        known.insert(id, value);
                    }
                    _ => {
                        if let Some(v) = known.get_mut(&id) {
                            *v = e.apply(*v, lowerer.model.range(id).0);
                        }
                    }
                }
            }
        };
        apply(&b.planned.effects, &mut known, &mut touched);
        let Target::Here(to) = b.target else {
            // Another age: no state of this stack.
            return Vec::new();
        };
        if b.planned.to != To::Stay {
            let (into, out_of) = (scene_id(keys[to]), scene_id(keys[from]));
            for (id, list, initial) in &local {
                if list.contains(&into) && !list.contains(&out_of) {
                    known.insert(*id, *initial);
                    touched.insert(*id);
                }
            }
            apply(on_enter[to], &mut known, &mut touched);
        }
        let choices: Vec<Vec<u16>> = dims[to]
            .iter()
            .zip(&domains[to])
            .map(|(k, domain)| {
                let srcs = &sources[k];
                if srcs.iter().all(|id| known.contains_key(id)) {
                    vec![lowerer.model.eval_any(&lowerer.reads[k], &|id| known[&id])]
                } else if let Some(d) = dims[from].iter().position(|x| x == k)
                    && !srcs.iter().any(|id| touched.contains(id))
                {
                    vec![state[d]]
                } else {
                    can_give[k]
                        .iter()
                        .copied()
                        .filter(|v| domain.contains(v))
                        .collect()
                }
            })
            .collect();
        product(&choices)
            .iter()
            .map(|values| state_index(to, values))
            .collect()
    };
    // For each scene, button and state, the states the button arrives in, for the
    // states in which it is shown.
    let moves: Vec<Vec<Vec<Option<Vec<usize>>>>> = (0..keys.len())
        .map(|scene| {
            buttons[scene]
                .iter()
                .map(|b| {
                    states[scene]
                        .iter()
                        .map(|state| shown(scene, b, state).then(|| arrivals(scene, state, b)))
                        .collect()
                })
                .collect()
        })
        .collect();
    // A link to another age always leads on: that age's lowering takes it from there. A
    // button that only plays sounds leads nowhere new.
    let leads = |scene: usize, bi: usize, s: usize, live: &[Vec<bool>]| {
        let b = &buttons[scene][bi];
        !b.planned.idle()
            && moves[scene][bi][s]
                .as_ref()
                .is_some_and(|to| match b.target {
                    Target::Here(target) => to.iter().any(|&t| live[target][t]),
                    Target::Away(_) => true,
                })
    };
    // States with no button that leads to a live state are taken out until none are
    // left.
    let mut live: Vec<Vec<bool>> = states.iter().map(|s| vec![true; s.len()]).collect();
    loop {
        let mut changed = false;
        for scene in 0..keys.len() {
            for s in 0..states[scene].len() {
                if live[scene][s] && !(0..buttons[scene].len()).any(|bi| leads(scene, bi, s, &live))
                {
                    live[scene][s] = false;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // The states reached from the start, in the state a new game starts in.
    let start = position[&default_key(graph.start)];
    let mut known: BTreeMap<VariableId, u16> = lives.values().map(|v| (v.id, v.initial)).collect();
    for e in on_enter[start] {
        let id = e.variable();
        let v = known[&id];
        known.insert(id, e.apply(v, lowerer.model.range(id).0));
    }
    let initial: Vec<u16> = dims[start]
        .iter()
        .map(|k| {
            let read = &lowerer.reads[k];
            if sources[k].iter().all(|id| known.contains_key(id)) {
                lowerer.model.eval_any(read, &|id| known[&id])
            } else {
                read.initial
            }
        })
        .collect();
    let first = state_index(start, &initial);
    if !live[start][first] {
        return Err(Error::DeadStart(graph.start));
    }
    let mut reached: Vec<Vec<bool>> = states.iter().map(|s| vec![false; s.len()]).collect();
    reached[start][first] = true;
    let mut queue = VecDeque::from([(start, first)]);
    while let Some((scene, s)) = queue.pop_front() {
        for (bi, b) in buttons[scene].iter().enumerate() {
            let Target::Here(target) = b.target else {
                continue;
            };
            for &t in moves[scene][bi][s].iter().flatten() {
                if live[target][t] && !reached[target][t] {
                    reached[target][t] = true;
                    queue.push_back((target, t));
                }
            }
        }
    }
    let kept: BTreeSet<usize> = (0..keys.len())
        .filter(|&s| reached[s].iter().any(|&r| r))
        .collect();

    // The disc.
    let mut scenes = Vec::new();
    let mut lowered_cards = BTreeSet::new();
    let mut report_state = StateReport::default();
    let mut max_buttons = 0;
    let mut lowered_buttons: BTreeSet<(u16, u16)> = BTreeSet::new();
    let mut motions = BTreeMap::new();
    let mut marked = BTreeMap::new();
    // What each scene's looks do to the background sound: its own still's, then each
    // variant's.
    let mut backgrounds: Vec<Vec<Background>> = Vec::new();
    for &scene in &kept {
        let (card_id, origin) = keys[scene];
        let look = &looks[&card_id];
        let mut with_button: BTreeSet<usize> = BTreeSet::new();
        // The states in which each button is shown, merged for buttons of the same
        // hotspot and part of it that do the same.
        let mut groups: Vec<(&SceneButton, BTreeSet<Vec<u16>>)> = Vec::new();
        for (bi, b) in buttons[scene].iter().enumerate() {
            if let Target::Here(target) = b.target
                && !kept.contains(&target)
            {
                continue;
            }
            // A button that only plays sounds is shown wherever it is enabled, in the
            // states play can stay in.
            let rows: Vec<usize> = (0..states[scene].len())
                .filter(|&s| match b.planned.idle() {
                    true => live[scene][s] && shown(scene, b, &states[scene][s]),
                    false => leads(scene, bi, s, &live),
                })
                .collect();
            if !b.planned.idle() {
                with_button.extend(rows.iter().copied());
            }
            let rows = rows.into_iter().map(|s| states[scene][s].clone());
            match groups.iter_mut().find(|(g, _)| {
                g.planned.index == b.planned.index
                    && g.planned.rect == b.planned.rect
                    && g.planned.effects == b.planned.effects
                    && g.planned.sounds == b.planned.sounds
                    && g.target == b.target
                    && (g.planned.to == To::Stay) == (b.planned.to == To::Stay)
            }) {
                Some((_, set)) => set.extend(rows),
                None => groups.push((b, rows.collect())),
            }
        }
        let mut list = Vec::new();
        let mut used_ids: BTreeMap<u16, u32> = BTreeMap::new();
        for (b, rows) in groups {
            let leaf = |d: usize, set: &BTreeSet<u16>| {
                lowerer
                    .model
                    .condition(&lowerer.reads[&dims[scene][d]], set)
            };
            let when = match factor(&domains[scene], &rows, &leaf) {
                Tri::Never => continue,
                Tri::Always => None,
                Tri::When(c) => Some(c),
            };
            let n = used_ids.entry(b.planned.index).or_insert(0);
            let id = ButtonId(u32::from(b.planned.index) + *n * BUTTON_ID_STEP);
            *n += 1;
            report_state.guarded_buttons += usize::from(when.is_some());
            lowered_buttons.insert((card_id, b.planned.index));
            list.push(Button {
                id,
                rect: b.planned.rect,
                action: Action {
                    effects: b.planned.effects.clone(),
                    go_to: match b.target {
                        _ if b.planned.to == To::Stay => None,
                        Target::Here(target) => Some(scene_id(keys[target])),
                        Target::Away(to) => Some(to),
                    },
                    clips: b
                        .planned
                        .sounds
                        .iter()
                        .map(|&s| click_sounds::mark(s))
                        .collect(),
                },
                hint: b.planned.hint,
                when,
            });
            marked.extend(click_sounds::marks(&b.planned.sounds));
        }
        if used_ids.len() > MAX_BUTTONS {
            return Err(Error::TooManyButtons {
                card: card_id,
                buttons: used_ids.len(),
            });
        }
        let dead = states[scene].len() - with_button.len();
        if dead > 0 {
            report_state.dead_states += dead;
            report_state.waiting.push(scene_id(keys[scene]));
        }
        max_buttons = max_buttons.max(used_ids.len());
        if origin.is_some() && origins[&card_id].first() != origin.as_ref() {
            report_state.zoom_copies += 1;
        }
        if lowered_cards.insert(card_id) {
            let plan = &plans[&card_id];
            report_state.zip_hotspots += plan.zip;
            report_state.actions_lowered += plan.lowered;
            for why in &plan.left {
                match why {
                    Left::Unknown => report_state.actions_unknown += 1,
                    _ => *report_state.actions_left.entry(why.name()).or_default() += 1,
                }
            }
            report_state.never_enabled += plan.never_enabled;
        }
        let media = |hash| MediaRef {
            hash,
            kind: MediaKind::Still,
        };
        if !look.variants.is_empty() {
            report_state.varying_scenes += 1;
        }
        report_state.variants += look.variants.len();
        let mut motion = |(hash, looping, _): &Look| {
            let (source, millis) = loops::motion_source(*hash, looping)?;
            let clip = source.clip(millis);
            motions.insert(clip.media.hash, source);
            Some(clip)
        };
        backgrounds.push(
            std::iter::once(look.still.2)
                .chain(look.variants.iter().map(|(_, l)| l.2))
                .collect(),
        );
        scenes.push(Scene {
            id: scene_id(keys[scene]),
            still: media(look.still.0),
            variants: look
                .variants
                .iter()
                .map(|(when, look)| Variant {
                    when: when.clone(),
                    still: media(look.0),
                    motion: motion(look),
                    cue: look.2.cue(),
                    sound: None,
                })
                .collect(),
            on_enter: on_enter[scene].to_vec(),
            buttons: list,
            source_size: look.size,
            clips: Vec::new(),
            motion: motion(&look.still),
            cue: look.still.2.cue(),
            sound: None,
        });
    }

    // The sounds the looks hold, while every scene still has its card's looks.
    let mut held_sounds = background::lower_held_sounds(
        &stack.name,
        lowerer.archive,
        &mut scenes,
        &backgrounds,
        scene_id(keys[start]),
    );

    let mut used = BTreeSet::new();
    for scene in &scenes {
        for v in &scene.variants {
            v.when.variables(&mut used);
        }
        used.extend(scene.on_enter.iter().map(Effect::variable));
        for b in &scene.buttons {
            if let Some(c) = &b.when {
                c.variables(&mut used);
            }
            used.extend(b.action.effects.iter().map(Effect::variable));
        }
    }
    let mut kept_scenes_of: BTreeMap<u16, Vec<SceneId>> = BTreeMap::new();
    for &scene in &kept {
        kept_scenes_of
            .entry(keys[scene].0)
            .or_default()
            .push(scene_id(keys[scene]));
    }
    let variables = lowerer.model.variables(&used, &kept_scenes_of, &index);

    let mut dropped: BTreeMap<HotspotClass, usize> =
        HotspotClass::ALL.iter().map(|&c| (c, 0)).collect();
    for hotspot in &graph.hotspots {
        if lowered_cards.contains(&hotspot.card)
            && !lowered_buttons.contains(&(hotspot.card, hotspot.index))
        {
            *dropped.entry(hotspot.class).or_default() += 1;
        }
    }
    let dead_ends: Vec<u16> = plans
        .keys()
        .copied()
        .filter(|c| !lowered_cards.contains(c))
        .collect();
    let used_stills: BTreeSet<ContentHash> = scenes
        .iter()
        .flat_map(|s| std::iter::once(s.still.hash).chain(s.variants.iter().map(|v| v.still.hash)))
        .collect();
    let stills: BTreeMap<ContentHash, Still> = lowerer
        .stills
        .into_iter()
        .filter(|(h, _)| used_stills.contains(h))
        .collect();
    let mut disc = Disc {
        scenes,
        entry: scene_id(keys[start]),
        variables,
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    disc.sort_by_id();
    report_state.copies = copies::split_scenes(&stack.name, &mut disc)?;
    let mut clips = crate::clips::lower_clips(stack, &mut disc);
    clips.extend(motions);
    // The sounds held over looks: the maze runner's hints.
    let mut sounds = BTreeMap::new();
    if stack.name == "selen" {
        for id in crate::maze::hint_sounds() {
            if let Some((resource, bytes)) = crate::clips::sound_resource(lowerer.archive, id)
                && let Some(millis) = crate::clips::wave_millis(&bytes)
            {
                sounds.insert(id, (resource, millis));
            }
        }
    }
    clips.extend(
        crate::one_shots::lower_one_shots(stack, &mut lowerer.model, &mut disc, &sounds).sources,
    );
    clips.extend(crate::story::lower_look_motions(stack, &mut disc, &stills));
    // The clicks' sounds, once every other clip is in place.
    let mut lengths = BTreeMap::new();
    for id in marked.values().map(|s| s.id).collect::<BTreeSet<u16>>() {
        if let Some((resource, bytes)) = crate::clips::sound_resource(lowerer.archive, id)
            && let Some(millis) = crate::clips::wave_millis(&bytes)
        {
            lengths.insert(id, (resource, millis));
        }
    }
    let sounded = click_sounds::lower_click_sounds(stack, &mut disc, &marked, &lengths, &mut clips);
    report_state.click_sounds = sounded.buttons;
    report_state.click_sounds_left = sounded.left;
    // The music the cards start, once every look's motion is in place.
    report_state.cues = music::lower_cues(&stack.name, lowerer.archive, &mut disc, &mut clips);
    background::settle(&mut disc, &mut held_sounds);
    report_state.held_sounds = disc.scenes.iter().map(|s| s.sounds().count()).sum();
    report_state.movies = movies_played(&disc, &clips);
    report_state.variables = disc.variables.len();
    report_state.waiting.sort_unstable();
    report_state.composited = stills.values().filter(|s| s.is_composited()).count();
    report_state.unlowered = lowerer.model.unlowered;
    let report = Report {
        stack: graph.stack.clone(),
        start: graph.start,
        scenes: disc.scenes.len(),
        buttons: disc.scenes.iter().map(|s| s.buttons.len()).sum(),
        max_buttons: max_buttons.max(
            disc.scenes
                .iter()
                .map(|s| s.buttons.len())
                .max()
                .unwrap_or(0),
        ),
        dropped,
        dead_ends,
        state: Some(report_state),
    };
    let ids: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
    disc.checkpoints = checkpoints(&[(stack.name.as_str(), ids)], &disc.variables);
    disc.pages = pages(&disc.scenes, &disc.variables);
    Ok(Lowering {
        disc,
        stills,
        clips,
        sounds: held_sounds,
        report,
    })
}
