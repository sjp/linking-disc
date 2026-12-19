//! Authors the three-scene synthetic disc with the pinned ffmpeg, spumux and dvdauthor,
//! reads the result back with `lsdvd` and from the IFO files, checks that two builds
//! in separate work caches give the same bytes, and that the native IFO writer
//! reproduces dvdauthor's IFOs from what it reads in them; and authors the same disc
//! with the native backend, and writes that as a native disc image, which `lsdvd` reads
//! as it reads the directory. Skipped, with a message, where the tools are not
//! installed.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{
    encode_stills, menu_rects, nav_buttons, scratch, three_scene_program, three_scenes, tool,
};
use ld_cache::Cache;
use ld_cache::fs::sorted_dir_entries;
use ld_cache::tools::find_in_path;
use ld_dvd::{Backend, DiscMedia, DvdauthorBackend, DvdauthorTools, NativeBackend, ifo};
use ld_ir::VideoStandard;
use ld_udf::{ImageWriter, NativeWriter};

/// The epoch the tests author with.
const EPOCH: u64 = 1_000_000_000;

fn be16(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn be32(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

/// The program chains of the first language unit of the menu PGCI unit table that
/// starts at sector `sector` of `ifo`: for each, whether it is an entry PGC and its
/// menu type (2 title, 3 root, 0 none).
fn menu_pgcs(ifo: &[u8], sector: usize) -> Vec<(bool, u8)> {
    let table = sector * 2048;
    assert_eq!(be16(ifo, table), 1, "one language unit");
    let unit = table + be32(ifo, table + 8 + 4);
    (0..be16(ifo, unit))
        .map(|i| {
            let flags = ifo[unit + 8 + i * 8];
            (flags & 0x80 != 0, flags & 0x0f)
        })
        .collect()
}

/// Every file under `dir` with its bytes, by path relative to `dir`.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in sorted_dir_entries(dir).unwrap() {
        let name = entry.file_name().into_string().unwrap();
        files.insert(name, fs::read(entry.path()).unwrap());
    }
    files
}

