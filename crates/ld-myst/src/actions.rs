//! What the age handlers that the lowering carries to the disc do, as changes to
//! catalogue numbers under conditions on them, and which puzzle each handler that it
//! does not carry belongs to. `docs/lowering.md` (Actions) describes the rules and
//! `docs/handlers.md` the handlers.

use std::collections::BTreeSet;

use ld_mohawk::{Opcode, ScriptEntry};

use crate::age_pages;
use crate::atrus;
use crate::book::{LEFT_PAGE, RIGHT_PAGE, combination_back, combination_forward, journal_buttons};
use crate::clock::{
    BOTTOM_GEAR, CLOCK_BUTTON, GEARS_EXIT, GEARS_INIT, HOUR, HOUR_WHEEL, LEFT_LEVER, MINUTE,
    MINUTE_WHEEL, RESET_LEVER, RIGHT_LEVER, TOP_GEAR, clock_button_cases, lever_buttons,
    reset_buttons, wheel_buttons,
};
use crate::code_lock;
use crate::courtyard;
use crate::drawers;
use crate::elevator;
use crate::escape;
use crate::fireplace;
use crate::fortress;
use crate::generator::{
    BREAKER_LEVER, BUTTON_HANDLER, ROOM_EXIT, ROOM_INIT, breaker_buttons, button_cases,
};
use crate::imager::{
    DIGIT_HANDLER, ERASE, ERASE_STOP, IMAGER_EXIT, IMAGER_INIT, PLAY, digit_cases, erase_cases,
    play_cases,
};
use crate::maze;
use crate::observatory;
use crate::power;
use crate::pump;
use crate::receiver;
use crate::rocket;
use crate::rocket::{
    KEY, LEVER, OPEN_BOOK, PANEL_EXIT, PANEL_INIT, PIANO_INIT, SLIDER, key_buttons,
    open_book_cases, slider_buttons,
};
use crate::safe::{DIAL_HANDLER, DIALS, HANDLE, dial_cases, handle_buttons};
use crate::sound_lock;
use crate::stack::Card;
use crate::state::{BLUE_PAGES, BOOKS_GONE, ENDING, HELD_PAGE, RED_PAGES, WHITE_PAGE};
use crate::tower::{MAP_CONTROL, turn_cases};
use crate::tree::{
    BASEMENT_OPEN, BASEMENT_SHUT, BOILER_OPEN, BOILER_SHUT, MATCH, MATCHBOX, NO_MATCH, PILOT_LIGHT,
    RELEASE, TREE_CARD, pilot_buttons, release_buttons, strike_buttons, valve_buttons,
    wait_buttons,
};
use crate::variants::SCRATCH;
use crate::water;

/// A condition on the values of catalogue numbers read on the card, all of which must
/// hold: each number's value is one of its set.
pub(crate) type When = Vec<(u16, BTreeSet<u16>)>;

/// A change to a catalogue number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Write {
    /// Set it to the value.
    Set(u16, u16),
    /// Flip it between 0 and 1.
    Toggle(u16),
    /// Flip the bits of the mask, for a number that holds a set of flags as bits.
    FlipBits(u16, u16),
    /// Add the amount, a bit that is known to be clear.
    AddBit(u16, u16),
    /// Add the amount, stopping at the last value.
    Add(u16, u16),
    /// Subtract the amount, stopping at 0.
    Subtract(u16, u16),
    /// Add the amount, going round past the last value to 0.
    Turn(u16, u16),
}

/// What a script entry does in the states where `when` holds, in the state the entry
/// runs in: its changes, in order, and the card it goes to, if it goes to one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Case {
    pub when: When,
    pub writes: Vec<Write>,
    pub to: Option<u16>,
}

impl Case {
    pub(crate) fn new(when: When, writes: Vec<Write>) -> Self {
        Self {
            when,
            writes,
            to: None,
        }
    }

