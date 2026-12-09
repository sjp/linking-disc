//! RGB to Y'CbCr 4:2:0, BT.601, limited range, in exact integer arithmetic.
//!
//! The matrix is ITU-R BT.601's, with luma weights Kr = 0.299 and Kb = 0.114 (so
//! Kg = 0.587), applied to the 8-bit gamma-encoded R'G'B' values as they are:
//!
//! ```text
//! Y' = 16  + 219 · (0.299 R' + 0.587 G' + 0.114 B') / 255
//! Cb = 128 + 224 · (B' − Y'₀) / (1.772 · 255)         Y'₀ = 0.299 R' + 0.587 G' + 0.114 B'
//! Cr = 128 + 224 · (R' − Y'₀) / (1.402 · 255)
//! ```
//!
//! Each value is computed as an exact fraction of integers and rounded once, to the
//! nearest integer with halves rounded up. Nothing uses floating point, so the result is
//! the same on every CPU. The output stays within the limited ("TV") range by
//! construction: Y' in 16..=235, Cb and Cr in 16..=240.
//!
//! Chroma is subsampled 2×2 by a **box filter**: each Cb and Cr sample is the value of
//! the mean of the four R'G'B' pixels it covers (the matrix is linear, so this is the
//! mean of their four chroma values), rounded once. The picture is a still shown as a
//! progressive frame, so the four pixels come from two adjacent lines of the frame.

use image::RgbImage;

/// A picture in planar Y'CbCr 4:2:0 (`yuv420p`): a full-size luma plane, then the Cb
/// and Cr planes at half the width and height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yuv420 {
    width: u32,
    height: u32,
    y: Vec<u8>,
    cb: Vec<u8>,
    cr: Vec<u8>,
}

/// An RGB picture whose width or height is odd, which 4:2:0 cannot hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a {width}×{height} picture cannot be subsampled 2×2: both sides must be even")]
pub struct OddSize {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

impl Yuv420 {
    /// Converts `rgb`, whose width and height must be even.
    pub fn from_rgb(rgb: &RgbImage) -> Result<Self, OddSize> {
        let (width, height) = rgb.dimensions();
        if width % 2 != 0 || height % 2 != 0 {
            return Err(OddSize { width, height });
        }
        let y = rgb.pixels().map(|p| luma(p.0)).collect();
        let (cw, ch) = (width / 2, height / 2);
        let chroma_len = (cw as usize) * (ch as usize);
        let mut cb = Vec::with_capacity(chroma_len);
        let mut cr = Vec::with_capacity(chroma_len);
        for cy in 0..ch {
            for cx in 0..cw {
                let mut sum = [0u32; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = rgb.get_pixel(2 * cx + dx, 2 * cy + dy).0;
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += u32::from(v);
                    }
                }
                cb.push(blue_difference(sum, 4));
                cr.push(red_difference(sum, 4));
            }
        }
        Ok(Yuv420 {
            width,
            height,
            y,
            cb,
            cr,
        })
    }

    /// The width of the luma plane.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// The height of the luma plane.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// The luma plane, row by row.
    pub fn y(&self) -> &[u8] {
        &self.y
    }

    /// The Cb plane, row by row.
    pub fn cb(&self) -> &[u8] {
        &self.cb
    }

    /// The Cr plane, row by row.
    pub fn cr(&self) -> &[u8] {
        &self.cr
    }

    /// The three planes one after the other, as ffmpeg's `rawvideo` reads `yuv420p`.
    pub fn to_bytes(&self) -> Vec<u8> {
        [self.y.as_slice(), &self.cb, &self.cr].concat()
    }
}

/// Y', Cb and Cr of one pixel.
pub(crate) fn ycbcr(rgb: [u8; 3]) -> [u8; 3] {
    let sum = rgb.map(u32::from);
    [luma(rgb), blue_difference(sum, 1), red_difference(sum, 1)]
}

/// `num / den` rounded to the nearest integer, halves up. `den` is positive.
fn round_div(num: i64, den: i64) -> i64 {
    (2 * num + den).div_euclid(2 * den)
}

fn to_u8(v: i64) -> u8 {
    u8::try_from(v).expect("limited-range values fit a byte")
}

