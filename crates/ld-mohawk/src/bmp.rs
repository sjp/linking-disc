//! Uncompressed (`BI_RGB`) 8-bit and 24-bit Windows BMP files.

use image::RgbImage;

use crate::picture::{ImageError, malformed, unsupported};

const FILE_HEADER_LEN: usize = 14;
const INFO_HEADER_LEN: usize = 40;

/// Decodes a complete `.bmp` file.
pub(crate) fn decode(data: &[u8]) -> Result<RgbImage, ImageError> {
    const FORMAT: &str = "BMP";
    if data.len() < FILE_HEADER_LEN + INFO_HEADER_LEN || &data[..2] != b"BM" {
        return Err(malformed(FORMAT, "no BM file header"));
    }
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());

    let pixel_offset = u32_at(10) as usize;
    let info = FILE_HEADER_LEN;
    let info_len = u32_at(info) as usize;
    if info_len < INFO_HEADER_LEN {
        return Err(unsupported(
            FORMAT,
            format!("info header of {info_len} bytes"),
        ));
    }
    let width = u32_at(info + 4) as i32;
    let height = u32_at(info + 8) as i32;
    let bits = u16_at(info + 14);
    let compression = u32_at(info + 16);
    let colours_used = u32_at(info + 32) as usize;
    if compression != 0 {
        return Err(unsupported(FORMAT, format!("compression {compression}")));
    }
    if width <= 0 || height == 0 {
        return Err(malformed(FORMAT, format!("size {width}×{height}")));
    }
    let bottom_up = height > 0;
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());

    let palette: Vec<[u8; 3]> = match bits {
        24 => Vec::new(),
        8 => {
            let count = if colours_used == 0 { 256 } else { colours_used };
            let start = info + info_len;
            let table = data
                .get(start..start + 4 * count)
                .ok_or_else(|| malformed(FORMAT, "palette runs past the end"))?;
            table
                .as_chunks::<4>()
                .0
                .iter()
                .map(|q| [q[2], q[1], q[0]])
                .collect()
        }
        _ => return Err(unsupported(FORMAT, format!("{bits} bits per pixel"))),
    };

    let row_len = (usize::from(bits) * width as usize).div_ceil(32) * 4;
    let rows = data
        .get(pixel_offset..)
        .filter(|rows| rows.len() >= row_len * height as usize)
        .ok_or_else(|| malformed(FORMAT, "pixel rows run past the end"))?;

    let mut image = RgbImage::new(width, height);
    for (i, row) in rows.chunks_exact(row_len).take(height as usize).enumerate() {
        let y = if bottom_up {
            height - 1 - i as u32
        } else {
            i as u32
        };
        for x in 0..width {
            let rgb = if bits == 24 {
                let p = &row[3 * x as usize..];
                [p[2], p[1], p[0]]
            } else {
                let index = usize::from(row[x as usize]);
                *palette.get(index).ok_or_else(|| {
                    malformed(FORMAT, format!("colour index {index} past the palette"))
                })?
            };
            image.put_pixel(x, y, image::Rgb(rgb));
        }
    }
    Ok(image)
}