    pub(crate) fn always(writes: Vec<Write>) -> Self {
        Self::new(Vec::new(), writes)
    }
}

/// Why a hotspot that changes state gets no button for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Left {
    /// It is part of a puzzle that is lowered on its own, often after a redesign for
    /// the remote.
    Puzzle(&'static str),
    /// It links to another age.
    Link,
    /// What it does is not understood, or not expressed yet.
    Unknown,
}

impl Left {
    /// The name the report gives it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Left::Puzzle(name) => name,
            Left::Link => "links to other ages",
            Left::Unknown => "unknown",
        }
    }
}

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

/// Myst Island's marker switches, the dock's first.
const DOCK_SWITCH: u16 = 4;
const OTHER_SWITCHES: [u16; 7] = [2, 3, 5, 6, 7, 8, 9];
/// The dock vault: shut, open and empty, open with the white page.
const DOCK_VAULT: u16 = 41;
const VAULT_SHUT: u16 = 0;
const VAULT_EMPTY: u16 = 1;
const VAULT_WITH_PAGE: u16 = 2;
/// The bookcase just moved.
const BOOKCASE_MOVED: u16 = 303;
/// Channelwood's holoprojector's buttons' handler, and the recording they pick.
const HOLOPROJECTOR: u16 = 117;
const RECORDING: u16 = 17;
/// Controls and hover areas that only play a movie, move a picture or light one while
/// the pointer is over them, by their handlers: Stoneship's telescope, Achenar's
/// hologram's slider and the cloud orbs; Mechanical's bird's crank and its three
/// crystals.
const TELESCOPE: [u16; 3] = [105, 106, 107];
const HOLOGRAM_SLIDER: [u16; 3] = [113, 114, 115];
const CLOUD_ORB: [u16; 2] = [121, 122];
const BIRD_CRANK: [u16; 3] = [101, 102, 103];
const CRYSTALS: [[u16; 2]; 3] = [[127, 128], [129, 130], [131, 132]];
/// Mechanical's handler that turns a throne's way through on or off by its panel.
const THRONE_PASSAGE: u16 = 100;
/// The variable words that name the red and the blue book to handlers 115 and 300.
const RED_BOOK: u16 = 100;
const BLUE_BOOK: u16 = 101;

/// The cards a fireplace page put in its brother's book ends the game on (handler
/// 115's losing card): the player trapped in the book. The game has no way on from
/// them; the disc gives each a button, its hotspot, that shows the card again, so that
/// the ending is a scene play reaches, and the remote's Title and Menu keys lead on
/// from there (a new game, or a save code).
pub(crate) const TRAPPED_ENDINGS: [u16; 2] = [4739, 4741];

/// The scenes of the trapped endings ([`TRAPPED_ENDINGS`]), whose menus have no button
/// that leads on: the end of the game, left by the remote's Title and Menu keys.
pub fn end_screens() -> BTreeSet<ld_ir::SceneId> {
    TRAPPED_ENDINGS
        .iter()
        .map(|&card| ld_ir::SceneId(u32::from(card)))
        .collect()
}

/// A book's bits: its five age pages from bit 0, the fireplace page and "complete".
const AGE_PAGES: u16 = 5;
const FIREPLACE_PAGE: u16 = 1 << 5;
const COMPLETE: u16 = 1 << 6;

/// What a page in its place reads as, for `TakePage`: the page, by the catalogue
/// number of its place. The pages read through a formula are in `state.rs`.
pub(crate) fn vault_page(stack: &str, number: u16) -> Option<u16> {
    (stack == "myst" && number == DOCK_VAULT).then_some(WHITE_PAGE)
}

