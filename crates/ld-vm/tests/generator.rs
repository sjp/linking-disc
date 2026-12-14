//! The generator and its circuit breakers on a synthetic stack shaped like Myst
//! Island's, lowered with state, compiled and played by `ld-vm` key by key, each
//! sequence then replayed as a script from first play: a button's hotspot shows its
//! close-up, where it goes down and up, adding and taking off its weight, and the
//! generator's card shows the voltage; past the limit the breaker of the button's
//! column trips, and its lever resets it only once the voltage is back within the
//! limit; the rocket opens only with the right power; and in every state play reaches,
//! every combination of the buttons is set, and the rocket is entered exactly at the
//! combinations whose voltage is the right one, with no breaker tripped.

mod common;

use std::collections::BTreeSet;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::Key;

// Opcodes.
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: a generator button, the generator card's entry and
// exit, and a breaker lever's mouse-down, drag and mouse-up.
const BUTTON: u16 = 120;
const ROOM_INIT: u16 = 210;
const ROOM_EXIT: u16 = 307;
const LEVER: [u16; 3] = [141, 142, 143];

// Catalogue numbers of Myst Island: the rocket's power; the buttons; the voltage's
// digits, the rocket's and the two needles; the breakers tripped; the buttons down, the
// voltage and the tripped breaker.
const POWER: u16 = 44;
const BUTTONS: [u16; 10] = [52, 53, 54, 55, 56, 57, 58, 59, 60, 61];
const DIALS: [(u16, u16); 6] = [(64, 10), (65, 10), (62, 10), (63, 10), (96, 25), (97, 25)];
const BREAKERS: [u16; 2] = [93, 94];
const DOWN: u32 = 1119;
const VOLTAGE: u32 = 1131;
const TRIPPED: u32 = 1120;

/// The weight of each button, and the voltage the rocket needs, which is also the
/// most the breakers take.
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
const RIGHT: u16 = 59;

/// The cards, numbered as on Myst Island: outside the generator room; the generator;
/// the breakers nearest the generator room and nearest the rocket; the rocket's door
/// and its inside. And the close-ups of the buttons, which the lowering adds.
const OUTSIDE: u16 = 4299;
const GENERATOR: u16 = 4297;
const BREAKER_CARDS: [u16; 2] = [4417, 4424];
const DOOR: u16 = 4537;
const ROCKET: u16 = 4528;
const CLOSE_UPS: [u32; 10] = [
    42970, 42971, 42972, 42973, 42974, 42975, 42976, 42977, 42978, 42979,
];

/// The hotspots: the generator's buttons are 0 to 9 and its way out 14; a breaker's
/// lever 0; the rocket's door 1.
const WAY_OUT: u32 = 14;
const LEVER_HOTSPOT: u32 = 0;
const OPEN_DOOR: u32 = 1;

/// The images: the card; a button down; the dials' digits and needle positions.
const CARD_IMAGE: u16 = 101;
const PRESSED: u16 = 102;
const DIAL_IMAGES: u16 = 1000;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a grid across the picture.
fn rect(n: i16) -> [i16; 4] {
    let (x, y) = (n % 9, n / 9);
    [10 + 55 * x, 20 + 110 * y, 60 + 55 * x, 120 + 110 * y]
}

/// A button as the generator's are: an image switch on no variable, whose one branch
/// plays a sound and calls handler 120, and whose image list on the button's variable
/// is the card's image and the button down.
fn button(variable: u16) -> Vec<u16> {
    SwitchPayload::new(0xFFFF)
        .sub(5, &script(&[(BUTTON, 0, &[])]))
        .images(variable)
        .image(CARD_IMAGE, None)
        .image(PRESSED, Some(PART))
        .words()
}

/// An image switch on `variable` with one image per value from `first`.
fn image_switch(variable: u16, first: u16, values: u16) -> Vec<u16> {
    (first..first + values)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some(PART))
        })
        .words()
}

