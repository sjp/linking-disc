//! Compositing a still from a card image and parts of other images drawn over it, as
//! the game draws the parts of a card that depend on its state.

use image::RgbImage;
use ld_ir::SourceRect;

/// A part of an image drawn over a still.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    /// The image the part is taken from.
    pub image: &'a RgbImage,
    /// The part, in the image's pixels, top-down.
    pub source: SourceRect,
    /// Where it goes, in the still's pixels.
    pub at: SourceRect,
}

/// The still `base` with each layer drawn over it in order.
///
/// A layer copies the pixels of its source rectangle to its destination rectangle, from
/// their top-left corners, over the smaller of the two widths and of the two heights,
/// with no scaling. Pixels outside the source image or outside the still are skipped.
pub fn composite(base: &RgbImage, layers: &[Layer<'_>]) -> RgbImage {
    let mut out = base.clone();
    for layer in layers {
        let width = (layer.source.right - layer.source.left).min(layer.at.right - layer.at.left);
        let height = (layer.source.bottom - layer.source.top).min(layer.at.bottom - layer.at.top);
        for dy in 0..height.max(0) {
            for dx in 0..width.max(0) {
                let from = (layer.source.left + dx, layer.source.top + dy);
                let to = (layer.at.left + dx, layer.at.top + dy);
                if let (Some(from), Some(to)) = (inside(layer.image, from), inside(&out, to)) {
                    let pixel = *layer.image.get_pixel(from.0, from.1);
                    out.put_pixel(to.0, to.1, pixel);
                }
            }
        }
    }
    out
}

/// The point as unsigned coordinates, if it is inside the image.
fn inside(image: &RgbImage, (x, y): (i32, i32)) -> Option<(u32, u32)> {
    let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
    (x < image.width() && y < image.height()).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
        SourceRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A `width` × `height` image whose pixel (x, y) is (x, y, seed).
    fn ramp(width: u32, height: u32, seed: u8) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| Rgb([x as u8, y as u8, seed]))
    }

    #[test]
    fn no_layers_leaves_the_base() {
        let base = ramp(4, 3, 9);
        assert_eq!(composite(&base, &[]), base);
    }

    #[test]
    fn a_layer_copies_its_source_to_its_destination() {
        let base = ramp(6, 5, 0);
        let part = ramp(4, 4, 1);
        let out = composite(
            &base,
            &[Layer {
                image: &part,
                source: rect(1, 2, 3, 4),
                at: rect(3, 0, 5, 2),
            }],
        );
        for (x, y, pixel) in out.enumerate_pixels() {
            let expected = if (3..5).contains(&x) && y < 2 {
                Rgb([x as u8 - 2, y as u8 + 2, 1])
            } else {
                Rgb([x as u8, y as u8, 0])
            };
            assert_eq!(*pixel, expected, "({x}, {y})");
        }
    }

    #[test]
    fn the_smaller_size_wins_and_edges_clip() {
        let base = ramp(4, 4, 0);
        let part = ramp(3, 3, 1);
        let out = composite(
            &base,
            &[
                // Source 3 × 3, destination 1 × 2: one column of two pixels.
                Layer {
                    image: &part,
                    source: rect(0, 0, 3, 3),
                    at: rect(0, 0, 1, 2),
                },
                // Hangs off the bottom right of the still and of the source.
                Layer {
                    image: &part,
                    source: rect(2, 2, 5, 5),
                    at: rect(3, 3, 6, 6),
                },
            ],
        );
        assert_eq!(*out.get_pixel(0, 0), Rgb([0, 0, 1]));
        assert_eq!(*out.get_pixel(0, 1), Rgb([0, 1, 1]));
        assert_eq!(*out.get_pixel(1, 0), Rgb([1, 0, 0]));
        assert_eq!(*out.get_pixel(0, 2), Rgb([0, 2, 0]));
        assert_eq!(*out.get_pixel(3, 3), Rgb([2, 2, 1]));
        assert_eq!(*out.get_pixel(2, 3), Rgb([2, 3, 0]));
    }
}
