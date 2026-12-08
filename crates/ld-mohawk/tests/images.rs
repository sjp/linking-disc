//! Round trips of synthetic image resources through `decode_image`.

use ld_mohawk::{ImageEncoding, ImageError, decode_image};
use ld_testkit::picture::{bmp8, bmp24, direct_pict, jpeg_pict, lz_bmp};

/// Deterministic RGB pixels: a different value in every channel of every pixel.
fn noise(width: u32, height: u32) -> Vec<u8> {
    let mut state = 0x9E37_79B9_u32;
    (0..3 * width * height)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

/// Smooth RGB pixels, which survive JPEG compression nearly unchanged.
fn gradient(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                [
                    (x * 255 / width) as u8,
                    (y * 255 / height) as u8,
                    ((x + y) * 127 / (width + height)) as u8 + 64,
                ]
            })
        })
        .collect()
}

#[test]
fn compressed_24_bit_bmps_with_every_row_padding() {
    for width in [1, 2, 3, 4, 5, 7] {
        for height in [1, 3] {
            let rgb = noise(width, height);
            let resource = lz_bmp(&bmp24(width, height, &rgb));
            assert_eq!(ImageEncoding::detect(&resource), ImageEncoding::LzBmp);
            let image = decode_image(&resource).unwrap();
            assert_eq!(image.dimensions(), (width, height));
            assert_eq!(image.into_raw(), rgb, "{width}×{height}");
        }
    }
}

#[test]
fn compressed_8_bit_bmps_with_every_row_padding() {
    let palette: Vec<[u8; 3]> = (0..=255u8).map(|i| [i, 255 - i, i / 2]).collect();
    for width in [1, 2, 3, 5, 6, 9] {
        let height = 4;
        let indices: Vec<u8> = noise(width, height)
            .into_iter()
            .take((width * height) as usize)
            .collect();
        let resource = lz_bmp(&bmp8(width, height, &palette, &indices));
        let image = decode_image(&resource).unwrap();
        assert_eq!(image.dimensions(), (width, height));
        let expected: Vec<u8> = indices
            .iter()
            .flat_map(|&i| palette[usize::from(i)])
            .collect();
        assert_eq!(image.into_raw(), expected, "width {width}");
    }
}

#[test]
fn small_palettes_are_honoured() {
    let palette = [[255, 0, 0], [0, 0, 255]];
    let resource = lz_bmp(&bmp8(3, 2, &palette, &[0, 1, 0, 1, 1, 1]));
    let image = decode_image(&resource).unwrap();
    assert_eq!(
        image.into_raw(),
        [
            255, 0, 0, 0, 0, 255, 255, 0, 0, //
            0, 0, 255, 0, 0, 255, 0, 0, 255
        ]
    );

    let resource = lz_bmp(&bmp8(1, 1, &palette, &[2]));
    assert!(matches!(
        decode_image(&resource),
        Err(ImageError::Malformed { .. })
    ));
}

#[test]
fn jpeg_picts_decode_at_their_frame_size() {
    for (width, height) in [(544, 333), (544, 332), (17, 9)] {
        let rgb = gradient(width, height);
        let resource = jpeg_pict(width, height, &rgb, 95);
        assert_eq!(ImageEncoding::detect(&resource), ImageEncoding::Pict);
        let image = decode_image(&resource).unwrap();
        assert_eq!(image.dimensions(), (width, height));
        let worst = image
            .into_raw()
            .iter()
            .zip(&rgb)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(worst <= 24, "{width}×{height}: off by {worst}");
    }
}

#[test]
fn jpeg_decoding_is_repeatable() {
    let resource = jpeg_pict(64, 48, &noise(64, 48), 80);
    assert_eq!(
        decode_image(&resource).unwrap(),
        decode_image(&resource).unwrap()
    );
}

#[test]
fn direct_colour_picts_round_trip_exactly() {
    // Widths below and above the 250 row bytes at which row sizes take two bytes.
    for (width, height) in [(2, 1), (5, 3), (63, 2), (70, 4)] {
        let mut rgb = noise(width, height);
        // Runs, so that PackBits repeats are used too.
        rgb[..3 * width as usize].fill(0x5A);
        let image = decode_image(&direct_pict(width, height, &rgb)).unwrap();
        assert_eq!(image.dimensions(), (width, height));
        assert_eq!(image.into_raw(), rgb, "{width}×{height}");
    }
}

#[test]
fn the_encoding_is_told_by_the_bytes() {
    let pict = jpeg_pict(4, 4, &gradient(4, 4), 90);
    assert_eq!(ImageEncoding::detect(&pict), ImageEncoding::Pict);

    // 512 zero bytes without the version 2 marker are not a PICT.
    let mut not_pict = pict.clone();
    not_pict[512 + 13] = 0xFE;
    assert_eq!(ImageEncoding::detect(&not_pict), ImageEncoding::LzBmp);
    let mut not_pict = pict;
    not_pict[100] = 1;
    assert_eq!(ImageEncoding::detect(&not_pict), ImageEncoding::LzBmp);

    assert_eq!(ImageEncoding::detect(&[]), ImageEncoding::LzBmp);
}

#[test]
fn truncated_resources_are_errors() {
    let pict = jpeg_pict(16, 16, &gradient(16, 16), 90);
    for len in [530, 600, pict.len() - 2] {
        let err = decode_image(&pict[..len]).unwrap_err();
        assert!(!err.is_unsupported(), "{len}: {err}");
    }

    let bmp = lz_bmp(&bmp24(3, 3, &noise(3, 3)));
    assert!(matches!(
        decode_image(&bmp[..bmp.len() - 1]),
        Err(ImageError::Lz(_))
    ));
    assert!(matches!(
        decode_image(&bmp[..2]),
        Err(ImageError::Malformed { .. })
    ));
}

#[test]
fn unknown_codecs_are_unsupported() {
    let mut pict = jpeg_pict(8, 8, &gradient(8, 8), 90);
    let at = pict
        .windows(4)
        .position(|w| w == b"jpeg")
        .expect("codec name");
    pict[at..at + 4].copy_from_slice(b"rle ");
    let err = decode_image(&pict).unwrap_err();
    assert!(err.is_unsupported(), "{err}");
}

#[test]
fn pictures_decode_at_their_native_frame_size() {
    // The frame before the extended header is at 72 dpi; a picture saved at a higher
    // resolution has a smaller one there, while its drawing uses the native frame.
    let rgb = noise(6, 4);
    let mut pict = direct_pict(6, 4, &rgb);
    pict[512 + 2..512 + 10].copy_from_slice(&[0, 0, 0, 0, 0, 3, 0, 5]);
    let image = decode_image(&pict).unwrap();
    assert_eq!(image.dimensions(), (6, 4));
    assert_eq!(image.into_raw(), rgb);
}
