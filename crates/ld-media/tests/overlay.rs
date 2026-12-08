//! Renders the highlight overlay of a synthetic menu and hands it to the pinned
//! `spumux`, which must accept the control file and images. Skipped, with a message,
//! where spumux is not installed.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;

use ld_cache::{Error as CacheError, ExternalTool, ToolPin};
use ld_ir::{ButtonHint, SourceRect, SourceSize, VideoStandard};
use ld_media::{FrameGeometry, Overlay, OverlayButton, OverlayFiles};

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
