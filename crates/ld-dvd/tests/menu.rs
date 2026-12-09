//! Builds the menu VOB of a synthetic still and overlay with the pinned ffmpeg and
//! spumux. Skipped, with a message, where the tools are not installed.

mod common;

use std::fs;

use common::{picture, scratch, tool};
use ld_cache::Cache;
use ld_ir::{ButtonHint, VideoStandard};
use ld_media::{OutputRect, Overlay, OverlayButton, encode_still};

/// Program stream packs of `vob` that carry the PES stream `id`, and for private
/// stream 1 (`0xbd`) only those of sub-stream `sub`.
fn packets(vob: &[u8], id: u8, sub: Option<u8>) -> usize {
    vob.chunks(2048)
        .filter(|pack| {
            // A pack header (14 bytes, no stuffing in a DVD stream) and then a PES packet.
            let pes = &pack[14..];
            pes[..4] == [0, 0, 1, id]
                && sub.is_none_or(|sub| pes.get(9 + usize::from(pes[8])) == Some(&sub))
        })
        .count()
}

#[test]
fn a_menu_vob_holds_the_still_silence_and_the_overlay_and_builds_the_same_twice() {
    let (Some(ffmpeg), Some(spumux)) = (tool("ffmpeg"), tool("spumux")) else {
        return;
    };
    for standard in VideoStandard::ALL {
        let mut built = Vec::new();
        for run in ["a", "b"] {
            let dir = scratch(&format!("menu-{standard}-{run}"));
            let cache = Cache::new(dir.path());
            let still = encode_still(&cache, &ffmpeg, &picture(7), standard).unwrap();
            let button = |number, left, right, hint| OverlayButton {
                number,
                rect: OutputRect {
                    left,
                    top: 100,
                    right,
                    bottom: 300,
                },
                hint,
                up: number,
                down: number,
                left: 1,
                right: 2,
            };
            let overlay = Overlay::new(
                standard,
                vec![
                    button(1, 40, 300, ButtonHint::Left),
                    button(2, 300, 680, ButtonHint::Forward),
                ],
            )
            .unwrap();
            let vob = ld_dvd::menu_vob(&cache, &ffmpeg, &spumux, &still.path, &overlay).unwrap();
            let again = ld_dvd::menu_vob(&cache, &ffmpeg, &spumux, &still.path, &overlay).unwrap();
            assert_eq!(vob, again, "the second build is a cache hit");
            let still_vob = fs::read(&vob.still).unwrap();
            let menu = fs::read(&vob.menu).unwrap();
            assert_eq!(menu.len() % 2048, 0, "{standard}: whole packs");
            assert!(packets(&menu, 0xe0, None) > 0, "{standard}: video");
            assert!(packets(&menu, 0xbd, Some(0x80)) > 0, "{standard}: AC-3");
            assert!(packets(&still_vob, 0xbd, Some(0x20)) == 0, "{standard}");
            assert!(
                packets(&menu, 0xbd, Some(0x20)) > 0,
                "{standard}: subpicture"
            );
            built.push((vob.key, menu));
        }
        assert_eq!(built[0], built[1], "{standard}: two caches, the same menu");
    }
}
