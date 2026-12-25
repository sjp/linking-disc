//! End-to-end checks of the `build` command on a synthetic disc image. The builds need
//! the pinned external tools and are skipped, with a message, where one is missing.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Output};

use ld_cache::tools::find_in_path;
use ld_source::SourceIso;
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, IsoBuilder, MohawkBuilder, ScratchDir};
use serde_json::Value;

/// The start card of Myst Island, which the build starts from.
const START: u16 = 4134;

fn linking_disc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

/// The value of `--tool` that gives `path` as the binary of the tool `name`.
fn tool_arg(name: &str, path: &Path) -> String {
    format!("{name}={}", path.display())
}

fn search_path() -> std::ffi::OsString {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    path
}

/// A fresh, empty working directory for one test, removed when the test passes.
fn work_dir(name: &str) -> ScratchDir {
    ScratchDir::new(&format!("linking-disc-build-{name}"))
}

/// Whether ffmpeg, the only tool the build runs, is installed; prints if it is not.
fn tools_installed() -> bool {
    let installed = find_in_path("ffmpeg", &search_path()).is_some();
    if !installed {
        eprintln!("skipped: ffmpeg is not installed");
    }
    installed
}

/// A full-size card picture: stripes whose phase depends on `seed`.
fn picture(seed: u8) -> Vec<u8> {
    let (width, height) = (544, 333);
    let rgb: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            let stripe = ((i % width) / 34) as u8;
            [stripe.wrapping_mul(16).wrapping_add(seed), seed, 255 - seed]
        })
        .collect();
    direct_pict(width, height, &rgb)
}

/// A disc whose `myst.dat` has three cards: the start card goes forward to the next,
/// which turns left to the third, and both of those turn right back to the start.
fn write_disc(dir: &Path) {
    let cards = [
        (START, vec![(4, [200, 100, 344, 233], START + 1)]),
        (
            START + 1,
            vec![
                (1, [0, 0, 100, 333], START + 2),
                (2, [444, 0, 544, 333], START),
            ],
        ),
        (START + 2, vec![(2, [444, 0, 544, 333], START)]),
    ];
    let mut archive = MohawkBuilder::new();
    for (n, (id, hotspots)) in cards.into_iter().enumerate() {
        let mut list = HotspotListBuilder::new();
        for (kind, rect, to) in hotspots {
            list = list.go_to(kind, rect, to);
        }
        archive = archive
            .resource(*b"PICT", id, None, &picture(40 * n as u8))
            .resource(
                *b"VIEW",
                id,
                None,
                &CardBuilder::new().image(id).references(id, 0, 0, 0).build(),
            )
            .resource(*b"RLST", id, None, &list.build());
    }
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", archive.build());
    fs::write(dir.join("disc.iso"), iso.build()).unwrap();
}

fn build(dir: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["--source", "disc.iso", "--allow-unknown-input", "build"];
    args.extend_from_slice(extra);
    linking_disc(dir, &args)
}

