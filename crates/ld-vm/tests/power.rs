//! Stoneship's generator, battery and compass rose on a synthetic stack shaped like the
//! age, lowered with state, compiled and played by `ld-vm` key by key, each sequence
//! then replayed as a script from first play: the generator's handle turns the power on
//! and it stays on as play goes on; with it on, and only then, the battery's light is
//! green, a tunnel's side door opens and the compass rose's buttons work; the right
//! button lights the ship's chamber, which opens the way to the book on its table, and
//! a wrong one makes the power fail, until the handle is used again; and the pump's
//! button turns a failed power off.

mod common;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use std::io::Cursor as Bytes;

/// Where Stoneship's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 1 << 16;

// Opcodes: set and step a variable, zoom in and out, go to the destination as on the
// lit cabin.
const SET_VARIABLE: u16 = 1;
const TOGGLE: u16 = 0;
const ZOOM_IN: u16 = 17;
const ZOOM_OUT: u16 = 18;
const GO_AHEAD: u16 = 22;

// Stoneship's age handlers: the generator's handle, by mouse-down, drag and up; a
// compass rose button, whose argument marks the right one; a side door's movie; the
// battery's card's entry; a tunnel's entry, which keeps the alarm.
const HANDLE: [u16; 3] = [108, 109, 110];
const COMPASS_BUTTON: u16 = 116;
const SIDE_DOOR_MOVIE: u16 = 120;
const GAUGE_INIT: [u16; 2] = [202, 204];
const ALARM_INIT: u16 = 205;

// Catalogue numbers of Stoneship: the pump's button for the brothers' tunnels, the
// power, a side door open, the ship's chamber light, the tunnel's light to the compass
// rose, the battery's light and a side door's picture.
const TUNNELS_BUTTON: u16 = 1;
const POWER: u16 = 14;
const SIDE_DOOR: u16 = 15;
const LIGHT: u16 = 16;
const RAISED: u16 = 20;
const TUNNEL_LIGHT: u16 = 30;
const BATTERY_LIGHT: u16 = 31;
const SIDE_DOOR_PICTURE: u16 = 33;
const PUMP: u16 = 1100;
/// The power: off, on, failed.
const OFF: u16 = 0;
const ON: u16 = 1;
const FAILED: u16 = 2;

/// The cards, numbered as in Stoneship: the arrival, the generator, the battery, the
/// pump, the tunnel before a side door, beyond it, the compass rose's tunnel and the
/// compass rose, the ship's cabin and the book on its table.
const ARRIVAL: u16 = 2029;
const GENERATOR: u16 = 2161;
const BATTERY: u16 = 2160;
const PUMP_CARD: u16 = 2185;
const TUNNEL: u16 = 2289;
const BEYOND: u16 = 2263;
const ROSE_TUNNEL: u16 = 2113;
const ROSE: u16 = 2111;
const CABIN: u16 = 2081;
const BOOK: u16 = 2080;

/// The compass rose's buttons, the right one, and its way back out.
const BUTTONS: u32 = 32;
const RIGHT_BUTTON: u32 = 19;
/// The generator's handle, a side door's button, the pump's button and the way to the
/// book in the cabin.
const HANDLE_HOTSPOT: u32 = 0;
const SIDE_DOOR_BUTTON: u32 = 0;
const PUMP_BUTTON: u32 = 0;
const TO_BOOK: u32 = 0;

/// The images: the card, and one for each value an image list shows.
const CARD_IMAGE: u16 = 101;
const FIRST_PART: u16 = 3000;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// A compass rose button: as the `n`th of a grid of small buttons.
fn rose_rect(n: u32) -> [i16; 4] {
    let (col, row) = (i16::try_from(n % 8).unwrap(), i16::try_from(n / 8).unwrap());
    [40 + 60 * col, 40 + 60 * row, 80 + 60 * col, 80 + 60 * row]
}

/// A control with the handlers (kind 11).
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ]
}

/// An image list on `variable` of `count` parts, each a picture of its own.
fn parts(variable: u16, first: u16, count: u16) -> Vec<u16> {
    (first..first + count)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some([0, 0, 20, 10]))
        })
        .words()
}

