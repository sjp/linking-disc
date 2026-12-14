//! The dock imager on a synthetic stack shaped like Myst Island's, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: the panel's digits step up and down, stopping at 9 and at 0, and
//! turn the imager off; the play button turns the mountain and the water on and off,
//! and shows the imager again for the other recordings; the erase button lights at a
//! first press, and erases the selected recording only at a second, any other button
//! of the panel or leaving it putting the light out; and in every state play reaches,
//! every selection is set and every recording shown and played, and a recording is
//! erased only by the second press.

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
const SET_VARIABLE: u16 = 1;
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: the panel's digit buttons, the play button, the erase
// button and the one before it that stops the ticking, and the imager's card entry and
// exit.
const DIGIT: u16 = 109;
const PLAY: u16 = 117;
const ERASE: u16 = 118;
const ERASE_STOP: u16 = 199;
const IMAGER_INIT: u16 = 208;
const IMAGER_EXIT: u16 = 312;

// Catalogue numbers of Myst Island: what the dock shows over the imager, the digits'
// images, the imager's picture, the erase button lit, the selection, the imager on and
// the recordings erased.
const SHOWN: u16 = 34;
const LEFT_DIGIT: u16 = 35;
const RIGHT_DIGIT: u16 = 36;
const PICTURE: u16 = 51;
const ARMED: u32 = 310;
const SELECTION: u32 = 1108;
const ON: u32 = 1109;
const ERASED: u32 = 1110;

/// The selections of the recordings, by picture from 1 (mountain, water, Atrus, the
/// marker switches), and the bit of each in the recordings erased.
const RECORDINGS: [u16; 4] = [40, 67, 8, 47];

/// The cards, numbered as on Myst Island: the stairs down to the dock, which show the
/// imager's mountain or water; the forechamber facing the panel; the panel; the imager.
const DOCK: u16 = 4670;
const FORECHAMBER: u16 = 4705;
const PANEL: u16 = 4709;
const IMAGER: u16 = 4698;

/// The panel's hotspots: the erase button, the digits' images, the left digit down and
/// up, the right digit down and up, the way back. The imager's play button.
const ERASE_HOTSPOT: u32 = 0;
const LEFT_DOWN: u32 = 3;
const LEFT_UP: u32 = 4;
const RIGHT_DOWN: u32 = 5;
const RIGHT_UP: u32 = 6;
const PLAY_HOTSPOT: u32 = 0;

/// The images: the card, the dock with the mountain and with the water; the digits,
/// ten per digit; the erase button lit.
const CARD_IMAGE: u16 = 101;
const DOCK_IMAGES: [u16; 3] = [101, 102, 103];
const DIGIT_IMAGES: u16 = 1000;
const LIT: u16 = 1100;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 50 * n, 100, 60 + 50 * n, 200]
}

/// A button as the panel's are: an image switch on no variable, whose one branch is
/// the script, and whose image list (on var 0, not drawn) is the card's image and a
/// part of the button pressed or lit.
fn panel_button(entries: &[(u16, u16, &[u16])], pressed: u16) -> Vec<u16> {
    SwitchPayload::new(0xFFFF)
        .sub(5, &script(entries))
        .images(0)
        .image(CARD_IMAGE, None)
        .image(pressed, Some(PART))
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

/// The stack, read as Myst Island:
///
/// - 4670, the stairs: its image by var 34; to the forechamber and to the imager.
/// - 4705, the forechamber: to the panel, by a script, and to the imager.
/// - 4709, the panel: `INIT` sets var 310 to 0; the erase button (handlers 199 and
///   118); the two digits' images (vars 35 and 36); each digit down and up (handler
///   109 with the digit's variable word and −1 or 1); back to the forechamber.
/// - 4698, the imager: its image by var 34, `INIT` 208 on its picture's movie switch
///   (var 51) and `EXIT` 312; the play button (handler 117); to the forechamber and to
///   the stairs.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let mut archive = MohawkBuilder::new();
    for (n, &id) in DOCK_IMAGES.iter().enumerate() {
        let shade = 7 + 40 * u8::try_from(n).unwrap();
        let pict = direct_pict(544, 333, &[shade; 3 * 544 * 333]);
        archive = archive.resource(*b"PICT", id, None, &pict);
    }
    for id in (DIGIT_IMAGES..DIGIT_IMAGES + 20).chain([LIT]) {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16,
                    view: CardBuilder,
                    hotspots: HotspotListBuilder,
                    init: Option<Vec<u8>>,
                    exit: Option<Vec<u8>>| {
        let view = view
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
    let shown = || CardBuilder::new().conditional_image(SHOWN, &DOCK_IMAGES);
    card(
        DOCK,
        shown(),
        HotspotListBuilder::new()
            .go_to(0, rect(0), FORECHAMBER)
            .go_to(0, rect(1), IMAGER),
        None,
        None,
    );
    card(
        FORECHAMBER,
        CardBuilder::new().image(CARD_IMAGE),
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(CHANGE_CARD, 0, &[PANEL, 0])]),
            )
            .go_to(0, rect(1), IMAGER),
        None,
        None,
    );
    let erase = panel_button(
        &[(ERASE_STOP, 0, &[]), (ERASE, 0, &[1, 2, 3, 4, FORECHAMBER])],
        LIT,
    );
    let digit = |variable: u16, way: u16| panel_button(&[(DIGIT, variable, &[way])], LIT);
    card(
        PANEL,
        CardBuilder::new().image(CARD_IMAGE),
        HotspotListBuilder::new()
            .hotspot(8, ENABLED, rect(0), 0, &erase)
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(1),
                0,
                &image_switch(LEFT_DIGIT, DIGIT_IMAGES, 10),
            )
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(2),
                0,
                &image_switch(RIGHT_DIGIT, DIGIT_IMAGES + 10, 10),
            )
            .hotspot(8, ENABLED, rect(3), 0, &digit(LEFT_DIGIT, 0xFFFF))
            .hotspot(8, ENABLED, rect(4), 0, &digit(LEFT_DIGIT, 1))
            .hotspot(8, ENABLED, rect(5), 0, &digit(RIGHT_DIGIT, 0xFFFF))
            .hotspot(8, ENABLED, rect(6), 0, &digit(RIGHT_DIGIT, 1))
            .hotspot(
                5,
                ENABLED,
                rect(7),
                0,
                &script(&[(CHANGE_CARD, 0, &[FORECHAMBER, 0])]),
            ),
        Some(
            CardScriptBuilder::new()
                .entry(0, SET_VARIABLE, ARMED as u16, &[0], None)
                .build(),
        ),
        None,
    );
    card(
        IMAGER,
        shown(),
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &script(&[(PLAY, 0, &[1, 2])]))
            .go_to(0, rect(1), FORECHAMBER)
            .go_to(0, rect(2), DOCK)
            .hotspot(
                7,
                0,
                rect(3),
                0,
                &SwitchPayload::new(PICTURE)
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .sub(5, &[0])
                    .words(),
            ),
        Some(
            CardScriptBuilder::new()
                .entry(3, IMAGER_INIT, PICTURE, &[], None)
                .build(),
        ),
        Some(
            CardScriptBuilder::new()
                .entry(0, IMAGER_EXIT, 0, &[], Some(1))
                .build(),
        ),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started.