/// The cases of `TakePage` on a place that is a stored value: the dock vault, which
/// holds the page while it is open with it.
pub(crate) fn take_from_vault(page: u16) -> Vec<Case> {
    vec![
        Case::new(
            vec![(DOCK_VAULT, one(VAULT_WITH_PAGE))],
            vec![
                Write::Set(DOCK_VAULT, VAULT_EMPTY),
                Write::Set(HELD_PAGE, page),
            ],
        ),
        Case::new(
            vec![(DOCK_VAULT, one(VAULT_EMPTY)), (HELD_PAGE, one(page))],
            vec![
                Write::Set(DOCK_VAULT, VAULT_WITH_PAGE),
                Write::Set(HELD_PAGE, 0),
            ],
        ),
    ]
}

/// The cases of `TakePage` on a place read through a formula, read as `number`, which
/// reads one of `there` while the page is there and one of `gone` while it is not but
/// could be: take the page while it is there, put it back while it is held.
pub(crate) fn take_page(
    number: u16,
    page: u16,
    there: BTreeSet<u16>,
    gone: BTreeSet<u16>,
) -> Vec<Case> {
    vec![
        Case::new(vec![(number, there)], vec![Write::Set(HELD_PAGE, page)]),
        Case::new(
            vec![(number, gone), (HELD_PAGE, one(page))],
            vec![Write::Set(HELD_PAGE, 0)],
        ),
    ]
}

