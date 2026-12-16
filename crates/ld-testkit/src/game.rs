//! A synthetic game disc: an image with the layout of the real one, holding a small
//! Myst Island and a small Stoneship made entirely in code.
//!
//! The image has every Mohawk archive the pipeline extracts, at the top of the volume,
//! and the `QTW` movie directory with two small movies ([`MOVIES`]). `MYST.DAT` has six cards with generated
//! geometric pictures, hotspot lists with plain go-to-card records, one navigation
//! script and a link to Stoneship, cursor lists and cursor hot points. It also has a
//! small puzzle on game state: a lever on one card floats the ship (the game's "ship
//! afloat" variable, kept in save codes), shown by that card's picture, and the link to
//! Stoneship works only while the ship is afloat. `STONE.DAT` has two cards: the one a
//! link to the age arrives on, which is the save codes' checkpoint, and one with a link
//! back to Myst Island's dock. The other archives each hold one small resource so that
//! they read as archives, with no cards.
//!
//! The bytes are a pure function of the code: [`game_iso`] gives the same image on
//! every machine, so the image can be identified by its hash like the real disc.

use crate::hotspot::{HotspotListBuilder, SwitchPayload, hot_point, path, script};
use crate::movie::raw_movie;
use crate::picture::{bmp24, direct_pict, lz_bmp};
use crate::{CardBuilder, CursorListBuilder, IsoBuilder, MohawkBuilder};

/// The volume identifier of the synthetic image.
pub const VOLUME_ID: &str = "LD_SYNTHETIC";

/// The first card of Myst Island, where play starts.
pub const START_CARD: u16 = 4134;

/// The number of cards in the synthetic `MYST.DAT`, all reachable from the start card.
pub const CARD_COUNT: usize = 6;

/// The card a link to Stoneship arrives on.
pub const STONESHIP_ARRIVAL: u16 = 2029;

/// The card with the lever that floats the ship, and the card whose link to Stoneship
/// works only while the ship is afloat.
pub const LEVER_CARD: u16 = START_CARD + 3;
pub const LINK_CARD: u16 = START_CARD + 5;

/// The game variable the lever toggles: the ship afloat, 0 or 1.
pub const SHIP_AFLOAT: u16 = 10;

/// The hotspot index of the lever on [`LEVER_CARD`], after the card's go-to records.
pub const LEVER_HOTSPOT: u16 = 2;

/// The width and height of a card picture.
const SIZE: (u32, u32) = (544, 333);

/// The script opcode that goes to another card, and the one that toggles a variable.
const CHANGE_CARD: u16 = 34;
const TOGGLE_VARIABLE: u16 = 0;
/// The script opcode that links to another age, by its index in the engine's table.
const CHANGE_STACK: u16 = 40;
/// The engine's indices of Stoneship and of Myst Island's dock.
const TO_STONESHIP: u16 = 1;
const TO_MYST_DOCK: u16 = 7;

/// The archives of the real disc other than `MYST.DAT` and `STONE.DAT`, by path in the
/// image.
const OTHER_ARCHIVES: [&str; 8] = [
    "CHANNEL.DAT",
    "MECHAN.DAT",
    "SELEN.DAT",
    "DUNNY.DAT",
    "CREDITS.DAT",
    "INTRO.DAT",
    "SYSTEM.DAT",
    "Help.dat",
];

/// The pattern of a card picture.
#[derive(Clone, Copy, Debug)]
enum Pattern {
    Stripes,
    Checkerboard,
    Rings,
    Diagonal,
    Grid,
    Dots,
}

