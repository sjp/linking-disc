//! The disc's own text screens: drawn the same every time, their items inside their
//! buttons, and the buttons where a remote can reach them in both standards.

use ld_ir::VideoStandard;
use ld_media::{FrameGeometry, MIN_BUTTON_SIDE, SCREEN_SIZE, TextScreen, action_safe};

fn pause() -> TextScreen {
    TextScreen::new("Paused", &["Resume", "Get save code", "Journal"])
}

#[test]
fn a_screen_is_drawn_the_same_every_time_and_named_by_its_pixels() {
    let a = pause();
    assert_eq!(a.render(), pause().render());
    assert_eq!(a.still(), pause().still());
    // The pixels alone decide the name: pinned, so that any change to the drawing
    // shows here.
    assert_eq!(
        a.still().hash.to_string(),
        "9ba9123ca363f06a4d03672ce15ea5e9d3646e6dbb30ae7fdd66d66269be5282"
    );
    let other = TextScreen::new("Paused", &["Resume", "Get save code", "Journa1"]);
    assert_ne!(other.still(), a.still());
}

#[test]
fn every_item_lies_inside_its_rectangle_and_the_rest_is_background() {
    let screen = pause();
    let image = screen.render();
    assert_eq!(
        (image.width(), image.height()),
        (SCREEN_SIZE.width, SCREEN_SIZE.height)
    );
    let background = *image.get_pixel(0, 0);
    let rects = screen.item_rects();
    assert_eq!(rects.len(), 3);
    for pair in rects.windows(2) {
        assert!(pair[0].bottom < pair[1].top, "{rects:?}");
        assert_eq!(pair[0].right - pair[0].left, pair[1].right - pair[1].left);
    }
    // Below the heading, text only inside an item's rectangle, and some in each.
    let heading_bottom = 72 + 16 * 3;
    let mut lit = vec![0; rects.len()];
    for (x, y, pixel) in image.enumerate_pixels() {
        if *pixel == background || y < heading_bottom {
            continue;
        }
        let (x, y) = (i32::try_from(x).unwrap(), i32::try_from(y).unwrap());
        let inside = rects
            .iter()
            .position(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y));
        let i = inside.unwrap_or_else(|| panic!("text outside the items at {x}, {y}"));
        lit[i] += 1;
    }
    assert!(lit.iter().all(|&n| n > 0), "{lit:?}");
}

#[test]
fn the_buttons_fit_inside_the_action_safe_area_of_both_standards() {
    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let geometry = FrameGeometry::new(SCREEN_SIZE, standard).unwrap();
        let safe = action_safe(standard.frame_size());
        for rect in pause().item_rects() {
            let mapped = geometry.map_rect(rect).unwrap();
            // Inside the action-safe area already, so the button is the rectangle.
            assert_eq!(geometry.button_rect(rect), Some(mapped));
            assert!(mapped.left >= safe.left && mapped.right <= safe.right);
            assert!(mapped.top >= safe.top && mapped.bottom <= safe.bottom);
            assert!(mapped.bottom - mapped.top >= MIN_BUTTON_SIDE);
        }
    }
}

#[test]
#[should_panic(expected = "too many items")]
fn a_screen_holds_at_most_four_items() {
    TextScreen::new("Heading", &["a", "b", "c", "d", "e"]);
}

fn symbol() -> TextScreen {
    TextScreen::with_large("Save code 2 of 6", "K", &["Next", "Pause menu", "Resume"])
}

#[test]
fn a_large_line_sits_between_the_heading_and_the_items() {
    let screen = symbol();
    assert_eq!(screen.render(), symbol().render());
    assert_ne!(
        screen.still(),
        TextScreen::with_large("Save code 2 of 6", "L", &["Next", "Pause menu", "Resume"]).still()
    );
    let image = screen.render();
    let background = *image.get_pixel(0, 0);
    let rects = screen.item_rects();
    assert_eq!(rects.len(), 3);
    // The large line: 16 font pixels of 5 screen pixels from 136, above the items, and
    // lit somewhere.
    let (top, bottom) = (136, 136 + 16 * 5);
    assert!(bottom < u32::try_from(rects[0].top).unwrap());
    let mut lit = 0;
    for (x, y, pixel) in image.enumerate_pixels() {
        if *pixel == background || y < 72 + 16 * 3 {
            continue;
        }
        let (xi, yi) = (i32::try_from(x).unwrap(), i32::try_from(y).unwrap());
        let in_item = rects
            .iter()
            .any(|r| (r.left..r.right).contains(&xi) && (r.top..r.bottom).contains(&yi));
        assert!(
            in_item || (top..bottom).contains(&y),
            "stray text at {x}, {y}"
        );
        if (top..bottom).contains(&y) {
            lit += 1;
        }
    }
    assert!(lit > 0);
    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let geometry = FrameGeometry::new(SCREEN_SIZE, standard).unwrap();
        let safe = action_safe(standard.frame_size());
        for rect in &rects {
            let mapped = geometry.map_rect(*rect).unwrap();
            assert_eq!(geometry.button_rect(*rect), Some(mapped));
            assert!(mapped.top >= safe.top && mapped.bottom <= safe.bottom);
        }
    }
}

#[test]
#[should_panic(expected = "too many items")]
fn a_screen_with_a_large_line_holds_at_most_three_items() {
    TextScreen::with_large("Heading", "K", &["a", "b", "c", "d"]);
}