/// The cases of a handler the lowering carries to the disc, in the state the handler
/// runs in, `None` for any other handler. States that no case covers change nothing.
pub(crate) fn handler_cases(stack: &str, number: u16, entry: &ScriptEntry) -> Option<Vec<Case>> {
    Some(match (stack, number) {
        // The dock switch just turned off: the vault opens if the seven others are on,
        // with the white page in it unless it is held or the books are gone.
        ("myst", 113) => {
            let mut open: When = vec![(DOCK_SWITCH, one(0))];
            open.extend(OTHER_SWITCHES.iter().map(|&n| (n, one(1))));
            let with = |extra: When, value| {
                let mut when = open.clone();
                when.extend(extra);
                Case::new(when, vec![Write::Set(DOCK_VAULT, value)])
            };
            let pages: BTreeSet<u16> = (0..WHITE_PAGE).collect();
            let endings: BTreeSet<u16> = (0..BOOKS_GONE).collect();
            vec![
                with(
                    vec![(HELD_PAGE, pages.clone()), (ENDING, endings)],
                    VAULT_WITH_PAGE,
                ),
                with(
                    vec![(HELD_PAGE, pages), (ENDING, one(BOOKS_GONE))],
                    VAULT_EMPTY,
                ),
                with(vec![(HELD_PAGE, one(WHITE_PAGE))], VAULT_EMPTY),
            ]
        }
        // The dock switch just turned on: the vault shuts if all eight are on.
        ("myst", 114) => {
            let mut all: When = vec![(DOCK_SWITCH, one(1))];
            all.extend(OTHER_SWITCHES.iter().map(|&n| (n, one(1))));
            vec![Case::new(all, vec![Write::Set(DOCK_VAULT, VAULT_SHUT)])]
        }
        // Leaving the dock with the vault open turns its switch back on and shuts it.
        ("myst", 198) => vec![Case::new(
            vec![(DOCK_VAULT, [VAULT_EMPTY, VAULT_WITH_PAGE].into())],
            vec![
                Write::Set(DOCK_SWITCH, 1),
                Write::Set(DOCK_VAULT, VAULT_SHUT),
            ],
        )],
        // Putting the held page in a brother's book: one of its five age pages goes
        // in, the fireplace page ends the game on the losing card (the first
        // argument), anything else changes nothing; each but the ending then shows the
        // book's cover (the second argument).
        ("myst", 115) => {
            let (book, first) = match entry.var {
                RED_BOOK => (RED_PAGES, 7),
                BLUE_BOOK => (BLUE_PAGES, 1),
                _ => return None,
            };
            let (&losing, &cover) = (entry.args.first()?, entry.args.get(1)?);
            let mut cases: Vec<Case> = (0..5)
                .map(|bit| Case {
                    when: vec![(HELD_PAGE, one(first + bit))],
                    writes: vec![Write::AddBit(book, 1 << bit), Write::Set(HELD_PAGE, 0)],
                    to: Some(cover),
                })
                .collect();
            cases.push(Case {
                when: vec![(HELD_PAGE, one(first + 5))],
                writes: Vec::new(),
                to: Some(losing),
            });
            cases.push(Case {
                when: vec![(
                    HELD_PAGE,
                    (0..14)
                        .filter(|p| !(first..first + 6).contains(p))
                        .collect(),
                )],
                writes: Vec::new(),
                to: Some(cover),
            });
            cases
        }
        // Leaving a brother's book (the variable word names it, as for 115): with its
        // five age pages in, it is complete from then on.
        ("myst", 300) => {
            let book = match entry.var {
                RED_BOOK => RED_PAGES,
                BLUE_BOOK => BLUE_PAGES,
                _ => return None,
            };
            let five = (1 << AGE_PAGES) - 1;
            vec![Case::new(
                vec![(book, [five, five | FIREPLACE_PAGE].into())],
                vec![Write::AddBit(book, COMPLETE)],
            )]
        }
        // A button of the fireplace grid pressed in or let out; the grid's card's entry,
        // which lets them all out.
        ("myst", n) if let Some(cases) = fireplace::handler_cases(n, entry) => cases,
        // Leaving the cabin drops the match, lit or not.
        ("myst", 169) => vec![Case::always(vec![Write::Set(MATCH, NO_MATCH)])],
        // Card entry: the dock forechamber's door and the rocket's book start at 0.
        ("myst", 203 | 220) => vec![Case::always(vec![Write::Set(SCRATCH, 0)])],
        // Card entry: the bookcase's movie has been seen.
        ("myst", 209) => vec![Case::always(vec![Write::Set(BOOKCASE_MOVED, 0)])],
        // Card entry of the tower map: its loop draws the buildings and the tower's
        // line and turns the tower while the mouse is held; the disc draws the first two
        // into the map's stills and turns the tower with the map's button.
        ("myst", 202) => Vec::new(),
        // The button under the clock raises the bridge at the engine's time, and
        // lowers it at any other.
        ("myst", CLOCK_BUTTON) => clock_button_cases(),
        // Card entry and exit of the clock tower's gears: the gears and the weight are
        // the card's own, and start where the entry handler puts them.
        ("myst", GEARS_INIT | GEARS_EXIT) => Vec::new(),
        // A dial of the cabin safe, named by the variable word: a digit on.
        ("myst", DIAL_HANDLER) if DIALS.contains(&entry.var) => dial_cases(entry.var),
        // The imager's digit buttons, by the digit's variable word and the way.
        ("myst", DIGIT_HANDLER) => digit_cases(entry.var, entry.args.first() == Some(&1))?,
        // The imager's play button, and its erase button: a first press lights it, a
        // second erases. The handler before the erase stops the game's ticking, and
        // the imager's card entry and exit only start and stop movies.
        ("myst", PLAY) => play_cases(),
        ("myst", ERASE) => erase_cases(),
        ("myst", ERASE_STOP | IMAGER_INIT | IMAGER_EXIT) => Vec::new(),
        // A generator button, named by the variable word of the disc's copy of the
        // card: down or up, and a breaker tripped past the limit. The card's entry and
        // exit only move the needles towards the voltage, which the disc shows as it is.
        ("myst", BUTTON_HANDLER) => button_cases(entry.var)?,
        ("myst", ROOM_INIT | ROOM_EXIT) => Vec::new(),
        // The rocket's book, once the lever shows it: a click opens it. The panel's
        // entry and exit put the sliders where they were and forget them, which the
        // disc does by keeping them on the panel's cards; the piano's entry does
        // nothing.
        ("myst", OPEN_BOOK) => open_book_cases(),
        ("myst", PANEL_INIT | PANEL_EXIT | PIANO_INIT) => Vec::new(),
        // The observatory's go button: the viewer shows the sky of the date set. The
        // panel's entry places the sliders and the viewer by the setting, which the
        // disc keeps on the panel's cards from the date play starts at.
        ("myst", observatory::GO) => observatory::go_cases(),
        ("myst", observatory::PANEL_INIT) => Vec::new(),
        // After a courtyard box is opened or shut: the ship afloat exactly while the
        // boxes open are the engine's answer. A box card's entry only remembers the
        // box's sound.
        ("myst", courtyard::CHECK) => courtyard::check_cases(),
        ("myst", courtyard::BOX_INIT) => Vec::new(),
        // Channelwood's tank valve opens and shuts; stepping into an elevator whose
        // door is open goes to its car. The card entries of the levers and the valves
        // only name the hotspot or the valve the card's control works.
        ("channel", water::TANK_OPEN) => water::tank_cases(true),
        ("channel", water::TANK_SHUT) => water::tank_cases(false),
        ("channel", water::STEP_IN) => water::step_in_cases(&entry.args)?,
        ("channel", water::LEVER_INIT | water::VALVE_INIT) => Vec::new(),
        // Channelwood's holoprojector: a button picks the recording (its argument) that
        // the monitor and the hologram play.
        ("channel", HOLOPROJECTOR) => {
            vec![Case::always(vec![Write::Set(
                RECORDING,
                *entry.args.first()?,
            )])]
        }
        // Sirrus's bed drawer opens, and is shut each time a card of his room is
        // entered.
        ("channel", age_pages::OPEN_DRAWER) => {
            vec![Case::always(vec![Write::Set(age_pages::DRAWER_OPEN, 1)])]
        }
        ("channel", age_pages::SHUT_DRAWER) => {
            vec![Case::always(vec![Write::Set(age_pages::DRAWER_OPEN, 0)])]
        }
        // Mechanical's elevator room's entry only puts the cog at rest, where the disc
        // always shows it.
        ("mechan", elevator::ROOM_INIT) => Vec::new(),
        // The fortress's rotation room's entry shows the gears and runs the levers,
        // which the disc does with the speed lever's button; the simulator's entries
        // play its start-up and run its hologram, which keeps nothing.
        ("mechan", fortress::ROOM_INIT) => Vec::new(),
        ("mechan", n) if fortress::SIMULATOR_INIT.contains(&n) => Vec::new(),
        // Stepping out of the elevator at the top waits for the countdown, which the
        // disc does not time; the rotation room's call button stops the gears' movie.
        ("mechan", escape::WAIT | escape::STOP_GEARS) => Vec::new(),
        // A throne's panel, after its script toggles it, turns the way through on or
        // off by it, which the disc does by the panel's variable.
        ("mechan", THRONE_PASSAGE) => Vec::new(),
        // Selenitic's receiver: picking a source, its sound, the sigma button and the
        // card's entry change nothing the disc keeps, the source being the card shown.
        ("selen", n) if let Some(cases) = receiver::handler_cases(n) => cases,
        // Selenitic's sound lock: the card's entry puts the sliders where the disc keeps
        // them on the lock's cards, and the button's handler is the button's own.
        ("selen", n) if let Some(cases) = sound_lock::handler_cases(n) => cases,
        // Selenitic's maze runner: a move goes where the engine's table says, and the
        // door button opens onto the station at the entry or the exit.
        ("selen", n) if let Some(cases) = maze::handler_cases(n, entry) => cases,
        // Stoneship's key falls down the lighthouse's stairs if held, and the chest's
        // card's entry marks it shut; a compass rose button lights the ship's chamber
        // or makes the power fail; the battery's gauge and the tunnels' alarm keep
        // nothing.
        ("stone", n) if let Some(cases) = pump::handler_cases(n, entry) => cases,
        ("stone", n) if let Some(cases) = power::handler_cases(n, entry) => cases,
        // Opening the door of a brother's room, which its card's entry shuts again.
        ("stone", 101) => vec![Case::always(vec![Write::Set(18, 1)])],
        // The brothers' drawers: shutting one leaves none open; sliding one open only
        // draws it, the script setting which is open.
        ("stone", n) if let Some(cases) = drawers::handler_cases(n) => cases,
        // D'ni: entering Atrus's room decides the ending by the page held; his hand
        // takes the white page while he asks for it, and stands for the wait while he
        // is away; the room's exits do nothing.
        ("dunny", n) if let Some(cases) = atrus::handler_cases(n, entry) => cases,
        _ => return None,
    })
}

