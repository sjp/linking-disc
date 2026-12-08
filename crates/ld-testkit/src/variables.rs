//! A synthetic archive whose cards name game variables in every place the data can:
//! card images, sounds and resource lists, hotspot switches and image lists, cursor
//! lists, and the entries of hotspot, `INIT` and `EXIT` scripts.
//!
//! Each place uses its own variable, so a test can tell them apart:
//!
//! | Variable | Card | Place | Branches or value |
//! |---:|---:|---|---|
//! | 1 | 100 | image (mode 1) | 2 images |
//! | 2 | 100 | conditional sound | 3 actions |
//! | 3 | 100 | resource list entry 1 (kind 3) | 2 IDs |
//! | 4 | 100 | hotspot 0, entry 0: `ToggleVariable` | |
//! | 5 | 100 | hotspot 0, entry 1: `SetVariable` | 7 |
//! | 6 | 100 | hotspot 0, entries 2–4: opcodes 2, 12 and 13 | 2 cards each |
//! | 7 | 100 | hotspot 0, entry 5: opcode 14 | |
//! | 8 | 100 | hotspot 0, entry 6: opcode 15 | |
//! | 9 | 100 | hotspot 0, entry 7: `PlaySoundForVariable` | 3 sounds |
//! | 10 | 100 | hotspot 0, entry 8: `TakePage` | |
//! | 0 | 100 | hotspot 0, entry 9: `SetVariable` | 3 |
//! | 11 | 100 | hotspot 1: switch (kind 7) | 2 branches |
//! | 12 | 100 | hotspot 1, branches 0 and 1: `SetVariable` | 1, then 2 |
//! | 13 | 100 | hotspot 2: image list of an image switch (kind 8) | 3 images |
//! | 14 | 100 | hotspot 3, branch 0 of a switch on no variable: `ToggleVariable` | |
//! | 15 | 100 | hotspot 4: image list of a drag control (kind 11) | 2 images |
//! | 16 | 100 | hotspot 5: age handler 150 | |
//! | 17 | 100 | cursor of hotspot 1 | 2 cursors |
//! | 18 | 100 | `INIT` entry 0: `SetVariable` | 1 |
//! | 19 | 100 | `EXIT` entry 0: `ToggleVariable` | |
//! | 1 | 101 | `INIT` entry 0: `SetVariable` | 1 |
//!
//! Entries that name no variable sit beside them: a `PlaySound` in hotspot 0's script,
//! a handler with variable word 0 in the `INIT` script. Card 101 is plain otherwise.

use crate::card::Sound;
use crate::hotspot::{SwitchPayload, path, script};
use crate::{CardBuilder, CardScriptBuilder, CursorListBuilder, HotspotListBuilder, MohawkBuilder};

/// The card that names a variable in every place.
pub const CARD: u16 = 100;
/// A second card, whose `INIT` script sets the variable that picks [`CARD`]'s image.
pub const OTHER_CARD: u16 = 101;
/// The variable word of switches and image lists that stands for no variable.
const NO_VARIABLE: u16 = 0xFFFF;
const RECT: [i16; 4] = [0, 0, 100, 100];

/// The bytes of the archive.
pub fn variables_archive() -> Vec<u8> {
    let view = CardBuilder::new()
        .conditional_image(1, &[200, 201])
        .conditional_sound(
            2,
            &[
                Sound::NoChange,
                Sound::Play { id: 5, volume: 0 },
                Sound::Stop,
            ],
        )
        .resource(1, 202)
        .conditional_resource(3, 1, &[203, 0xFFFF])
        .references(CARD, CARD, CARD, CARD)
        .build();
    let entries = script(&[
        (0, 4, &[]),
        (1, 5, &[7]),
        (2, 6, &[OTHER_CARD]),
        (12, 6, &[OTHER_CARD]),
        (13, 6, &[OTHER_CARD]),
        (14, 7, &[1]),
        (15, 8, &[]),
        (31, 9, &[300, 301, 302]),
        (3, 10, &[801]),
        (1, 0, &[3]),
        (24, 0, &[300]),
    ]);
    let mut movie = script(&[(1, 12, &[2])]);
    movie.extend(path("/qtw/x.mov"));
    movie.extend([0; 7]);
    let switch = SwitchPayload::new(11)
        .sub(5, &script(&[(1, 12, &[1])]))
        .sub(6, &movie)
        .words();
    let image_switch = SwitchPayload::new(NO_VARIABLE)
        .images(13)
        .image(204, None)
        .image(205, Some(RECT))
        .image(206, None)
        .words();
    let unswitched = SwitchPayload::new(NO_VARIABLE)
        .sub(5, &script(&[(0, 14, &[])]))
        .words();
    let mut drag = SwitchPayload::new(NO_VARIABLE)
        .images(15)
        .image(207, None)
        .image(208, None)
        .words();
    drag.extend([0; 10]);
    drag.extend([0, 0, 0]);
    let hotspots = HotspotListBuilder::new()
        .hotspot(5, 2, RECT, OTHER_CARD, &entries)
        .hotspot(7, 2, RECT, OTHER_CARD, &switch)
        .hotspot(8, 2, RECT, 0, &image_switch)
        .hotspot(7, 2, RECT, 0, &unswitched)
        .hotspot(11, 2, RECT, 0, &drag)
        .hotspot(5, 2, RECT, 0, &script(&[(150, 16, &[1])]))
        .build();
    let cursors = CursorListBuilder::new()
        .cursor(0, 100)
        .conditional(1, 17, &[100, 600])
        .build();
    let init = CardScriptBuilder::new()
        .entry(0, 1, 18, &[1], None)
        .entry(0, 200, 0, &[], None)
        .build();
    let exit = CardScriptBuilder::new()
        .entry(0, 0, 19, &[], Some(1))
        .build();
    let other = CardBuilder::new()
        .image(209)
        .references(0, 0, OTHER_CARD, 0)
        .build();
    let other_init = CardScriptBuilder::new().entry(0, 1, 1, &[1], None).build();
    MohawkBuilder::new()
        .resource(*b"VIEW", CARD, None, &view)
        .resource(*b"RLST", CARD, None, &hotspots)
        .resource(*b"HINT", CARD, None, &cursors)
        .resource(*b"INIT", CARD, None, &init)
        .resource(*b"EXIT", CARD, None, &exit)
        .resource(*b"VIEW", OTHER_CARD, None, &other)
        .resource(*b"INIT", OTHER_CARD, None, &other_init)
        .build()
}