#[test]
fn three_scenes_author_to_a_video_ts_that_lsdvd_reads_and_that_builds_the_same_twice() {
    let (Some(ffmpeg), Some(spumux), Some(dvdauthor)) =
        (tool("ffmpeg"), tool("spumux"), tool("dvdauthor"))
    else {
        return;
    };
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks lsdvd up like the CLI looks up tools; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    let lsdvd: Option<PathBuf> = find_in_path("lsdvd", &search_path);
    if lsdvd.is_none() {
        eprintln!("lsdvd is not installed; the VIDEO_TS is not read back with it");
    }
    let tools = DvdauthorTools {
        ffmpeg: ffmpeg.clone(),
        spumux,
        dvdauthor,
    };

    for standard in VideoStandard::ALL {
        let program = three_scene_program(standard);
        let mut built = Vec::new();
        for run in ["a", "b"] {
            let scratch = scratch(&format!("author-{standard}-{run}"));
            let cache = Cache::new(scratch.path());
            let stills = encode_stills(&cache, &ffmpeg, standard);
            let media = DiscMedia::new(&three_scenes(), stills);
            let backend = DvdauthorBackend::new(cache, tools.clone(), EPOCH);
            let video_ts = backend.author(&program, &media).unwrap();
            let again = backend.author(&program, &media).unwrap();
            assert_eq!(video_ts, again, "the second build is a cache hit");
            built.push((video_ts.key, tree(&video_ts.dir), video_ts.dir, scratch));
        }
        let (key, files, dir, _) = &built[0];
        assert_eq!(
            (key, files),
            (&built[1].0, &built[1].1),
            "{standard}: two caches, the same VIDEO_TS"
        );
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "VIDEO_TS.BUP",
                "VIDEO_TS.IFO",
                "VTS_01_0.BUP",
                "VTS_01_0.IFO",
                "VTS_01_0.VOB",
                "VTS_01_1.VOB",
                "VTS_02_0.BUP",
                "VTS_02_0.IFO",
                "VTS_02_0.VOB",
                "VTS_02_1.VOB",
            ],
            "{standard}"
        );

        // The video manager: two titlesets and two menus, the title menu and the
        // dispatcher.
        let vmg = &files["VIDEO_TS.IFO"];
        assert_eq!(&vmg[..12], b"DVDVIDEO-VMG");
        assert_eq!(be16(vmg, 0x3e), 2, "{standard}: titlesets");
        assert_eq!(
            menu_pgcs(vmg, be32(vmg, 0xc8)),
            [(true, 2), (false, 0)],
            "{standard}"
        );

        // The native writer, given what its reader finds in dvdauthor's IFOs, writes
        // the titlesets' IFOs byte for byte. In the video manager's, dvdauthor declares
        // a menu VOB that it does not write, with video attributes of its own, which
        // moves the last sector of the video manager and the start of every titleset;
        // everything else is the same.
        let vts: Vec<Vec<u8>> = ["VTS_01_0.IFO", "VTS_02_0.IFO"]
            .map(|name| files[name].clone())
            .to_vec();
        let native = ifo::write(&ifo::read(vmg, &vts).unwrap()).unwrap();
        assert!(native.titlesets == vts, "{standard}: titleset IFOs");
        assert_eq!(native.video_manager.len(), vmg.len(), "{standard}");
        let tt_srpt = be32(vmg, 0xc4) * 2048;
        let declared_vob = [0x0c..0x10, 0xc0..0xc4, 0x100..0x102];
        let titleset_starts = (0..2).map(|i| tt_srpt + 16 + 12 * i..tt_srpt + 20 + 12 * i);
        let allowed: Vec<_> = declared_vob.into_iter().chain(titleset_starts).collect();
        for (i, (a, b)) in vmg.iter().zip(&native.video_manager).enumerate() {
            assert!(
                a == b || allowed.iter().any(|r| r.contains(&i)),
                "{standard}: video manager byte {i:#x}: dvdauthor {a:#04x}, native {b:#04x}"
            );
        }

        // Each titleset: its scene menus, then its way out to the video manager's
        // dispatcher, the root menu (type 3) and its own dispatcher, the chapter
        // menu (type 7). Both titlesets jump to the other.
        for (titleset, buttons) in [("01", vec![3, 1]), ("02", vec![2])] {
            let vts = &files[&format!("VTS_{titleset}_0.IFO")];
            assert_eq!(&vts[..12], b"DVDVIDEO-VTS");
            let pgcs = menu_pgcs(vts, be32(vts, 0xd0));
            let mut expected = vec![(false, 0); buttons.len() + 1];
            expected.extend([(true, 3), (true, 7)]);
            assert_eq!(pgcs, expected, "{standard}: menus of titleset {titleset}");
            let nav = nav_buttons(&files[&format!("VTS_{titleset}_0.VOB")]);
            assert_eq!(
                nav.iter().map(Vec::len).collect::<Vec<_>>(),
                buttons,
                "{standard}: buttons of titleset {titleset}"
            );
            // The highlight areas are the button rectangles exactly, with inclusive
            // ends inside the frame.
            let t: usize = titleset.parse().unwrap();
            let expected = menu_rects(&program, t);
            assert_eq!(
                nav, expected,
                "{standard}: rectangles of titleset {titleset}"
            );
            let frame = standard.frame_size();
            for [_, x_end, _, y_end] in nav.iter().flatten() {
                assert!(*x_end < frame.width && *y_end < frame.height, "{standard}");
            }
        }
        let menus: usize = program.titlesets.iter().map(|t| t.menus.len()).sum();
        assert_eq!(menus, 3);

        let Some(lsdvd) = &lsdvd else {
            continue;
        };
        let output = Command::new(lsdvd)
            .arg("-Oj")
            .arg(dir.parent().unwrap())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{standard}: lsdvd: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(info["provider_id"], "DVDAuthor 0.7.2", "{standard}");
        let tracks = info["track"].as_array().unwrap();
        assert_eq!(tracks.len(), 2, "{standard}: one title per titleset");
    }
}

#[test]
fn three_scenes_author_natively_through_the_cache_the_same_twice() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    for standard in VideoStandard::ALL {
        let program = three_scene_program(standard);
        let mut built = Vec::new();
        for run in ["a", "b"] {
            let scratch = scratch(&format!("author-native-{standard}-{run}"));
            let cache = Cache::new(scratch.path());
            let stills = encode_stills(&cache, &ffmpeg, standard);
            let media = DiscMedia::new(&three_scenes(), stills);
            let backend = NativeBackend::new(cache, ffmpeg.clone());
            let video_ts = backend.author(&program, &media).unwrap();
            let again = backend.author(&program, &media).unwrap();
            assert_eq!(video_ts, again, "the second build is a cache hit");
            built.push((video_ts.key, tree(&video_ts.dir), scratch));
        }
        let (key, files, _) = &built[0];
        assert_eq!(
            (key, files),
            (&built[1].0, &built[1].1),
            "{standard}: two caches, the same VIDEO_TS"
        );
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "VIDEO_TS.BUP",
                "VIDEO_TS.IFO",
                "VTS_01_0.BUP",
                "VTS_01_0.IFO",
                "VTS_01_0.VOB",
                "VTS_01_1.VOB",
                "VTS_02_0.BUP",
                "VTS_02_0.IFO",
                "VTS_02_0.VOB",
                "VTS_02_1.VOB",
            ],
            "{standard}"
        );
        for t in 1..=2 {
            let nav = nav_buttons(&files[&format!("VTS_{t:02}_0.VOB")]);
            assert_eq!(nav, menu_rects(&program, t), "{standard}: titleset {t}");
        }
    }
}

