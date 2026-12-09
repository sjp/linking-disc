//! The one font of the disc's own screens: Terminus Bold, 8 × 16 pixels, as its
//! unmodified BDF file (`fonts/ter-u16b.bdf`, under the SIL Open Font License 1.1 in
//! `fonts/OFL.TXT`).
//!
//! A bitmap font needs no rasteriser: every pixel of a glyph is on or off, so text is
//! drawn with integer arithmetic alone and comes out the same everywhere.

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The font's BDF source.
const BDF: &str = include_str!("../fonts/ter-u16b.bdf");

/// One glyph: its bitmap, row by row from the top, and where it sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Glyph {
    /// How far the pen moves after the glyph.
    pub advance: u32,
    /// The bitmap's width and height.
    pub width: u32,
    pub height: u32,
    /// The bitmap's offset from the pen: right, and up from the baseline to its bottom.
    pub x: i32,
    pub y: i32,
    /// Each row's pixels, the leftmost in the top bit of the row's first byte.
    pub rows: Vec<Vec<u8>>,
}

impl Glyph {
    /// Whether the pixel at column `x` of row `y` of the bitmap is on.
    pub fn on(&self, x: u32, y: u32) -> bool {
        let row = &self.rows[y as usize];
        row.get((x / 8) as usize)
            .is_some_and(|byte| byte & (0x80 >> (x % 8)) != 0)
    }
}

/// A bitmap font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Font {
    /// The pixels above the baseline and below it.
    pub ascent: u32,
    pub descent: u32,
    glyphs: BTreeMap<char, Glyph>,
}

impl Font {
    /// The glyph of `c`, or of `?` if the font has none.
    pub fn glyph(&self, c: char) -> &Glyph {
        self.glyphs
            .get(&c)
            .or_else(|| self.glyphs.get(&'?'))
            .expect("the font has a question mark")
    }

    /// The width of `text` in pixels.
    pub fn width(&self, text: &str) -> u32 {
        text.chars().map(|c| self.glyph(c).advance).sum()
    }

    /// The pixel height of a line.
    pub fn line_height(&self) -> u32 {
        self.ascent + self.descent
    }
}

/// The font, read once.
pub(crate) fn terminus() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| parse(BDF).expect("the bundled font is a valid BDF file"))
}

/// Reads the glyphs of a BDF font: those with a Unicode encoding.
fn parse(bdf: &str) -> Option<Font> {
    let mut ascent = None;
    let mut descent = None;
    let mut glyphs = BTreeMap::new();
    let mut lines = bdf.lines();
    while let Some(line) = lines.next() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("FONT_ASCENT") => ascent = words.next()?.parse().ok(),
            Some("FONT_DESCENT") => descent = words.next()?.parse().ok(),
            Some("STARTCHAR") => {
                let mut code = None;
                let mut advance = 0;
                let mut bbx = (0, 0, 0, 0);
                for line in lines.by_ref() {
                    let mut words = line.split_whitespace();
                    match words.next() {
                        Some("ENCODING") => code = words.next()?.parse::<i64>().ok(),
                        Some("DWIDTH") => advance = words.next()?.parse().ok()?,
                        Some("BBX") => {
                            let mut n = || words.next()?.parse::<i32>().ok();
                            bbx = (n()?, n()?, n()?, n()?);
                        }
                        Some("BITMAP") => break,
                        _ => {}
                    }
                }
                let (width, height, x, y) = bbx;
                let mut rows = Vec::new();
                for line in lines.by_ref() {
                    if line == "ENDCHAR" {
                        break;
                    }
                    let bytes = (0..line.len() / 2)
                        .map(|i| u8::from_str_radix(line.get(2 * i..2 * i + 2)?, 16).ok())
                        .collect::<Option<Vec<u8>>>()?;
                    rows.push(bytes);
                }
                let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
                if rows.len() != height as usize {
                    return None;
                }
                let Some(c) = code
                    .and_then(|c| u32::try_from(c).ok())
                    .and_then(char::from_u32)
                else {
                    continue;
                };
                glyphs.insert(
                    c,
                    Glyph {
                        advance,
                        width,
                        height,
                        x,
                        y,
                        rows,
                    },
                );
            }
            _ => {}
        }
    }
    glyphs.get(&'?')?;
    Some(Font {
        ascent: ascent?,
        descent: descent?,
        glyphs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_has_every_printable_ascii_character_in_one_cell_size() {
        let font = terminus();
        assert_eq!((font.ascent, font.descent), (12, 4));
        for c in ' '..='~' {
            let g = font.glyph(c);
            assert_eq!((g.advance, g.width, g.height, g.x, g.y), (8, 8, 16, 0, -4));
        }
        // An `A`: rows 2 to 11 have pixels, the stem in the first column.
        let a = font.glyph('A');
        let lit: Vec<u32> = (0..16).filter(|&y| (0..8).any(|x| a.on(x, y))).collect();
        assert_eq!(lit, (2..12).collect::<Vec<_>>());
        assert!(a.on(0, 5) && !a.on(7, 2));
        assert_eq!(font.glyph('\u{e000}'), font.glyph('?'));
    }
}