impl Pattern {
    /// The RGB pixels of the pattern, tinted by `seed`.
    fn pixels(self, seed: u8) -> Vec<u8> {
        let (width, height) = SIZE;
        let mut rgb = Vec::with_capacity(3 * (width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let on = match self {
                    Pattern::Stripes => (x / 34) % 2 == 0,
                    Pattern::Checkerboard => (x / 32 + y / 32) % 2 == 0,
                    Pattern::Rings => {
                        let (dx, dy) = (x.abs_diff(width / 2), y.abs_diff(height / 2));
                        ((dx * dx + dy * dy) / 600) % 2 == 0
                    }
                    Pattern::Diagonal => ((x + y) / 24) % 2 == 0,
                    Pattern::Grid => x % 40 < 4 || y % 40 < 4,
                    Pattern::Dots => {
                        let (dx, dy) = (x % 36, y % 36);
                        dx.abs_diff(18).pow(2) + dy.abs_diff(18).pow(2) < 100
                    }
                };
                let shade = (y * 255 / height) as u8;
                if on {
                    rgb.extend([seed, 255 - shade, shade]);
                } else {
                    rgb.extend([shade / 4, seed / 2, 64]);
                }
            }
        }
        rgb
    }
}

/// One card: its pattern, whether its picture is a compressed Windows bitmap (`WDIB`)
/// rather than a `PICT`, and its go-to-card hotspots as (kind, rectangle, card).
struct Card {
    id: u16,
    pattern: Pattern,
    wdib: bool,
    hotspots: &'static [(u16, [i16; 4], u16)],
    /// A hotspot whose script goes to this card, if any.
    script_to: Option<u16>,
    /// A hotspot that links to the age of this index, if any.
    link: Option<u16>,
    /// What the card does with the ship afloat ([`SHIP_AFLOAT`]).
    ship: Ship,
}

/// A card's part in the puzzle of the ship afloat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ship {
    /// None.
    Nothing,
    /// The card's picture shows whether the ship is afloat, and a hotspot after the
    /// others toggles it.
    Lever,
    /// The card's link works only while the ship is afloat.
    LinkWhenAfloat,
}

/// Forward (kind 4), turn left (1) and turn right (2), around a ring of four cards with
/// a side path through the last two.
const CARDS: [Card; CARD_COUNT] = [
    Card {
        id: START_CARD,
        pattern: Pattern::Stripes,
        wdib: false,
        hotspots: &[
            (4, [180, 80, 364, 253], START_CARD + 1),
            (1, [0, 0, 90, 333], START_CARD + 3),
            (2, [454, 0, 544, 333], START_CARD + 2),
        ],
        script_to: None,
        link: None,
        ship: Ship::Nothing,
    },
    Card {
        id: START_CARD + 1,
        pattern: Pattern::Checkerboard,
        wdib: false,
        hotspots: &[
            (1, [0, 0, 90, 333], START_CARD),
            (2, [454, 0, 544, 333], START_CARD + 2),
        ],
        script_to: Some(START_CARD + 4),
        link: None,
        ship: Ship::Nothing,
    },
    Card {
        id: START_CARD + 2,
        pattern: Pattern::Rings,
        wdib: true,
        hotspots: &[
            (1, [0, 0, 90, 333], START_CARD + 1),
            (2, [454, 0, 544, 333], START_CARD + 3),
        ],
        script_to: None,
        link: None,
        ship: Ship::Nothing,
    },
    Card {
        id: LEVER_CARD,
        pattern: Pattern::Diagonal,
        wdib: false,
        hotspots: &[
            (1, [0, 0, 90, 333], START_CARD + 2),
            (2, [454, 0, 544, 333], START_CARD),
        ],
        script_to: None,
        link: None,
        ship: Ship::Lever,
    },
    Card {
        id: START_CARD + 4,
        pattern: Pattern::Grid,
        wdib: false,
        hotspots: &[
            (4, [200, 100, 344, 233], START_CARD + 5),
            (2, [454, 0, 544, 333], START_CARD + 1),
        ],
        script_to: None,
        link: None,
        ship: Ship::Nothing,
    },
    Card {
        id: LINK_CARD,
        pattern: Pattern::Dots,
        wdib: false,
        hotspots: &[(2, [454, 0, 544, 333], START_CARD)],
        script_to: None,
        link: Some(TO_STONESHIP),
        ship: Ship::LinkWhenAfloat,
    },
];