/// A breaker's lever: a control with the levers' handlers (kind 12), whose image list
/// is on the breaker's variable.
fn lever(variable: u16) -> Vec<u16> {
    let [down, drag, up] = LEVER;
    let mut words = vec![
        0xFFFF, 0, variable, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ];
    words.extend([0; 6]);
    words
}

/// The stack, read as Myst Island:
///
/// - 4299, outside: to the generator, the two breakers and the rocket's door.
/// - 4297, the generator: the ten buttons (handler 120), the digits of the rocket's
///   dial and the voltage's (vars 64, 65, 62, 63), the way out to 4299 (and its other
///   side), the two needles (vars 96, 97); `INIT` 210 naming the needles and `EXIT`
///   307.
/// - 4417 and 4424, the breakers: the lever (handlers 141 to 143, on var 93 or 94), back
///   outside, and the breaker drawn by its variable.
/// - 4537, the rocket's door: by the rocket's power (var 44), nothing, nothing, or into
///   the rocket; back outside.
/// - 4528, inside the rocket: back to the door.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for id in [PRESSED].into_iter().chain(DIAL_IMAGES..DIAL_IMAGES + 90) {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card =
        |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>, exit: Option<Vec<u8>>| {
            let view = CardBuilder::new()
                .image(CARD_IMAGE)
                .references(
                    id,
                    0,
                    if init.is_some() { id } else { 0 },
                    if exit.is_some() { id } else { 0 },
                )
                .build();
            archive = std::mem::take(&mut archive)
                .resource(*b"VIEW", id, None, &view)
                .resource(*b"RLST", id, None, &hotspots.build());
            if let Some(init) = init {
                archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
            }
            if let Some(exit) = exit {
                archive = std::mem::take(&mut archive).resource(*b"EXIT", id, None, &exit);
            }
        };
    card(
        OUTSIDE,
        HotspotListBuilder::new()
            .go_to(0, rect(0), GENERATOR)
            .go_to(0, rect(1), BREAKER_CARDS[0])
            .go_to(0, rect(2), BREAKER_CARDS[1])
            .go_to(0, rect(3), DOOR),
        None,
        None,
    );
    let mut generator = HotspotListBuilder::new();
    for (n, &variable) in BUTTONS.iter().enumerate() {
        let at = i16::try_from(n).unwrap();
        generator = generator.hotspot(8, ENABLED | DRAWS_IMAGES, rect(at), 0, &button(variable));
    }
    let mut first = DIAL_IMAGES;
    let mut dial = |list: HotspotListBuilder, n: usize| {
        let (variable, values) = DIALS[n];
        let at = i16::try_from(10 + n).unwrap() + if n >= 4 { 2 } else { 0 };
        let list = list.hotspot(
            8,
            DRAWS_IMAGES,
            rect(at),
            0,
            &image_switch(variable, first, values),
        );
        first += values;
        list
    };
    for n in 0..4 {
        generator = dial(generator, n);
    }
    generator = generator
        .go_to(1, rect(14), OUTSIDE)
        .go_to(2, rect(15), OUTSIDE);
    for n in 4..6 {
        generator = dial(generator, n);
    }
    card(
        GENERATOR,
        generator,
        Some(
            CardScriptBuilder::new()
                .entry(0, ROOM_INIT, 0, &[16, 17], None)
                .build(),
        ),
        Some(
            CardScriptBuilder::new()
                .entry(0, ROOM_EXIT, 0, &[], Some(1))
                .build(),
        ),
    );
    for (n, (&id, &variable)) in BREAKER_CARDS.iter().zip(&BREAKERS).enumerate() {
        let first = DIAL_IMAGES + 88 - 2 * u16::try_from(n).unwrap();
        card(
            id,
            HotspotListBuilder::new()
                .hotspot(12, ENABLED, rect(0), 0, &lever(variable))
                .go_to(3, rect(1), OUTSIDE)
                .hotspot(
                    8,
                    DRAWS_IMAGES,
                    rect(2),
                    0,
                    &image_switch(variable, first, 2),
                ),
            None,
            None,
        );
    }
    card(
        DOOR,
        HotspotListBuilder::new()
            .go_to(0, rect(0), OUTSIDE)
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &SwitchPayload::new(POWER)
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &script(&[(CHANGE_CARD, 0, &[ROCKET, 0])]))
                    .words(),
            ),
        None,
        None,
    );
    card(
        ROCKET,
        HotspotListBuilder::new().go_to(0, rect(0), DOOR),
        None,
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, OUTSIDE).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The voltage of the buttons down.
fn voltage(down: u16) -> u16 {
    (0..10)
        .filter(|i| down & (1 << i) != 0)
        .map(|i| WEIGHTS[i])
        .sum()
}