fn player() -> Player {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, DOCK).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Player::new(lowering.disc, &Limits::NATIVE)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// The picture the imager shows for a selection, by the recordings erased: 0 none, or
/// the recording's place from 1.
fn picture(selection: u16, erased: u16) -> u16 {
    RECORDINGS
        .iter()
        .position(|&s| s == selection)
        .filter(|&i| erased & (1 << i) == 0)
        .map_or(0, |i| u16::try_from(i).unwrap() + 1)
}

impl Player {
    /// The look of the scene shown: the hash of its still.
    fn still(&self) -> Option<ld_ir::MediaRef> {
        let menu = self.program.menu(self.state.menu).unwrap();
        menu.still
    }

    /// Steps the digits to `selection` on the panel.
    fn set_selection(&mut self, selection: u16) {
        assert_eq!(self.scene(), scene(PANEL));
        while self.value(SELECTION) / 10 != selection / 10 {
            let up = self.value(SELECTION) / 10 < selection / 10;
            self.use_hotspot(if up { LEFT_UP } else { LEFT_DOWN });
        }
        while self.value(SELECTION) != selection {
            let up = self.value(SELECTION) < selection;
            self.use_hotspot(if up { RIGHT_UP } else { RIGHT_DOWN });
        }
    }
}

#[test]
fn the_digits_step_and_stop_at_their_ends() {
    let mut p = player();
    p.walk_to(scene(PANEL));
    assert_eq!((p.value(SELECTION), p.value(ON)), (67, 1));
    p.use_hotspot(RIGHT_UP);
    assert_eq!((p.value(SELECTION), p.value(ON)), (68, 0));
    p.use_hotspot(LEFT_DOWN);
    assert_eq!(p.value(SELECTION), 58);
    p.set_selection(99);
    // Each digit stops at 9.
    p.use_hotspot(LEFT_UP);
    p.use_hotspot(RIGHT_UP);
    assert_eq!(p.value(SELECTION), 99);
    p.set_selection(0);
    p.use_hotspot(LEFT_DOWN);
    p.use_hotspot(RIGHT_DOWN);
    assert_eq!(p.value(SELECTION), 0);
    // Each selection has a look of its own, lit or not.
    // The panel is split, unseen, into three copies by the selection.
    assert_eq!(p.stills_of(scene(PANEL)).len(), 200);
    let copies = p.copies_of(scene(PANEL));
    assert_eq!(copies.len(), 3);
    assert!(copies.iter().all(|c| c.variants.len() + 1 < 98));
    p.replays();
}