/// A part of a control's rectangle: the rectangle cut across into `of` bands of equal
/// height, and this one the `index`th from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Band {
    pub index: u16,
    pub of: u16,
}

impl Band {
    /// The whole rectangle.
    pub(crate) const WHOLE: Band = Band { index: 0, of: 1 };
}

/// One button a control gives: the part of the control's rectangle it takes, and its
/// cases. States that no case covers change nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ControlButton {
    pub band: Band,
    pub cases: Vec<Case>,
}

/// The buttons of a control (a hotspot of kinds 10 to 12, which the game drives with
/// the mouse held) that the lowering carries to the disc, by the card it is on, its
/// mouse-down, drag and mouse-up handlers and the variable of its image list, `None`
/// for any other control.
pub(crate) fn control_buttons(
    stack: &str,
    card: u16,
    handlers: [u16; 3],
    variable: u16,
) -> Option<Vec<ControlButton>> {
    match (stack, handlers) {
        // The tower on the library's map: steps to the next position.
        ("myst", MAP_CONTROL) => Some(vec![ControlButton {
            band: Band::WHOLE,
            cases: turn_cases(),
        }]),
        // The combination book's left and right pages: back and forward by one page,
        // by five, and to the first or the last.
        ("myst", LEFT_PAGE) => Some(combination_back()),
        ("myst", RIGHT_PAGE) => Some(combination_forward()),
        // The clock's wheels: a step of the hour or the minute, and the hand's close-up
        // from the wheels' card.
        ("myst", HOUR_WHEEL) => Some(wheel_buttons(card, HOUR)),
        ("myst", MINUTE_WHEEL) => Some(wheel_buttons(card, MINUTE)),
        // The clock tower's gear levers: pull, and pull and hold; and the reset lever.
        ("myst", LEFT_LEVER) => Some(lever_buttons(TOP_GEAR)),
        ("myst", RIGHT_LEVER) => Some(lever_buttons(BOTTOM_GEAR)),
        ("myst", RESET_LEVER) => Some(reset_buttons()),
        // The boiler's valve wheels, in the cabin and under the tree: a step open or
        // shut; and the pressure release inside the tree.
        ("myst", BOILER_OPEN | BASEMENT_OPEN) => Some(valve_buttons(true)),
        ("myst", BOILER_SHUT | BASEMENT_SHUT) => Some(valve_buttons(false)),
        ("myst", RELEASE) => Some(release_buttons()),
        // The cabin safe's handle: opens the safe at the combination.
        ("myst", HANDLE) => Some(handle_buttons()),
        // A circuit breaker's lever, named by its variable: resets its breaker.
        ("myst", BREAKER_LEVER) => breaker_buttons(variable),
        // A rocket slider, named by its variable: a note up or down on its close-up,
        // its close-up elsewhere. The rocket's lever: the book at the engine's notes
        // with power. A piano key: its note.
        ("myst", SLIDER) => slider_buttons(card, variable),
        ("myst", LEVER) => Some(rocket::lever_buttons(card)),
        ("myst", KEY) => Some(key_buttons(card)),
        // The observatory's sliders and buttons: a step back or on of a part of the
        // setting on its close-up, the close-up of their column's first part elsewhere.
        ("myst", handlers) if observatory::is_control(handlers) => {
            observatory::control_buttons(card, handlers)
        }
        // Channelwood's levers that do not work from their side, or at all: a sound.
        ("channel", [_, drag, _]) if water::DEAD_LEVER_DRAGS.contains(&drag) => Some(Vec::new()),
        // Mechanical's elevator rotation lever: the elevator turns one step.
        ("mechan", elevator::LEVER) => Some(elevator::lever_buttons()),
        // The fortress's speed lever: the fortress turns to the next direction. Its
        // brake, and the simulator's levers, which keep nothing: nothing.
        ("mechan", fortress::SPEED_LEVER) => Some(fortress::speed_lever_buttons()),
        ("mechan", fortress::BRAKE) => Some(Vec::new()),
        ("mechan", handlers) if fortress::SIMULATOR_LEVERS.contains(&handlers) => Some(Vec::new()),
        // Selenitic's receiver arrows: the angle of the source shown a stop up or down.
        ("selen", receiver::RIGHT) => receiver::arrow_buttons(card, true),
        ("selen", receiver::LEFT) => receiver::arrow_buttons(card, false),
        // A slider of the sound lock, named by its variable: a note up or down on its
        // close-up, its close-up elsewhere.
        ("selen", sound_lock::SLIDER) => sound_lock::SLIDER_PANEL.buttons(card, variable),
        // Stoneship's generator's handle: the battery charged, so the power comes on.
        ("stone", power::HANDLE) => Some(power::handle_buttons()),
        // Controls that only play a movie or move a picture, keeping nothing:
        // Stoneship's telescope and Achenar's hologram's slider, Mechanical's bird's
        // crank. Nothing until movies come.
        ("stone", TELESCOPE | HOLOGRAM_SLIDER) | ("mechan", BIRD_CRANK) => Some(Vec::new()),
        _ => None,
    }
}

