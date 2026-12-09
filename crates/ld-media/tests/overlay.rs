//! Renders the highlight overlay of synthetic menus and hands it to the pinned
//! `spumux`, which must accept the control file and images, and compares the
//! subpicture spumux makes of them with the one `Overlay::subpicture` encodes. Skipped,
//! with a message, where spumux is not installed.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;

use ld_cache::{Error as CacheError, ExternalTool, ToolPin};
use ld_ir::{ButtonHint, SourceRect, SourceSize, VideoStandard};
use ld_media::{
    DecodedSpu, FrameGeometry, OutputRect, Overlay, OverlayButton, OverlayFiles, decode_spu,
    encode_spu,
};

/// The pinned tool `name`, or `None` (with a message) if it is not installed. A
/// different version is used anyway, with a warning: the checks do not depend on it.
fn tool(name: &str) -> Option<ExternalTool> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    match ExternalTool::find(ToolPin::pinned(name).unwrap(), &search_path) {
        Ok(tool) => {
            if !tool.matches() {
                eprintln!(
                    "warning: {name} is not the pinned version: {}",
                    tool.version()
                );
            }
            Some(tool)
        }
        Err(CacheError::ToolNotFound { .. }) => {
            eprintln!("skipped: {name} is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

/// A fresh, empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ld-media-overlay-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A card-sized scene with a button of every hint, laid out for `standard`. Button 1
/// (forward) covers the middle, 2 and 3 (left, right) the sides, 4 (use) lies inside
/// button 1, and 5 (other) is a small one at the bottom.
fn synthetic_menu(standard: VideoStandard) -> Overlay {
    let geometry = FrameGeometry::new(
        SourceSize {
            width: 544,
            height: 333,
        },
        standard,
    )
    .unwrap();
    let rect = |left, top, right, bottom| {
        geometry
            .map_rect(SourceRect {
                left,
                top,
                right,
                bottom,
            })
            .unwrap()
    };
    let button = |number, rect, hint, [up, down, left, right]: [u32; 4]| OverlayButton {
        number,
        rect,
        hint,
        up,
        down,
        left,
        right,
    };
    let buttons = vec![
        button(1, rect(100, 0, 444, 280), ButtonHint::Forward, [1, 4, 2, 3]),
        button(2, rect(-10, 0, 100, 333), ButtonHint::Left, [2, 2, 2, 1]),
        button(3, rect(444, 0, 600, 333), ButtonHint::Right, [3, 3, 1, 3]),
        button(4, rect(220, 120, 320, 200), ButtonHint::Use, [1, 5, 2, 3]),
        button(5, rect(250, 290, 290, 320), ButtonHint::Other, [4, 5, 2, 3]),
    ];
    Overlay::new(standard, buttons).unwrap()
}

/// A menu whose two buttons keep clear of the frame's edges: a large forward button and
/// a small left one beside it.
fn inner_menu(standard: VideoStandard) -> Overlay {
    let button = |number, rect, hint, other| OverlayButton {
        number,
        rect,
        hint,
        up: number,
        down: number,
        left: other,
        right: other,
    };
    let rect = |left, top, right, bottom| OutputRect {
        left,
        top,
        right,
        bottom,
    };
    Overlay::new(
        standard,
        vec![
            button(1, rect(240, 100, 520, 300), ButtonHint::Forward, 2),
            button(2, rect(120, 180, 200, 260), ButtonHint::Left, 1),
        ],
    )
    .unwrap()
}

/// The control file of `overlay`, with the PNGs written beside it in `dir`.
fn write_inputs(dir: &std::path::Path, overlay: &Overlay) {
    let pngs = overlay.render();
    fs::write(dir.join("image.png"), &pngs.image).unwrap();
    fs::write(dir.join("highlight.png"), &pngs.highlight).unwrap();
    fs::write(dir.join("select.png"), &pngs.select).unwrap();
    let xml = overlay.spumux_xml(OverlayFiles {
        image: "image.png",
        highlight: "highlight.png",
        select: "select.png",
    });
    fs::write(dir.join("menu.xml"), &xml).unwrap();
}

/// What spumux makes of a menu: its subpicture unit, and the palette and highlight and
/// select colours it hands dvdauthor.
struct SpumuxOutput {
    spu: Vec<u8>,
    palette: Vec<u32>,
    highlight: u32,
    select: u32,
}

/// Reads the output of `spumux --nomux`: 2048-byte packs, each a pack header (14
/// bytes) and one PES packet. The subpicture unit is the payload of the private stream
/// 1 (`0xbd`) packets of sub-stream `0x20`, one after another. The colours are in a
/// padding stream (`0xbe`) packet that starts `dvdauthor-data`, as spumux 0.7.2 writes
/// it: a version, the sub-stream and the start and end time, then tagged records, of
/// which tag 1 is the palette (a count, then Y, Cr, Cb per colour) and tag 2 the button
/// colours (a count of groups, then per group the highlight and select entries).
fn read_spumux(output: &[u8]) -> SpumuxOutput {
    const MAGIC: &[u8] = b"dvdauthor-data";
    let mut spu = Vec::new();
    let mut colours = None;
    assert_eq!(output.len() % 2048, 0);
    for pack in output.chunks(2048) {
        assert_eq!(pack[..4], [0, 0, 1, 0xba]);
        let pes = &pack[14..];
        assert_eq!(pes[..3], [0, 0, 1]);
        let end = 6 + usize::from(u16::from_be_bytes([pes[4], pes[5]]));
        match pes[3] {
            0xbd => {
                let payload = &pes[9 + usize::from(pes[8])..end];
                assert_eq!(payload[0], 0x20, "sub-stream");
                spu.extend_from_slice(&payload[1..]);
            }
            0xbe if pes[6..].starts_with(MAGIC) => {
                let data = &pes[6 + MAGIC.len()..end];
                // A zero, version 2, type 1, sub-stream 0x20, start and end times.
                assert_eq!(data[..4], [0, 2, 1, 0x20]);
                let mut at = 12;
                let (mut palette, mut buttons) = (Vec::new(), None);
                while at < data.len() {
                    let (tag, count) = (data[at], usize::from(data[at + 1]));
                    at += 2;
                    match tag {
                        1 => {
                            for c in data[at..at + 3 * count].chunks(3) {
                                palette.push(u32::from_be_bytes([0, c[0], c[1], c[2]]));
                            }
                            at += 3 * count;
                        }
                        2 => {
                            assert_eq!(count, 1, "one button group");
                            let word = |i: usize| {
                                u32::from_be_bytes(data[at + i..at + i + 4].try_into().unwrap())
                            };
                            buttons = Some((word(0), word(4)));
                            at += 8 * count;
                        }
                        _ => break,
                    }
                }
                let (highlight, select) = buttons.expect("button colours");
                colours = Some((palette, highlight, select));
            }
            _ => {}
        }
    }
    let (palette, highlight, select) = colours.expect("dvdauthor-data");
    SpumuxOutput {
        spu,
        palette,
        highlight,
        select,
    }
}

/// The indices of `spu` over the whole `width` × `height` frame, 0 outside its area.
fn frame_indices(spu: &DecodedSpu, width: u32, height: u32) -> Vec<u8> {
    let mut frame = vec![0; (width * height) as usize];
    let a = spu.area;
    for (i, &p) in spu.pixels.iter().enumerate() {
        let i = u32::try_from(i).unwrap();
        let (x, y) = (a.left + i % a.width(), a.top + i / a.width());
        frame[(y * width + x) as usize] = p;
    }
    frame
}

#[test]
fn the_subpicture_matches_spumux_but_for_the_last_column_and_line_of_each_button() {
    let Some(spumux) = tool("spumux") else {
        return;
    };
    type Menu = fn(VideoStandard) -> Overlay;
    let menus: [(&str, Menu); 2] = [("synthetic", synthetic_menu), ("inner", inner_menu)];
    for standard in VideoStandard::ALL {
        for (name, menu) in menus {
            let dir = scratch(&format!("spu-{name}-{standard}"));
            let overlay = menu(standard);
            write_inputs(&dir, &overlay);
            let output = spumux
                .command()
                .current_dir(&dir)
                .args(["-m", "dvd", "--nomux", "menu.xml"])
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(output.status.success(), "{standard} {name}");
            let theirs = read_spumux(&output.stdout);
            let ours = overlay.subpicture().unwrap();
            let decoded_theirs = decode_spu(&theirs.spu).unwrap();
            let decoded_ours = decode_spu(&ours.spu).unwrap();
            let context = format!("{standard} {name}");

            // The same palette, and the same colours in every state.
            let n = theirs.palette.len();
            assert_eq!(theirs.palette, ours.palette[..n], "{context}");
            assert!(
                ours.palette[n..]
                    .iter()
                    .all(|&c| c == ld_media::PALETTE_BLACK)
            );
            assert_eq!(theirs.highlight, ours.highlight.pci(), "{context}");
            assert_eq!(theirs.select, ours.select.pci(), "{context}");
            assert_eq!(decoded_theirs.colours, ours.normal, "{context}");
            assert_eq!(decoded_theirs.colours, decoded_ours.colours, "{context}");
            assert!(decoded_theirs.forced && decoded_ours.forced, "{context}");
            assert_eq!((decoded_theirs.stop, decoded_ours.stop), (None, None));
            eprintln!(
                "{context}: spumux area {:?}, {} bytes; ours {:?}, {} bytes",
                decoded_theirs.area,
                theirs.spu.len(),
                decoded_ours.area,
                ours.spu.len()
            );
            assert!(
                decoded_theirs.area.contains(&decoded_ours.area),
                "{context}"
            );

            // Pixel for pixel over the frame, once the pixels spumux clears are cleared:
            // those outside every button's [x0, x1) × [y0, y1).
            let frame = overlay.frame();
            let ours_frame = frame_indices(&decoded_ours, frame.width, frame.height);
            let theirs_frame = frame_indices(&decoded_theirs, frame.width, frame.height);
            let kept = |x: u32, y: u32| {
                overlay.buttons().iter().any(|b| {
                    let r = b.rect;
                    (r.left..r.right - 1).contains(&x) && (r.top..r.bottom - 1).contains(&y)
                })
            };
            let mut cleared = 0;
            let masked: Vec<u8> = ours_frame
                .iter()
                .enumerate()
                .map(|(i, &p)| {
                    let i = u32::try_from(i).unwrap();
                    if kept(i % frame.width, i / frame.width) {
                        p
                    } else {
                        cleared += usize::from(p != 0);
                        0
                    }
                })
                .collect();
            assert_eq!(theirs_frame, masked, "{context}");
            assert!(
                cleared > 0,
                "{context}: spumux clears the buttons' last lines"
            );

            // And byte for byte, given spumux's area and the pixels it clears.
            let a = decoded_theirs.area;
            let crop: Vec<u8> = (a.top..a.bottom)
                .flat_map(|y| {
                    let start = (y * frame.width) as usize;
                    masked[start + a.left as usize..start + a.right as usize].to_vec()
                })
                .collect();
            assert_eq!(
                encode_spu(&crop, a, ours.normal).unwrap(),
                theirs.spu,
                "{context}"
            );
        }
    }
}

#[test]
fn spumux_accepts_the_overlay_of_a_synthetic_menu_for_each_standard() {
    let Some(spumux) = tool("spumux") else {
        return;
    };
    for standard in VideoStandard::ALL {
        let dir = scratch(standard.name());
        let overlay = synthetic_menu(standard);
        let pngs = overlay.render();
        fs::write(dir.join("image.png"), &pngs.image).unwrap();
        fs::write(dir.join("highlight.png"), &pngs.highlight).unwrap();
        fs::write(dir.join("select.png"), &pngs.select).unwrap();
        let xml = overlay.spumux_xml(OverlayFiles {
            image: "image.png",
            highlight: "highlight.png",
            select: "select.png",
        });
        fs::write(dir.join("menu.xml"), &xml).unwrap();

        let output = spumux
            .command()
            .current_dir(&dir)
            .args(["-m", "dvd", "--nomux", "menu.xml"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{standard}: spumux: {stderr}");
        eprintln!("{standard}: {stderr}");
        // spumux warns about every odd y coordinate, and every button's inclusive last
        // line is odd; that warning is the only one allowed.
        let unexpected = stderr.lines().any(|line| {
            line.contains("ERR")
                || (line.contains("WARN")
                    && !line.starts_with("WARN: Button y coordinates are odd"))
        });
        assert!(!unexpected, "{standard}: {stderr}");
        assert!(
            !output.stdout.is_empty(),
            "{standard}: no subpicture stream"
        );
    }
}