impl Player {
    /// Presses button `place` on its close-up, showing it first from the generator's
    /// card or another close-up.
    fn press_button(&mut self, place: usize) {
        let close_up = SceneId(CLOSE_UPS[place]);
        let hotspot = u32::try_from(place).unwrap();
        if self.scene() != close_up {
            self.use_hotspot(hotspot);
            assert_eq!(self.scene(), close_up);
        }
        let down = self.value(DOWN);
        self.use_hotspot(hotspot);
        assert_eq!(self.scene(), close_up);
        assert_eq!(self.value(DOWN), down ^ (1 << place));
        assert_eq!(self.value(VOLTAGE), voltage(self.value(DOWN)));
    }

    /// The rocket's door opens with the power there is.
    fn try_rocket(&mut self) -> bool {
        self.walk_to(scene(DOOR));
        self.try_use(OPEN_DOOR) && self.scene() == scene(ROCKET)
    }
}

#[test]
fn the_buttons_add_their_weights_on_their_close_ups() {
    let mut p = player();
    p.walk_to(scene(GENERATOR));
    // A button's hotspot shows its close-up without pressing it; there it goes down
    // and up.
    p.use_hotspot(3);
    assert_eq!((p.scene(), p.value(DOWN)), (SceneId(CLOSE_UPS[3]), 0));
    p.press_button(3);
    assert_eq!(p.value(VOLTAGE), WEIGHTS[3]);
    p.press_button(3);
    assert_eq!(p.value(VOLTAGE), 0);
    p.press_button(3);
    p.press_button(8);
    assert_eq!(p.value(VOLTAGE), WEIGHTS[3] + WEIGHTS[8]);
    // The way out of a close-up goes back to the generator's card.
    p.use_hotspot(WAY_OUT);
    assert_eq!(p.scene(), scene(GENERATOR));
    // The generator's card shows the dials, not the buttons: a look for each voltage,
    // and for each from 1 to the limit with a breaker tripped, the rocket's dial at 0.
    // Each close-up shows its button, up or down.
    // The card is split, unseen, into two copies by the voltage, each with fewer
    // looks than a titleset of a disc built with dvdauthor holds.
    assert_eq!(p.stills_of(scene(GENERATOR)).len(), 159);
    let copies = p.copies_of(scene(GENERATOR));
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|c| c.variants.len() + 1 < 98));
    for id in CLOSE_UPS {
        assert_eq!(p.disc.scene(SceneId(id)).unwrap().variants.len(), 1);
    }
    // The state is kept outside the room.
    p.walk_to(scene(OUTSIDE));
    p.walk_to(scene(GENERATOR));
    assert_eq!(p.value(VOLTAGE), WEIGHTS[3] + WEIGHTS[8]);
    p.replays();
}