/// The buttons of a control that the card's `INIT` handler `init` names as its target
/// with the variable word `word`, by archive and the control's mouse-down, drag and
/// mouse-up handlers; `None` for any other.
pub(crate) fn named_control_buttons(
    stack: &str,
    init: u16,
    word: u16,
    handlers: [u16; 3],
) -> Option<Vec<ControlButton>> {
    match (stack, init) {
        // A pipe valve's handle, from any of its views: flips the valve the card names.
        ("channel", water::VALVE_INIT) if water::VALVE_HANDLES.contains(&handlers) => {
            water::valve_buttons(word)
        }
        _ => None,
    }
}

/// The `INIT` handler whose target hotspot a control runs, by archive and the control's
/// mouse-down, drag and mouse-up handlers: a lever that, pulled all the way, runs the
/// script of a hotspot the player cannot click. `None` for any other control.
pub(crate) fn operated_by(stack: &str, handlers: [u16; 3]) -> Option<u16> {
    match (stack, handlers) {
        // Channelwood's levers that work the pump bridge, the elevators and the stair
        // door.
        ("channel", [_, water::LEVER_DRAG, _]) => Some(water::LEVER_INIT),
        _ => None,
    }
}

/// The buttons of a hover area (a hotspot of kind 13, which the game drives by the
/// mouse moving over it) that the lowering carries to the disc, by its enter and leave
/// handlers, `None` for any other hover area.
pub(crate) fn hover_buttons(stack: &str, handlers: [u16; 2]) -> Option<Vec<ControlButton>> {
    match (stack, handlers) {
        // The side of the matchbox strikes a match; the pilot is lit by a lit one.
        ("myst", MATCHBOX) => Some(strike_buttons()),
        ("myst", PILOT_LIGHT) => Some(pilot_buttons()),
        // A courtyard box shows while the pointer is over it; the disc always shows it.
        ("myst", courtyard::HOVER) => Some(Vec::new()),
        // Stoneship's cloud orbs play a movie while the pointer is over them, and
        // Mechanical's crystals light: nothing until movies come, the crystals unlit.
        ("stone", CLOUD_ORB) => Some(Vec::new()),
        ("mechan", h) if CRYSTALS.contains(&h) => Some(Vec::new()),
        _ => None,
    }
}

