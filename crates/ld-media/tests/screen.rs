//! The disc's own text screens: drawn the same every time, their items inside their
//! buttons, and the buttons where a remote can reach them in both standards.

use ld_ir::VideoStandard;
use std::collections::BTreeSet;

use ld_media::{
    FrameGeometry, KeypadScreen, ListScreen, MIN_BUTTON_SIDE, SCREEN_SIZE, Screen, TextScreen,
    action_safe,
};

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

const SYMBOLS: [&str; 32] = [
    "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F", "G", "H", "J", "K", "L",
    "M", "N", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
];

fn keypad(filled: usize) -> KeypadScreen {
    KeypadScreen::new("Enter code", 6, filled, &SYMBOLS, &["Delete", "OK"])
}

#[test]
fn a_keypad_is_a_grid_of_keys_over_a_row_of_actions_and_a_row_of_dots() {
    let screen = keypad(2);
    assert_eq!(screen.render(), keypad(2).render());
    assert_eq!(Screen::from(keypad(2)).still(), screen.still());
    // Each dot filled gives another picture.
    let stills: BTreeSet<_> = (0..=6).map(|n| keypad(n).still()).collect();
    assert_eq!(stills.len(), 7);
    let rects = screen.key_rects();
    assert_eq!(rects.len(), 34);
    // Eight keys to a row, the rows one under the other, and the two actions under
    // the last, as wide together as a row.
    for (i, pair) in rects[..32].windows(2).enumerate() {
        if (i + 1) % 8 == 0 {
            assert!(pair[0].bottom < pair[1].top, "{pair:?}");
            assert!(pair[1].left < pair[0].left, "{pair:?}");
        } else {
            assert_eq!(pair[0].top, pair[1].top);
            assert!(pair[0].right < pair[1].left, "{pair:?}");
        }
    }
    let (delete, ok) = (rects[32], rects[33]);
    assert!(rects[31].bottom < delete.top);
    assert_eq!((delete.top, delete.left), (ok.top, rects[0].left));
    assert!(delete.right < ok.left);
    assert_eq!(ok.right, rects[7].right);

    // The dots: filled ones lit all over, others only round their edge.
    let image = screen.render();
    let background = *image.get_pixel(0, 0);
    let dots_top = 104;
    let lit_middle: Vec<bool> = (0..6)
        .map(|i| *image.get_pixel(320 - (6 * 32 - 16) / 2 + i * 32 + 8, dots_top + 8) != background)
        .collect();
    assert_eq!(lit_middle, [true, true, false, false, false, false]);

    // Below the heading and the dots, text only inside a key, and some in each.
    let mut lit = vec![0; rects.len()];
    for (x, y, pixel) in image.enumerate_pixels() {
        if *pixel == background || y < dots_top + 16 {
            continue;
        }
        let (x, y) = (i32::try_from(x).unwrap(), i32::try_from(y).unwrap());
        let inside = rects
            .iter()
            .position(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y));
        let i = inside.unwrap_or_else(|| panic!("text outside the keys at {x}, {y}"));
        lit[i] += 1;
    }
    assert!(lit.iter().all(|&n| n > 0), "{lit:?}");

    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let geometry = FrameGeometry::new(SCREEN_SIZE, standard).unwrap();
        let safe = action_safe(standard.frame_size());
        for rect in &rects {
            let mapped = geometry.map_rect(*rect).unwrap();
            assert_eq!(geometry.button_rect(*rect), Some(mapped));
            assert!(mapped.left >= safe.left && mapped.right <= safe.right);
            assert!(mapped.top >= safe.top && mapped.bottom <= safe.bottom);
            assert!(mapped.bottom - mapped.top >= MIN_BUTTON_SIDE);
            assert!(mapped.right - mapped.left >= MIN_BUTTON_SIDE);
        }
    }
}