/// Y' of one pixel.
fn luma(rgb: [u8; 3]) -> u8 {
    let [r, g, b] = rgb.map(i64::from);
    // 16 + 219 * (299 R + 587 G + 114 B) / (1000 * 255)
    to_u8(16 + round_div(219 * (299 * r + 587 * g + 114 * b), 255_000))
}

/// Cb of the mean of `n` pixels whose R'G'B' values sum to `rgb`.
fn blue_difference(rgb: [u32; 3], n: i64) -> u8 {
    let [r, g, b] = rgb.map(i64::from);
    // B' - Y'0 = (886 B - 299 R - 587 G) / 1000; divided by 1.772 = 1772 / 1000.
    to_u8(128 + round_div(224 * (886 * b - 299 * r - 587 * g), 1772 * 255 * n))
}

/// Cr of the mean of `n` pixels whose R'G'B' values sum to `rgb`.
fn red_difference(rgb: [u32; 3], n: i64) -> u8 {
    let [r, g, b] = rgb.map(i64::from);
    // R' - Y'0 = (701 R - 587 G - 114 B) / 1000; divided by 1.402 = 1402 / 1000.
    to_u8(128 + round_div(224 * (701 * r - 587 * g - 114 * b), 1402 * 255 * n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn reference_colours() {
        // The 75 %/100 % colour bar values of BT.601 in 8 bits.
        assert_eq!(ycbcr([0, 0, 0]), [16, 128, 128]);
        assert_eq!(ycbcr([255, 255, 255]), [235, 128, 128]);
        assert_eq!(ycbcr([255, 0, 0]), [81, 90, 240]);
        assert_eq!(ycbcr([0, 255, 0]), [145, 54, 34]);
        assert_eq!(ycbcr([0, 0, 255]), [41, 240, 110]);
        assert_eq!(ycbcr([255, 255, 0]), [210, 16, 146]);
        assert_eq!(ycbcr([0, 255, 255]), [170, 166, 16]);
        assert_eq!(ycbcr([255, 0, 255]), [106, 202, 222]);
    }

    #[test]
    fn every_colour_stays_in_limited_range() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let [y, cb, cr] = ycbcr([r, g, b]);
                    assert!((16..=235).contains(&y), "{r},{g},{b}");
                    assert!((16..=240).contains(&cb), "{r},{g},{b}");
                    assert!((16..=240).contains(&cr), "{r},{g},{b}");
                }
            }
        }
    }

    #[test]
    fn greys_have_neutral_chroma() {
        for v in 0..=255 {
            let [_, cb, cr] = ycbcr([v, v, v]);
            assert_eq!((cb, cr), (128, 128), "{v}");
        }
    }

    #[test]
    fn planes_have_the_4_2_0_layout() {
        // Left half red, right half blue; the bottom row of the top-right block is
        // white, so that block's chroma is the mean of two blues and two whites.
        let rgb = RgbImage::from_fn(4, 2, |x, y| match (x, y) {
            (0 | 1, _) => Rgb([255, 0, 0]),
            (_, 0) => Rgb([0, 0, 255]),
            _ => Rgb([255, 255, 255]),
        });
        let yuv = Yuv420::from_rgb(&rgb).unwrap();
        assert_eq!((yuv.width(), yuv.height()), (4, 2));
        assert_eq!(yuv.y(), [81, 81, 41, 41, 81, 81, 235, 235]);
        assert_eq!(yuv.cb(), [90, blue_difference([510, 510, 1020], 4)]);
        assert_eq!(yuv.cr(), [240, red_difference([510, 510, 1020], 4)]);
        // (240 + 128) / 2 and (110 + 128) / 2, rounded once from the exact means.
        assert_eq!(yuv.cb()[1], 184);
        assert_eq!(yuv.cr()[1], 119);
        assert_eq!(
            yuv.to_bytes(),
            [81, 81, 41, 41, 81, 81, 235, 235, 90, 184, 240, 119]
        );
    }

    #[test]
    fn odd_sizes_are_rejected() {
        let err = Yuv420::from_rgb(&RgbImage::new(544, 333)).unwrap_err();
        assert_eq!(
            err,
            OddSize {
                width: 544,
                height: 333
            }
        );
        assert!(Yuv420::from_rgb(&RgbImage::new(3, 2)).is_err());
    }
}