/// The buttons of a hotspot clicked to run a script of one handler call on `card` that
/// the lowering carries as buttons of its own, by archive; `None` for any other script.
pub(crate) fn script_buttons(
    stack: &str,
    card: &Card,
    entries: &[ScriptEntry],
) -> Option<Vec<ControlButton>> {
    match (stack, entries) {
        // A journal's left and right pages: back and forward by one page, by five, and
        // to the first or the last.
        ("myst", [entry]) => match entry.opcode {
            Opcode::Handler(n) => journal_buttons(card, n),
            _ => None,
        },
        _ => None,
    }
}

/// The buttons that an `INIT` handler gives the hotspot it names as its target, which
/// the game does not let the player click, by handler; `None` for any other handler.
pub(crate) fn target_buttons(stack: &str, handler: u16) -> Option<Vec<ControlButton>> {
    match (stack, handler) {
        // The tree's picture, on each card that shows the tree: the tree moves one
        // position, as it does in the game as time passes.
        ("myst", TREE_CARD) => Some(wait_buttons()),
        _ => None,
    }
}

/// The buttons that a puzzle's redesign gives a hotspot in place of its script, by
/// archive, card and hotspot; `None` for any other: Mechanical's elevator's middle
/// button at the top, which starts the escape's countdown and then rides down, and the
/// code lock's button, which opens the staircase at the answer; Selenitic's sound lock's
/// button, which shows the door open at the answer.
pub(crate) fn hotspot_buttons(stack: &str, card: u16, index: u16) -> Option<Vec<ControlButton>> {
    match stack {
        "mechan" => escape::buttons(card, index).or_else(|| code_lock::buttons(card, index)),
        "selen" => sound_lock::buttons(card, index),
        _ => None,
    }
}