/// `seconds` of a 440 Hz tone at half of full scale, as a sound resource has it: a RIFF
/// WAVE file, 16-bit mono at 22,050 Hz.
fn tone(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 22_050;
    let samples: Vec<i16> = (0..seconds * RATE)
        .map(|i| {
            let t = f64::from(i) / f64::from(RATE);
            (16_000.0 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16
        })
        .collect();
    let data = u32::try_from(samples.len() * 2).unwrap();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for word in [16u32, 1 | 1 << 16, RATE, RATE * 2, 2 | 16 << 16] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[test]
fn a_menu_holds_its_sound_under_its_still_when_authored_natively() {
    use ld_compile::{AdjacencyOverrides, Limits, compile};
    use ld_dvd::{PackKind, video_ts_bytes};
    use ld_ir::{ContentHash, HeldSound, MediaKind, MediaRef};
    use ld_media::{Sound, encode_sound};

    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let standard = VideoStandard::Pal;
    let mut disc = three_scenes();
    let sound = MediaRef {
        hash: ContentHash([7; 32]),
        kind: MediaKind::Sound,
    };
    disc.scenes[0].sound = Some(HeldSound {
        media: sound,
        millis: 3000,
    });
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        standard,
        &Limits::NATIVE,
    )
    .unwrap();
    let (held_at, _) = program.menus().find(|(_, m)| m.sound.is_some()).unwrap();
    let scratch = scratch("author-native-held");
    let cache = Cache::new(scratch.path());
    let encoded = encode_sound(&cache, &ffmpeg, Sound::Wave(&tone(3))).unwrap();
    let mut media = DiscMedia::new(&disc, encode_stills(&cache, &ffmpeg, standard));
    let backend = NativeBackend::new(cache, ffmpeg.clone());
    // The sound's media must be given.
    assert!(backend.author(&program, &media).is_err());
    media.sounds.insert(sound, encoded.path.clone());
    let video_ts = backend.author(&program, &media).unwrap();
    // The menu that holds the sound has all of it, the others their frame of silence.
    let bytes = video_ts_bytes(&video_ts.dir).unwrap();
    for (at, packs) in &bytes.menus {
        let audio = packs.of(PackKind::Audio);
        if *at == held_at {
            assert!(audio >= encoded.bytes, "{at}: {audio} bytes of sound");
        } else if packs.total() > 0 {
            assert_eq!(audio, 2048, "{at}");
        }
    }
    // Every VOBU of sound only has the held menu's buttons: one NAV pack for each
    // other menu, and one for each half second of the held one.
    let files = tree(&video_ts.dir);
    let navs = nav_buttons(&files["VTS_01_0.VOB"]);
    let rects = menu_rects(&program, 1);
    let held = &rects[usize::try_from(held_at.menu).unwrap() - 1];
    let shown = rects.iter().filter(|r| !r.is_empty()).count();
    assert!(navs.len() >= shown - 1 + 6, "{} NAV packs", navs.len());
    assert_eq!(
        navs.iter().filter(|n| *n == held).count(),
        navs.len() - (shown - 1)
    );
}

/// What `lsdvd` (libdvdread) reads from the disc at `path`, a `VIDEO_TS` directory's
/// parent or an image, without the path and the volume's title, which only an image
/// has; the title; and what libdvdread printed on standard error.
fn lsdvd(program: &Path, path: &Path) -> (serde_json::Value, serde_json::Value, String) {
    let output = Command::new(program)
        .arg("-Oj")
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "lsdvd {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let mut info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let info = info.as_object_mut().unwrap();
    info.remove("device");
    let title = info.remove("title").unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (serde_json::Value::Object(info.clone()), title, stderr)
}

#[test]
fn a_native_video_ts_written_as_a_native_image_reads_in_lsdvd_like_the_directory() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks lsdvd up like the CLI looks up tools; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    let Some(program) = find_in_path("lsdvd", &search_path) else {
        eprintln!("skipped: lsdvd is not installed");
        return;
    };
    for standard in VideoStandard::ALL {
        let scratch = scratch(&format!("image-native-{standard}"));
        let cache = Cache::new(scratch.path());
        let stills = encode_stills(&cache, &ffmpeg, standard);
        let media = DiscMedia::new(&three_scenes(), stills);
        let video_ts = NativeBackend::new(cache.clone(), ffmpeg.clone())
            .author(&three_scene_program(standard), &media)
            .unwrap();
        let image = NativeWriter::new(cache, EPOCH)
            .unwrap()
            .write_image(&video_ts.dir)
            .unwrap();
        let (from_dir, _, _) = lsdvd(&program, video_ts.dir.parent().unwrap());
        let (from_image, title, stderr) = lsdvd(&program, &image.path);
        assert_eq!(from_image, from_dir, "{standard}");
        assert_eq!(title, "LINKING_DISC", "{standard}");
        // Nothing but the notice that there is no decryption library.
        for complaint in ["Couldn't", "failed", "rror"] {
            assert!(!stderr.contains(complaint), "{standard}: {stderr}");
        }
        assert_eq!(
            from_image["track"].as_array().unwrap().len(),
            2,
            "{standard}: one title per titleset"
        );
    }
}