/// Stoneship: the arrival goes forward to a card that turns back to it and links back
/// to Myst Island's dock.
const STONESHIP: [Card; 2] = [
    Card {
        id: STONESHIP_ARRIVAL,
        pattern: Pattern::Rings,
        wdib: true,
        hotspots: &[(4, [180, 80, 364, 253], STONESHIP_ARRIVAL + 1)],
        script_to: None,
        link: None,
        ship: Ship::Nothing,
    },
    Card {
        id: STONESHIP_ARRIVAL + 1,
        pattern: Pattern::Grid,
        wdib: true,
        hotspots: &[(1, [0, 0, 90, 333], STONESHIP_ARRIVAL)],
        script_to: None,
        link: Some(TO_MYST_DOCK),
        ship: Ship::Nothing,
    },
];

/// The cards that play a movie when shown, by a movie hotspot after their other
/// hotspots: the card, the movie's path in the image, whether it loops, and its
/// number of pictures at [`MOVIE_FPS`]. The first plays once on arriving at the card
/// (2 s), the second loops as the card's look (1 s).
pub const MOVIES: [(u16, &str, bool, usize); 2] = [
    (START_CARD + 1, "QTW/SYNTH/BLINK.MOV", false, 20),
    (START_CARD + 4, "QTW/SYNTH/SPIN.MOV", true, 10),
];

/// The pictures a second of the synthetic movies.
const MOVIE_FPS: u32 = 10;

/// The size of a synthetic movie's pictures, and where they go on their card.
const MOVIE_SIZE: (u16, u16) = (64, 48);
const MOVIE_AT: (i16, i16) = (100, 60);

/// The synthetic movie of `pictures` pictures: a bar moving across a field whose
/// colour depends on `seed`.
pub fn movie(seed: u8, pictures: usize) -> Vec<u8> {
    let (width, height) = MOVIE_SIZE;
    let frames: Vec<Vec<u8>> = (0..pictures)
        .map(|n| {
            let bar = (n * usize::from(width) / pictures) as u16;
            let mut rgb = Vec::new();
            for y in 0..height {
                for x in 0..width {
                    if x.abs_diff(bar) < 6 {
                        rgb.extend([255, 255, 255]);
                    } else {
                        rgb.extend([seed, (y * 4) as u8, (x * 3) as u8]);
                    }
                }
            }
            rgb
        })
        .collect();
    raw_movie(width, height, MOVIE_FPS, &frames)
}

/// The picture of the lever's card with the ship afloat: the card's own picture ID plus
/// this.
const AFLOAT_PICTURE: u16 = 100;

/// The cursor images named by the cursor lists, with their hot points.
const CURSORS: [(u16, (u16, u16)); 3] = [(100, (7, 0)), (200, (0, 8)), (300, (15, 8))];

/// The cursor image of a hotspot of `kind`.
fn cursor(kind: u16) -> u16 {
    match kind {
        1 => 200,
        2 => 300,
        _ => 100,
    }
}

/// The bytes of the synthetic `MYST.DAT`.
pub fn myst_archive() -> Vec<u8> {
    archive(&CARDS, 20)
}

/// The bytes of the synthetic `STONE.DAT`.
pub fn stone_archive() -> Vec<u8> {
    archive(&STONESHIP, 30)
}

