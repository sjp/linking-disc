//! A small synthetic disc shared by the tests.

#![allow(dead_code, reason = "each test uses a different part")]

use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, compile};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize, VideoStandard,
};

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
    SourceRect {
        left,
        top,
        right,
        bottom,
    }
}

fn button(id: u32, rect: SourceRect, to: u32, hint: ButtonHint) -> Button {
    Button {
        id: ButtonId(id),
        rect,
        action: Action::go_to(SceneId(to)),
        hint,
        when: None,
    }
}

/// The still of scene `id`.
pub fn still(id: u32) -> MediaRef {
    MediaRef {
        hash: ContentHash([id.to_le_bytes()[0]; 32]),
        kind: MediaKind::Still,
    }
}

fn scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        variants: Vec::new(),
        on_enter: Vec::new(),
        id: SceneId(id),
        still: still(id),
        buttons,
        source_size: SourceSize {
            width: 544,
            height: 333,
        },
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// Three scenes in a loop: a fork, a corridor and a turn back, starting in the
/// corridor.
pub fn three_scenes() -> Disc {
    Disc {
        variables: Vec::new(),
        scenes: vec![
            scene(
                10,
                vec![
                    button(0, rect(0, 0, 100, 333), 30, ButtonHint::Left),
                    button(2, rect(200, 100, 344, 233), 20, ButtonHint::Forward),
                    button(5, rect(444, 0, 544, 333), 20, ButtonHint::Right),
                ],
            ),
            scene(
                20,
                vec![button(1, rect(-10, -10, 600, 400), 30, ButtonHint::Forward)],
            ),
            scene(
                30,
                vec![
                    button(0, rect(0, 0, 272, 333), 10, ButtonHint::Left),
                    button(1, rect(272, 0, 544, 333), 20, ButtonHint::Use),
                ],
            ),
        ],
        entry: SceneId(20),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

/// The three scenes compiled for `standard` with at most two menus per titleset, so
/// that they need two titlesets and some buttons jump between them.
pub fn three_scene_program(standard: VideoStandard) -> CompiledDisc {
    let limits = Limits {
        menus_per_titleset: 2,
        ..Limits::DVDAUTHOR
    };
    compile(
        &three_scenes(),
        &AdjacencyOverrides::default(),
        standard,
        &limits,
    )
    .unwrap()
}

/// The pinned tool `name`, or `None` (with a message) if it is not installed. A
/// different version is used anyway, with a warning: the checks do not depend on it.
pub fn tool(name: &str) -> Option<ld_cache::ExternalTool> {
    use ld_cache::{Error, ExternalTool, ToolPin};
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
        Err(Error::ToolNotFound { .. }) => {
            eprintln!("skipped: {name} is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

/// A fresh, empty directory for one test, removed when the test passes.
pub fn scratch(name: &str) -> ld_testkit::ScratchDir {
    ld_testkit::ScratchDir::new(&format!("ld-dvd-{name}"))
}

/// A card-sized picture for scene `id`: horizontal bands whose colours depend on the
/// scene, so that every scene's still differs.
pub fn picture(id: u32) -> image::RgbImage {
    let seed = id.to_le_bytes()[0];
    image::RgbImage::from_fn(544, 333, |x, y| {
        let band = u8::try_from(y / 37).unwrap();
        let x = u8::try_from(x / 4 % 256).unwrap();
        image::Rgb([
            seed.wrapping_mul(37).wrapping_add(band * 20),
            x,
            seed.wrapping_mul(91),
        ])
    })
}

/// Encodes the still of every scene of the three-scene disc for `standard`.
pub fn encode_stills(
    cache: &ld_cache::Cache,
    ffmpeg: &ld_cache::ExternalTool,
    standard: VideoStandard,
) -> std::collections::BTreeMap<MediaRef, std::path::PathBuf> {
    three_scenes()
        .scenes
        .iter()
        .map(|s| {
            let encoded =
                ld_media::encode_still(cache, ffmpeg, &picture(s.id.0), standard).unwrap();
            (s.still, encoded.path)
        })
        .collect()
}

/// The button rectangles in the highlight information of every NAV pack of `vob`, in
/// order: for each button its start and inclusive end column and line,
/// `[x_start, x_end, y_start, y_end]`.
pub fn nav_buttons(vob: &[u8]) -> Vec<Vec<[u32; 4]>> {
    vob.chunks(2048)
        .filter(|pack| pack[38..42] == [0, 0, 1, 0xbf] && pack[44] == 0)
        .map(|pack| {
            // The PCI packet starts at byte 45; its highlight information at 0x60 in
            // it, with the number of buttons at 17 in that and the button table, 18
            // bytes per button, at 46. Each entry starts with 6 bytes: 2 bits colour,
            // 10 bits x start, 2 bits reserved, 10 bits x end, 2 bits auto action,
            // 10 bits y start, 2 bits reserved, 10 bits y end.
            let hli = &pack[45 + 0x60..];
            (0..usize::from(hli[17]))
                .map(|i| {
                    let e = &hli[46 + i * 18..];
                    let bits = |at: usize| {
                        u32::from(e[at]) << 16 | u32::from(e[at + 1]) << 8 | u32::from(e[at + 2])
                    };
                    let (x, y) = (bits(0), bits(3));
                    [(x >> 12) & 0x3ff, x & 0x3ff, (y >> 12) & 0x3ff, y & 0x3ff]
                })
                .collect()
        })
        .collect()
}

/// The button rectangles of every scene menu of titleset `titleset` (counted from 1) of
/// `program`, as [`nav_buttons`] reads them back: by button number, with inclusive ends.
pub fn menu_rects(program: &CompiledDisc, titleset: usize) -> Vec<Vec<[u32; 4]>> {
    program.titlesets[titleset - 1]
        .menus
        .iter()
        .map(|menu| {
            let mut rects: Vec<_> = menu.buttons.iter().map(|b| (b.number, b.rect)).collect();
            rects.sort_by_key(|&(number, _)| number);
            rects
                .into_iter()
                .map(|(_, r)| [r.left, r.right - 1, r.top, r.bottom - 1])
                .collect()
        })
        .collect()
}

/// `scenes` scenes in a ring, numbered from 1, each with a button forward to the next
/// and one back to the one before; play starts at scene 1.
pub fn ring(scenes: u32) -> Disc {
    let next = |id: u32| id % scenes + 1;
    let previous = |id: u32| (id + scenes - 2) % scenes + 1;
    Disc {
        variables: Vec::new(),
        scenes: (1..=scenes)
            .map(|id| {
                scene(
                    id,
                    vec![
                        button(0, rect(0, 0, 272, 333), previous(id), ButtonHint::Left),
                        button(1, rect(272, 0, 544, 333), next(id), ButtonHint::Forward),
                    ],
                )
            })
            .collect(),
        entry: SceneId(1),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    }
}

/// [`ring`] with a third button on each scene, down the middle, to a scene far round
/// the ring: from scene `id` to scene `id * 37 % scenes + 1`.
pub fn web(scenes: u32) -> Disc {
    let mut disc = ring(scenes);
    for scene in &mut disc.scenes {
        let far = scene.id.0 * 37 % scenes + 1;
        scene.buttons[0].rect = rect(0, 0, 181, 333);
        scene.buttons[1].rect = rect(363, 0, 544, 333);
        scene
            .buttons
            .push(button(2, rect(181, 0, 363, 333), far, ButtonHint::Use));
    }
    disc
}

/// [`ring`] compiled for `standard` under the native limits, in as few titlesets of at
/// most `menus_per_titleset` menus as it needs.
pub fn ring_program(
    scenes: u32,
    menus_per_titleset: usize,
    standard: VideoStandard,
) -> CompiledDisc {
    let limits = Limits {
        menus_per_titleset,
        ..Limits::NATIVE
    };
    compile(
        &ring(scenes),
        &AdjacencyOverrides::default(),
        standard,
        &limits,
    )
    .unwrap()
}