#[test]
#[should_panic(expected = "too many keys")]
fn a_keypad_holds_at_most_four_rows_of_eight_keys() {
    let keys = [SYMBOLS.as_slice(), &["!"]].concat();
    KeypadScreen::new("Enter code", 6, 0, &keys, &["OK"]);
}

fn red_book(lines: &[&str]) -> ListScreen {
    ListScreen::new("Red book", lines, &["Next", "Pause menu", "Resume"])
}

#[test]
fn a_list_screen_has_its_lines_under_the_heading_and_its_actions_in_a_row_below() {
    let lines = [
        "Pages returned:",
        "Library",
        "Selenitic",
        "Mechanical",
        "Stoneship",
        "Channelwood",
    ];
    let screen = red_book(&lines);
    assert_eq!(screen.render(), red_book(&lines).render());
    assert_eq!(Screen::from(red_book(&lines)).still(), screen.still());
    assert_ne!(screen.still(), red_book(&lines[..5]).still());
    let rects = screen.action_rects();
    assert_eq!(rects.len(), 3);
    // One row, left to right, centred across the screen, each as wide as its text.
    for pair in rects.windows(2) {
        assert_eq!((pair[0].top, pair[0].bottom), (pair[1].top, pair[1].bottom));
        assert!(pair[0].right < pair[1].left, "{rects:?}");
    }
    let width = |r: &ld_ir::SourceRect| r.right - r.left;
    assert!(width(&rects[0]) < width(&rects[1]));
    let (left, right) = (rects[0].left, rects[2].right);
    assert_eq!(left, i32::try_from(SCREEN_SIZE.width).unwrap() - right);

    // The six lines: 16 font pixels of 2 screen pixels every 36 from 152, above the
    // actions, each lit; below the heading, nothing else outside the actions.
    let image = screen.render();
    let background = *image.get_pixel(0, 0);
    let line_of = |y: u32| (152..152 + 6 * 36).contains(&y).then(|| (y - 152) / 36);
    assert!(152 + 5 * 36 + 32 < u32::try_from(rects[0].top).unwrap());
    let mut lit = [0; 6];
    let mut in_actions = vec![0; rects.len()];
    for (x, y, pixel) in image.enumerate_pixels() {
        if *pixel == background || y < 72 + 16 * 3 {
            continue;
        }
        let (xi, yi) = (i32::try_from(x).unwrap(), i32::try_from(y).unwrap());
        if let Some(i) = rects
            .iter()
            .position(|r| (r.left..r.right).contains(&xi) && (r.top..r.bottom).contains(&yi))
        {
            in_actions[i] += 1;
            continue;
        }
        let line = line_of(y).unwrap_or_else(|| panic!("stray text at {x}, {y}"));
        assert!((y - 152) % 36 < 32, "between lines at {x}, {y}");
        lit[line as usize] += 1;
    }
    assert!(lit.iter().all(|&n| n > 0), "{lit:?}");
    assert!(in_actions.iter().all(|&n| n > 0), "{in_actions:?}");

    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let geometry = FrameGeometry::new(SCREEN_SIZE, standard).unwrap();
        let safe = action_safe(standard.frame_size());
        for rect in &rects {
            let mapped = geometry.map_rect(*rect).unwrap();
            assert_eq!(geometry.button_rect(*rect), Some(mapped));
            assert!(mapped.left >= safe.left && mapped.right <= safe.right);
            assert!(mapped.top >= safe.top && mapped.bottom <= safe.bottom);
            assert!(mapped.bottom - mapped.top >= MIN_BUTTON_SIDE);
        }
    }
}

#[test]
#[should_panic(expected = "too many lines")]
fn a_list_screen_holds_at_most_six_lines() {
    red_book(&["a", "b", "c", "d", "e", "f", "g"]);
}

#[test]
#[should_panic(expected = "too many actions")]
fn a_list_screen_holds_at_most_three_actions() {
    ListScreen::new("Heading", &[], &["a", "b", "c", "d"]);
}