fn manifest(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn builds_a_disc_image_for_both_standards_and_rebuilds_it_from_the_cache() {
    if !tools_installed() {
        return;
    }
    let dir = work_dir("both");
    write_disc(&dir);

    for standard in ["pal", "ntsc"] {
        let output = build(&dir, &["--standard", standard]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(stderr.contains("3 scenes, 4 buttons, 3 stills"), "{stderr}");
        assert!(stderr.contains("3 menus in 1 titlesets"), "{stderr}");
        assert!(stderr.contains("output is unverified"), "{stderr}");

        let iso = dir.join(format!("out/linking-disc-{standard}.iso"));
        let manifest_path = dir.join(format!("out/linking-disc-{standard}.manifest.json"));
        let paths_path = dir.join(format!("out/linking-disc-{standard}.paths.txt"));
        let registers_path = dir.join(format!("out/linking-disc-{standard}.registers.json"));
        let stdout = String::from_utf8_lossy(&output.stdout);
        for path in [&iso, &manifest_path, &paths_path, &registers_path] {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(stdout.contains(&name), "{stdout}");
        }

        // The shortest key sequence from first play to each menu: the start card's
        // only button goes forward, and the second card's default button turns left.
        let paths = fs::read_to_string(&paths_path).unwrap();
        assert_eq!(
            paths,
            "titleset 1 menu 1 (scene 4134): (first play)\n\
             titleset 1 menu 2 (scene 4135): Enter\n\
             titleset 1 menu 3 (scene 4136): Enter Enter\n"
        );

        // The stateless disc keeps nothing in the registers; the native backend keeps
        // none for itself.
        let registers = manifest(&registers_path);
        assert_eq!(registers["variables"], 0);
        assert_eq!(registers["bits_available"], 192);
        assert_eq!(registers["gprms"][0]["role"], "scene");
        assert_eq!(registers["gprms"][15]["use"], "game");

        let m = manifest(&manifest_path);
        assert_eq!(m["standard"], standard);
        assert_eq!(m["stack"], Value::Null);
        assert_eq!(m["disc"]["ages"][0]["stack"], "myst");
        assert_eq!(m["disc"]["ages"][0]["scenes_reached"], 3);
        assert_eq!(m["verified"], false);
        assert_eq!(m["input"]["known"], false);
        assert_eq!(m["source_date_epoch"], 946_684_800);
        assert_eq!(m["disc"]["menus"], 3);
        let tools: Vec<&String> = m["tools"].as_object().unwrap().keys().collect();
        assert_eq!(tools, ["ffmpeg"], "the tools the build ran");
        let stages: Vec<&str> = m["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["stage"].as_str().unwrap())
            .collect();
        assert_eq!(
            stages,
            [
                "extract",
                "lower",
                "compile",
                "stills",
                "author",
                "udf-image"
            ]
        );
        let bytes = fs::read(&iso).unwrap();
        assert_eq!(m["output"]["size"], bytes.len() as u64);
        assert_eq!(
            m["output"]["sha256"],
            ld_cache::Digest::of_bytes(&bytes).to_string()
        );

        // The image is a DVD-Video disc: VIDEO_TS with the video manager's IFO.
        let mut image = SourceIso::open(&iso).unwrap();
        let mut ifo = Vec::new();
        image
            .open_file("VIDEO_TS/VIDEO_TS.IFO")
            .unwrap()
            .read_to_end(&mut ifo)
            .unwrap();
        assert_eq!(&ifo[..12], b"DVDVIDEO-VMG");

        // The second build is all cache hits and gives the same files.
        let manifest_text = fs::read_to_string(&manifest_path).unwrap();
        let output = build(&dir, &["--standard", standard]);
        assert!(output.status.success());
        assert_eq!(fs::read(&iso).unwrap(), bytes);
        assert_eq!(fs::read_to_string(&manifest_path).unwrap(), manifest_text);
        assert_eq!(fs::read_to_string(&paths_path).unwrap(), paths);
    }
    let pal = manifest(&dir.join("out/linking-disc-pal.manifest.json"));
    let ntsc = manifest(&dir.join("out/linking-disc-ntsc.manifest.json"));
    assert_ne!(pal["output"]["sha256"], ntsc["output"]["sha256"]);
}

/// The files of the disc image at `path` read through ISO 9660, by path, and the sector
/// each starts at.
fn image_files(path: &Path) -> BTreeMap<String, (u32, Vec<u8>)> {
    let mut image = SourceIso::open(path).unwrap();
    let files: Vec<_> = image.files().map(|e| (e.path.clone(), e.extent)).collect();
    files
        .into_iter()
        .map(|(path, extent)| {
            let mut bytes = Vec::new();
            image
                .open_extent(extent)
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            (path, (extent.lba, bytes))
        })
        .collect()
}

#[test]
fn a_missing_ffprobe_fails_the_build_before_any_work() {
    let Some(ffmpeg) = find_in_path("ffmpeg", &search_path()) else {
        eprintln!("skipped: ffmpeg is not installed");
        return;
    };
    let dir = work_dir("no-ffprobe");
    write_disc(&dir);
    let output = Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(&dir)
        .env("PATH", dir.path())
        .args(["--tool", &tool_arg("ffmpeg", &ffmpeg)])
        .args(["--source", "disc.iso", "--allow-unknown-input", "build"])
        .output()
        .expect("failed to run linking-disc");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("ffprobe not found in PATH"), "{stderr}");
    assert!(stderr.contains("--tool ffprobe=PATH"), "{stderr}");
    assert!(!dir.join("work").exists());
    assert!(!dir.join("out").exists());
}

#[test]
fn builds_without_genisoimage_and_writes_the_same_files_with_it_for_comparison() {
    let (Some(ffmpeg), Some(ffprobe)) = (
        find_in_path("ffmpeg", &search_path()),
        find_in_path("ffprobe", &search_path()),
    ) else {
        eprintln!("skipped: ffmpeg or ffprobe is not installed");
        return;
    };
    let dir = work_dir("image-writers");
    write_disc(&dir);
    // ffmpeg and ffprobe are given, and PATH holds no tool.
    let tools = [tool_arg("ffmpeg", &ffmpeg), tool_arg("ffprobe", &ffprobe)];
    let build_with_given_tools = |extra: &[&str]| {
        let mut args = vec!["--source", "disc.iso", "--allow-unknown-input", "build"];
        args.extend_from_slice(extra);
        Command::new(env!("CARGO_BIN_EXE_linking-disc"))
            .current_dir(&dir)
            .env("PATH", dir.path())
            .args(["--tool", &tools[0], "--tool", &tools[1]])
            .args(&args)
            .output()
            .expect("failed to run linking-disc")
    };

    let output = build_with_given_tools(&[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let native = manifest(&dir.join("out/linking-disc-pal.manifest.json"));
    let tools: Vec<&String> = native["tools"].as_object().unwrap().keys().collect();
    assert_eq!(tools, ["ffmpeg"]);

    // Writing with genisoimage needs it.
    let output = build_with_given_tools(&["--image-writer", "genisoimage", "--out", "missing"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("genisoimage"), "{stderr}");
    assert!(!dir.join("missing").exists());

    if find_in_path("genisoimage", &search_path()).is_none() {
        eprintln!("skipped the comparison: genisoimage is not installed");
        return;
    }
    let output = build(
        &dir,
        &["--image-writer", "genisoimage", "--out", "compared"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let compared = manifest(&dir.join("compared/linking-disc-pal.manifest.json"));
    let tools: Vec<&String> = compared["tools"].as_object().unwrap().keys().collect();
    assert_eq!(tools, ["ffmpeg", "genisoimage"]);
    // The same stages up to the image, which only the writer differs in.
    let stages = |m: &Value| m["stages"].as_array().unwrap().clone();
    let (native_stages, compared_stages) = (stages(&native), stages(&compared));
    let last = native_stages.len() - 1;
    assert_eq!(native_stages[..last], compared_stages[..last]);
    assert_eq!(native_stages[last]["stage"], "udf-image");
    assert_eq!(compared_stages[last]["stage"], "genisoimage");
    assert_ne!(native["output"]["sha256"], compared["output"]["sha256"]);

    // Every file reads back the same from both images, and the VIDEO_TS files are laid
    // out alike, relative to VIDEO_TS.IFO.
    let native = image_files(&dir.join("out/linking-disc-pal.iso"));
    let compared = image_files(&dir.join("compared/linking-disc-pal.iso"));
    let names =
        |files: &BTreeMap<String, (u32, Vec<u8>)>| files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&native), names(&compared));
    assert!(names(&native).contains(&"VIDEO_TS/VTS_01_1.VOB".to_owned()));
    let layout = |files: &BTreeMap<String, (u32, Vec<u8>)>| -> Vec<(String, u32)> {
        let ifo = files["VIDEO_TS/VIDEO_TS.IFO"].0;
        files
            .iter()
            .map(|(name, (lba, _))| (name.clone(), lba - ifo))
            .collect()
    };
    assert_eq!(layout(&native), layout(&compared));
    for (name, (_, bytes)) in &native {
        assert!(
            *bytes == compared[name].1,
            "{name} differs between the images"
        );
    }
}

#[test]
fn out_names_the_output_directory() {
    if !tools_installed() {
        return;
    }
    let dir = work_dir("out");
    write_disc(&dir);
    let output = build(&dir, &["--out", "elsewhere"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.join("elsewhere/linking-disc-pal.iso").is_file());
    assert!(
        dir.join("elsewhere/linking-disc-pal.manifest.json")
            .is_file()
    );
    assert!(dir.join("elsewhere/linking-disc-pal.paths.txt").is_file());
    assert!(
        dir.join("elsewhere/linking-disc-pal.registers.json")
            .is_file()
    );
    assert!(!dir.join("out").exists());
}

#[test]
fn one_age_can_be_built_alone() {
    if !tools_installed() {
        return;
    }
    let dir = work_dir("stack");
    write_disc(&dir);
    let output = build(&dir, &["--stack", "myst"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let m = manifest(&dir.join("out/linking-disc-myst-pal.manifest.json"));
    assert_eq!(m["stack"], "myst");
    assert_eq!(m["disc"]["menus"], 3);
}

#[test]
fn only_the_ages_can_be_built() {
    let dir = work_dir("not-an-age");
    write_disc(&dir);
    let output = build(&dir, &["--stack", "intro"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("only myst, stone, mechan, selen, channel, dunny can be built"),
        "{stderr}"
    );
}

#[test]
fn unknown_standard_is_rejected() {
    let dir = work_dir("standard");
    let output = build(&dir, &["--standard", "secam"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("expected pal or ntsc"), "{stderr}");
}

#[test]
fn adjacency_overrides_are_read_from_the_overrides_directory() {
    if !tools_installed() {
        return;
    }
    let dir = work_dir("overrides");
    write_disc(&dir);
    fs::create_dir_all(dir.join("overrides/adjacency")).unwrap();
    fs::write(
        dir.join("overrides/adjacency/myst.json"),
        r#"{ "scenes": { "9999": { "default": 0 } } }"#,
    )
    .unwrap();
    let output = build(&dir, &[]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not on the disc"), "{stderr}");
}