/// An archive of `cards`, their pictures tinted from `tint` up.
fn archive(cards: &[Card], tint: u8) -> Vec<u8> {
    let (width, height) = SIZE;
    let mut archive = MohawkBuilder::new();
    for (id, point) in CURSORS {
        archive = archive.resource(*b"CLRC", id, None, &hot_point(point.0, point.1));
    }
    for (n, card) in cards.iter().enumerate() {
        let seed = 40 * n as u8 + tint;
        let mut pictures = vec![(card.id, seed)];
        if card.ship == Ship::Lever {
            pictures.push((card.id + AFLOAT_PICTURE, seed.wrapping_add(128)));
        }
        for (id, seed) in pictures {
            let rgb = card.pattern.pixels(seed);
            archive = if card.wdib {
                archive.resource(*b"WDIB", id, None, &lz_bmp(&bmp24(width, height, &rgb)))
            } else {
                archive.resource(*b"PICT", id, None, &direct_pict(width, height, &rgb))
            };
        }
        let mut hotspots = HotspotListBuilder::new();
        let mut cursors = CursorListBuilder::new();
        for (i, &(kind, rect, to)) in card.hotspots.iter().enumerate() {
            hotspots = hotspots.go_to(kind, rect, to);
            cursors = cursors.cursor(i as u16, cursor(kind));
        }
        if let Some(to) = card.script_to {
            hotspots = hotspots.hotspot(
                5,
                2,
                [200, 100, 344, 233],
                0,
                &script(&[(CHANGE_CARD, 0, &[to, 0])]),
            );
            cursors = cursors.cursor(card.hotspots.len() as u16, cursor(4));
        }
        if let Some(age) = card.link {
            let index = card.hotspots.len() + usize::from(card.script_to.is_some());
            let link = script(&[(CHANGE_STACK, 0, &[age, card.id, 0])]);
            hotspots = if card.ship == Ship::LinkWhenAfloat {
                let switch = SwitchPayload::new(SHIP_AFLOAT)
                    .sub(5, &script(&[]))
                    .sub(5, &link)
                    .words();
                hotspots.hotspot(7, 2, [380, 120, 450, 220], 0, &switch)
            } else {
                hotspots.hotspot(5, 2, [380, 120, 450, 220], 0, &link)
            };
            cursors = cursors.cursor(index as u16, cursor(4));
        }
        if let Some(&(_, file, loops, _)) = MOVIES.iter().find(|m| m.0 == card.id) {
            // The path as the game writes it, then the place (the top less one),
            // whether it loops, and that it starts when the card is shown.
            let (left, top) = MOVIE_AT;
            let mut payload = script(&[]);
            payload.extend(path(&format!("/{}", file.to_ascii_lowercase())));
            payload.extend([
                left.cast_unsigned(),
                (top - 1).cast_unsigned(),
                u16::from(loops),
                0,
                0,
                1,
                0,
            ]);
            let (width, height) = (MOVIE_SIZE.0 as i16, MOVIE_SIZE.1 as i16);
            hotspots = hotspots.hotspot(6, 2, [left, top, left + width, top + height], 0, &payload);
        }
        let mut view = CardBuilder::new();
        if card.ship == Ship::Lever {
            let index = card.hotspots.len();
            hotspots = hotspots.hotspot(
                5,
                2,
                [200, 100, 344, 233],
                0,
                &script(&[(TOGGLE_VARIABLE, SHIP_AFLOAT, &[])]),
            );
            cursors = cursors.cursor(index as u16, cursor(4));
            view = view.conditional_image(SHIP_AFLOAT, &[card.id, card.id + AFLOAT_PICTURE]);
        } else {
            view = view.image(card.id);
        }
        let view = view.references(card.id, card.id, 0, 0).build();
        archive = archive
            .resource(*b"VIEW", card.id, None, &view)
            .resource(*b"RLST", card.id, None, &hotspots.build())
            .resource(*b"HINT", card.id, None, &cursors.build());
    }
    archive.build()
}

/// The synthetic disc image.
pub fn game_iso() -> Vec<u8> {
    let mut iso = IsoBuilder::new();
    iso.volume_id(VOLUME_ID);
    iso.add_file("MYST.DAT", myst_archive());
    iso.add_file("STONE.DAT", stone_archive());
    for (n, name) in OTHER_ARCHIVES.iter().enumerate() {
        let placeholder = MohawkBuilder::new()
            .resource(*b"RSFL", n as u16 + 1, None, &[0, 0])
            .build();
        iso.add_file(name, placeholder);
    }
    iso.add_dir("QTW");
    for (n, &(_, file, _, pictures)) in MOVIES.iter().enumerate() {
        iso.add_file(file, movie(80 * n as u8 + 60, pictures));
    }
    iso.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_is_the_same_every_time() {
        assert_eq!(game_iso(), game_iso());
    }

    #[test]
    fn every_hotspot_leads_to_a_card_of_the_stack() {
        for cards in [&CARDS[..], &STONESHIP[..]] {
            for card in cards {
                for &(_, _, to) in card.hotspots {
                    assert!(cards.iter().any(|c| c.id == to), "{} → {to}", card.id);
                }
                if let Some(to) = card.script_to {
                    assert!(cards.iter().any(|c| c.id == to), "{} → {to}", card.id);
                }
            }
        }
    }
}