/// The stack, read as Stoneship:
///
/// - 2029, the arrival: to the generator, the pump, the tunnel and the cabin.
/// - 2161, the generator: its handle (handlers 108 to 110); to the battery, and back.
/// - 2160, the battery: its light (var 31); `INIT` 202 and 204; back.
/// - 2185, the pump: the brothers' tunnels' button (side doors shut, then var 1
///   stepped); back.
/// - 2289, a tunnel: the side door, a switch on its picture (var 33): nothing while
///   dark, the door's movie (handler 120) and var 15 set while lit, through while open;
///   the door drawn (var 15); `INIT` 205; back.
/// - 2263, beyond the side door: on to the compass rose's tunnel, and back.
/// - 2113, the compass rose's tunnel: its light (var 30); a zoom to the compass rose;
///   back.
/// - 2111, the compass rose: its 32 buttons, each a switch on the power with handler
///   116 while it is on, the 20th the right one; its light (var 30); a zoom back out.
/// - 2081, the ship's cabin: the way to the book, a switch on the chamber's light,
///   going ahead (opcode 22) while lit; back.
/// - 2080, the book on the table: its link, enabled once it is raised (var 20); its
///   raising; back to the cabin.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for id in FIRST_PART..FIRST_PART + 12 {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 10, &[shade; 3 * 20 * 10]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(CARD_IMAGE)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let back = [0, 0, 60, 332];
    let entry = |handlers: &[u16], args: &[u16]| {
        handlers
            .iter()
            .fold(ld_testkit::CardScriptBuilder::new(), |b, &h| {
                b.entry(0, h, 0, args, None)
            })
            .build()
    };
    card(
        ARRIVAL,
        HotspotListBuilder::new()
            .go_to(0, rect(1), GENERATOR)
            .go_to(0, rect(2), PUMP_CARD)
            .go_to(0, rect(3), TUNNEL)
            .go_to(0, rect(4), CABIN),
        None,
    );
    card(
        GENERATOR,
        HotspotListBuilder::new()
            .hotspot(11, ENABLED, rect(0), 0, &control(HANDLE))
            .go_to(0, rect(1), BATTERY)
            .go_to(1, back, ARRIVAL),
        None,
    );
    card(
        BATTERY,
        HotspotListBuilder::new()
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(0),
                0,
                &parts(BATTERY_LIGHT, FIRST_PART, 2),
            )
            .go_to(1, back, GENERATOR),
        Some(entry(&GAUGE_INIT, &[])),
    );
    let pump_button = SwitchPayload::new(TUNNELS_BUTTON)
        .sub(
            5,
            &script(&[
                (SET_VARIABLE, SIDE_DOOR, &[0]),
                (TOGGLE, TUNNELS_BUTTON, &[]),
            ]),
        )
        .sub(
            5,
            &script(&[
                (SET_VARIABLE, SIDE_DOOR, &[0]),
                (TOGGLE, TUNNELS_BUTTON, &[]),
            ]),
        )
        .words();
    card(
        PUMP_CARD,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), 0, &pump_button)
            .go_to(1, back, ARRIVAL),
        None,
    );
    let side_door = SwitchPayload::new(SIDE_DOOR_PICTURE)
        .sub(5, &script(&[]))
        .sub(
            5,
            &script(&[(SIDE_DOOR_MOVIE, 0, &[1]), (SET_VARIABLE, SIDE_DOOR, &[1])]),
        )
        .sub(5, &script(&[(6, 0, &[])]))
        .words();
    card(
        TUNNEL,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), BEYOND, &side_door)
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(1),
                0,
                &parts(SIDE_DOOR, FIRST_PART + 2, 2),
            )
            .go_to(1, back, ARRIVAL),
        Some(entry(&[ALARM_INIT], &[0, 4289])),
    );
    card(
        BEYOND,
        HotspotListBuilder::new()
            .go_to(0, rect(1), ROSE_TUNNEL)
            .go_to(1, back, TUNNEL),
        None,
    );
    card(
        ROSE_TUNNEL,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(1),
                ROSE,
                &script(&[(ZOOM_IN, 0, &[ROSE, 6])]),
            )
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(2),
                0,
                &parts(TUNNEL_LIGHT, FIRST_PART + 4, 3),
            )
            .go_to(1, back, BEYOND),
        None,
    );
    let mut rose = HotspotListBuilder::new();
    for n in 0..BUTTONS {
        let right = u16::from(n == RIGHT_BUTTON);
        let button = SwitchPayload::new(POWER)
            .sub(5, &script(&[]))
            .sub(5, &script(&[(COMPASS_BUTTON, 0, &[right])]))
            .sub(5, &script(&[]))
            .words();
        rose = rose.hotspot(7, ENABLED, rose_rect(n), 0, &button);
    }
    card(
        ROSE,
        rose.hotspot(
            8,
            DRAWS_IMAGES,
            [500, 300, 540, 330],
            0,
            &parts(TUNNEL_LIGHT, FIRST_PART + 7, 3),
        )
        .hotspot(
            5,
            ENABLED,
            [0, 300, 60, 332],
            0,
            &script(&[(ZOOM_OUT, 0, &[5])]),
        ),
        Some(entry(&[ALARM_INIT], &[0, 4111])),
    );
    let to_book = SwitchPayload::new(LIGHT)
        .sub(5, &script(&[]))
        .sub(5, &script(&[(GO_AHEAD, 0, &[])]))
        .words();
    card(
        CABIN,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(2), BOOK, &to_book)
            .go_to(1, back, ARRIVAL),
        None,
    );
    card(
        BOOK,
        HotspotListBuilder::new()
            .hotspot(5, 0, rect(3), ARRIVAL, &script(&[(6, 0, &[])]))
            .hotspot(5, ENABLED, rect(2), 0, &script(&[(TOGGLE, RAISED, &[])]))
            .go_to(1, back, CABIN),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("stone", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, ARRIVAL).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

fn variable(number: u16) -> u32 {
    AGE | u32::from(number)
}

impl Player {
    fn power(&self) -> u16 {
        self.value(variable(POWER))
    }

    /// Walks to `card` changing no state of the age.
    fn go(&mut self, card: u16) {
        let keep: Vec<u32> = self.disc.variables.iter().map(|v| v.id.0).collect();
        assert!(
            self.try_walk_keeping(scene(card), &keep),
            "{} cannot walk to {card}",
            self.scene()
        );
    }

    /// Charges the battery at the generator.
    fn charge(&mut self) {
        self.go(GENERATOR);
        self.use_hotspot(HANDLE_HOTSPOT);
        assert_eq!(self.power(), ON);
    }

    /// Goes to the compass rose through the side door, opening it if it is shut;
    /// `false` if the door does not open.
    fn try_reach_rose(&mut self) -> bool {
        self.go(TUNNEL);
        if self.value(variable(SIDE_DOOR)) == 0 && !self.try_use(SIDE_DOOR_BUTTON) {
            return false;
        }
        self.go(ROSE);
        true
    }

    /// The compass rose's buttons shown.
    fn rose_buttons(&self) -> usize {
        (0..BUTTONS).filter(|&n| self.shows(n)).count()
    }
}

#[test]
fn the_compass_rose_works_only_with_the_power_on() {
    let mut p = player();
    assert_eq!(p.power(), OFF);
    // Without power the side door stays shut, and the compass rose is out of reach.
    assert!(!p.try_reach_rose());
    assert!(!p.try_walk_keeping(scene(ROSE), &[variable(POWER)]));
    // The handle turns the power on, and the battery's light shows it.
    p.go(BATTERY);
    let dark = p.state.menu;
    p.charge();
    p.go(BATTERY);
    let lit = p.state.menu;
    assert_ne!(lit, dark);
    // It stays on as play goes on.
    for card in [ARRIVAL, CABIN, ARRIVAL, PUMP_CARD, GENERATOR, ARRIVAL] {
        p.go(card);
    }
    assert_eq!(p.power(), ON);
    // Now the side door opens, and the compass rose's buttons all work.
    assert!(p.try_reach_rose());
    let chamber_dark = p.state.menu;
    assert_eq!(p.rose_buttons(), 32);
    // The right button lights the ship's chamber, keeping the power on.
    p.use_hotspot(RIGHT_BUTTON);
    assert_eq!(p.scene(), scene(ROSE));
    assert_eq!((p.value(variable(LIGHT)), p.power()), (1, ON));
    assert_ne!(p.state.menu, chamber_dark);
    // The lit chamber opens the way to the book.
    p.go(CABIN);
    p.use_hotspot(TO_BOOK);
    assert_eq!(p.scene(), scene(BOOK));
    p.replays();
}

#[test]
fn a_wrong_button_makes_the_power_fail() {
    let mut p = player();
    p.charge();
    assert!(p.try_reach_rose());
    p.use_hotspot(RIGHT_BUTTON);
    p.use_hotspot(3);
    // The power fails and the chamber goes dark: no button works any more, and the way
    // to the book is shut.
    assert_eq!((p.power(), p.value(variable(LIGHT))), (FAILED, 0));
    assert_eq!(p.rose_buttons(), 0);
    p.go(CABIN);
    assert!(!p.shows(TO_BOOK));
    // Charging again brings it back.
    p.charge();
    p.go(ROSE);
    assert_eq!(p.rose_buttons(), 32);
    p.replays();
}

#[test]
fn shutting_the_side_doors_turns_a_failed_power_off() {
    let mut p = player();
    p.charge();
    assert!(p.try_reach_rose());
    p.use_hotspot(0);
    assert_eq!(p.power(), FAILED);
    p.go(PUMP_CARD);
    p.use_hotspot(PUMP_BUTTON);
    assert_eq!(p.power(), OFF);
    assert_eq!(p.value(variable(SIDE_DOOR)), 0);
    assert_eq!(p.value(variable(PUMP)), 2);
    // With the power on, the pump leaves it on.
    p.charge();
    p.go(PUMP_CARD);
    p.use_hotspot(PUMP_BUTTON);
    assert_eq!((p.power(), p.value(variable(PUMP))), (ON, 0));
    p.replays();
}

#[test]
fn the_power_is_the_age_s_and_reset_on_entering_it() {
    let p = player();
    let life = &p.disc.variable(VariableId(variable(POWER))).unwrap().life;
    assert!(
        matches!(life, Life::Local(scenes) if scenes.len() > 5),
        "{life:?}"
    );
}