#[test]
fn the_play_button_shows_the_recordings() {
    let mut p = player();
    // The water, on from the start, shows on the stairs and on the imager.
    p.walk_to(scene(IMAGER));
    let water = p.still();
    p.use_hotspot(PLAY_HOTSPOT);
    assert_eq!((p.scene(), p.value(ON)), (scene(IMAGER), 0));
    let off = p.still();
    assert_ne!(water, off);
    p.use_hotspot(PLAY_HOTSPOT);
    assert_eq!((p.value(ON), p.still()), (1, water));
    // The mountain, once selected, which turns the imager off.
    p.walk_to(scene(PANEL));
    p.set_selection(40);
    assert_eq!(p.value(ON), 0);
    p.walk_to(scene(IMAGER));
    assert_eq!(p.still(), off);
    p.use_hotspot(PLAY_HOTSPOT);
    assert_eq!(p.value(ON), 1);
    let mountain = p.still();
    assert!(mountain != off && mountain != water);
    p.walk_to(scene(DOCK));
    assert_eq!(p.still(), mountain);
    // Atrus, the marker switches and any other selection play as movies: the button
    // shows the imager again, changing nothing.
    for selection in [8, 47, 12] {
        p.walk_to(scene(PANEL));
        p.set_selection(selection);
        p.walk_to(scene(IMAGER));
        let before = p.state.registers;
        p.use_hotspot(PLAY_HOTSPOT);
        assert_eq!(p.scene(), scene(IMAGER));
        assert_eq!(p.state.registers.gprms, before.gprms, "{selection}");
        assert_eq!(p.still(), off);
    }
    p.replays();
}

#[test]
fn erasing_needs_a_second_press() {
    let mut p = player();
    p.walk_to(scene(PANEL));
    let unlit = p.still();
    // A first press lights the button; a digit puts the light out.
    p.use_hotspot(ERASE_HOTSPOT);
    assert_eq!((p.value(ARMED), p.value(ERASED)), (1, 0));
    assert_ne!(p.still(), unlit);
    p.use_hotspot(RIGHT_UP);
    p.use_hotspot(RIGHT_DOWN);
    assert_eq!((p.value(ARMED), p.value(ERASED)), (0, 0));
    assert_eq!(p.still(), unlit);
    // So does leaving the panel.
    p.use_hotspot(ERASE_HOTSPOT);
    p.walk_to(scene(FORECHAMBER));
    p.walk_to(scene(PANEL));
    assert_eq!(p.value(ARMED), 0);
    // A second press erases the water and turns the imager off.
    p.use_hotspot(ERASE_HOTSPOT);
    p.use_hotspot(ERASE_HOTSPOT);
    assert_eq!((p.value(ARMED), p.value(ERASED), p.value(ON)), (0, 2, 0));
    assert_eq!(p.still(), unlit);
    // It stays erased: the play button only shows the imager again.
    p.walk_to(scene(IMAGER));
    let off = p.still();
    p.use_hotspot(PLAY_HOTSPOT);
    assert_eq!((p.value(ON), p.still()), (0, off));
    // Erasing again, or a selection with no recording, changes nothing more.
    p.walk_to(scene(PANEL));
    p.use_hotspot(ERASE_HOTSPOT);
    p.use_hotspot(ERASE_HOTSPOT);
    p.set_selection(12);
    p.use_hotspot(ERASE_HOTSPOT);
    p.use_hotspot(ERASE_HOTSPOT);
    assert_eq!(p.value(ERASED), 2);
    // The others, each at its selection.
    for (bit, selection) in [(0, 40), (2, 8), (3, 47)] {
        p.set_selection(selection);
        p.use_hotspot(ERASE_HOTSPOT);
        p.use_hotspot(ERASE_HOTSPOT);
        assert_eq!(p.value(ERASED) & (1 << bit), 1 << bit, "{selection}");
    }
    assert_eq!(p.value(ERASED), 15);
    p.replays();
}

#[test]
fn every_recording_is_selected_and_played_and_erased_only_by_a_second_press() {
    let p = player();
    let vm = p.vm();
    let mut selections = BTreeSet::new();
    let mut played = BTreeSet::new();
    let mut erased = BTreeSet::new();
    for state in p.every_state() {
        let here = p.scene_in(&state);
        let selection = p.value_in(&state, SELECTION);
        let gone = p.value_in(&state, ERASED);
        if here == scene(PANEL) {
            selections.insert(selection);
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            let now = p.value_in(&next, ERASED);
            // The disc's own screens start a new game.
            if now != gone && !here.is_screen() {
                // Only the erase button's second press, on the panel, erases, and
                // only the selected recording.
                assert_eq!(here, scene(PANEL));
                assert_eq!(p.value_in(&state, ARMED), 1);
                assert_eq!(key, Key::Enter);
                let bit = RECORDINGS.iter().position(|&s| s == selection).unwrap();
                assert_eq!(now, gone | 1 << bit);
                erased.insert(bit);
            }
            if here == scene(IMAGER) && key == Key::Enter && p.scene_in(&next) == here {
                let shown = picture(selection, gone);
                let on = (p.value_in(&state, ON), p.value_in(&next, ON));
                if on.0 != on.1 {
                    assert!([1, 2].contains(&shown), "{selection} {gone}");
                }
                played.insert(shown);
            }
        }
    }
    assert_eq!(selections.len(), 100);
    assert_eq!(played, BTreeSet::from([0, 1, 2, 3, 4]));
    assert_eq!(erased.len(), 4);
}