/// The cases of a toggle (opcode 0) of a catalogue number that is not a switch between
/// 0 and 1, which the lowering carries to the disc, `None` for any other number: a
/// courtyard box opens or shuts; a wheel of Mechanical's code lock turns a symbol on;
/// Stoneship's pump drains a part of the island, and its chest and key change as the
/// engine steps them.
pub(crate) fn toggle_cases(stack: &str, number: u16) -> Option<Vec<Case>> {
    match stack {
        "myst" => courtyard::toggle_cases(number),
        "mechan" => code_lock::toggle_cases(number),
        "stone" => pump::toggle_cases(number),
        _ => None,
    }
}

/// The cases of setting a catalogue number to a value (opcode 1) that does more than
/// set it, which the lowering carries to the disc, `None` for any other: shutting
/// Stoneship's side doors also turns a failed power off.
pub(crate) fn set_cases(stack: &str, number: u16, value: u16) -> Option<Vec<Case>> {
    match stack {
        "stone" => power::set_cases(number, value),
        _ => None,
    }
}

/// The puzzles that the handlers left to them belong to, by archive and handler.
const PUZZLES: &[(&str, &[u16], &str)] = &[];

/// The puzzle a handler that the lowering does not carry belongs to.
pub(crate) fn puzzle_of(stack: &str, handler: u16) -> Option<&'static str> {
    PUZZLES
        .iter()
        .find(|(s, list, _)| *s == stack && list.contains(&handler))
        .map(|(_, _, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_handler_left_has_one_puzzle() {
        let mut seen = BTreeSet::new();
        for (stack, list, _) in PUZZLES {
            for &n in *list {
                assert!(seen.insert((*stack, n)), "{stack} {n}");
            }
        }
    }
}