#[test]
fn a_breaker_trips_past_the_limit_and_resets_within_it() {
    let mut p = player();
    // For each breaker: the other column's buttons, which stay within the limit, and
    // a button of the breaker's column that takes the voltage past it.
    let cases = [
        (1u16, [5usize, 6, 7, 8, 9], 0usize),
        (2, [4, 0, 1, 2, 3], 7),
    ];
    for (breaker, others, over) in cases {
        let lever_card = scene(BREAKER_CARDS[usize::from(breaker - 1)]);
        let other_card = scene(BREAKER_CARDS[usize::from(2 - breaker)]);
        p.walk_to(scene(GENERATOR));
        for place in others {
            p.press_button(place);
        }
        assert!(p.value(VOLTAGE) <= RIGHT);
        assert_eq!(p.value(TRIPPED), 0);
        p.press_button(over);
        assert!(p.value(VOLTAGE) > RIGHT);
        assert_eq!(p.value(TRIPPED), breaker);
        // Each press that leaves the voltage past the limit trips the breaker of the
        // pressed button's column, up or down.
        p.press_button(others[0]);
        assert!(p.value(VOLTAGE) > RIGHT);
        assert_eq!(p.value(TRIPPED), 3 - breaker);
        p.press_button(others[0]);
        assert_eq!(p.value(TRIPPED), 3 - breaker);
        p.press_button(over);
        p.press_button(over);
        assert_eq!(p.value(TRIPPED), breaker);
        assert!(!p.try_rocket());
        // Past the limit neither lever does anything.
        p.walk_to(lever_card);
        assert!(!p.try_use(LEVER_HOTSPOT));
        p.walk_to(other_card);
        assert!(!p.try_use(LEVER_HOTSPOT));
        // Within the limit again, the breaker stays tripped until its own lever
        // resets it.
        p.walk_to(scene(GENERATOR));
        p.press_button(over);
        assert!(p.value(VOLTAGE) <= RIGHT);
        assert_eq!(p.value(TRIPPED), breaker);
        assert!(!p.try_rocket());
        p.walk_to(other_card);
        assert!(!p.try_use(LEVER_HOTSPOT));
        p.walk_to(lever_card);
        p.use_hotspot(LEVER_HOTSPOT);
        assert_eq!(p.value(TRIPPED), 0);
        assert!(p.try_rocket() == (p.value(VOLTAGE) == RIGHT));
        // Back to no button down.
        p.walk_to(scene(GENERATOR));
        for place in others {
            p.press_button(place);
        }
        assert_eq!(p.value(DOWN), 0);
    }
    p.replays();
}

#[test]
fn the_rocket_opens_only_with_the_right_power() {
    let mut p = player();
    assert!(!p.try_rocket());
    // Some voltage, but not the right one.
    p.walk_to(scene(GENERATOR));
    p.press_button(0);
    assert!(!p.try_rocket());
    // The right voltage, from buttons found by trying every combination.
    let down = (0..1024u16).find(|&d| voltage(d) == RIGHT).unwrap();
    p.walk_to(scene(GENERATOR));
    p.press_button(0);
    for place in 0..10 {
        if down & (1 << place) != 0 {
            p.press_button(place);
        }
    }
    assert_eq!(p.value(VOLTAGE), RIGHT);
    assert!(p.try_rocket());
    p.replays();
}

#[test]
fn the_rocket_is_entered_exactly_at_the_right_voltage() {
    let p = player();
    let vm = p.vm();
    let mut combinations = BTreeSet::new();
    let mut entered = BTreeSet::new();
    let right: BTreeSet<u16> = (0..1024u16).filter(|&d| voltage(d) == RIGHT).collect();
    for state in p.every_state() {
        let down = p.value_in(&state, DOWN);
        let tripped = p.value_in(&state, TRIPPED);
        assert_eq!(p.value_in(&state, VOLTAGE), voltage(down));
        combinations.insert(down);
        if p.scene_in(&state) != scene(DOOR) {
            continue;
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) == scene(ROCKET) {
                assert!(right.contains(&down) && tripped == 0, "{down} {tripped}");
                entered.insert(down);
            }
        }
    }
    assert_eq!(combinations.len(), 1024);
    assert_eq!(entered, right);
}
