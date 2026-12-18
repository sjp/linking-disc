//! Motion VOBs: synthetic movies and a sound, encoded by the clip and sound stages with
//! the pinned ffmpeg, muxed into VOBUs and read back with a demuxer of the test's own
//! and with ffmpeg; then a motion menu with sound and buttons, authored with the native
//! IFO writer, built twice and played in libdvdnav through a small C program
//! (`tests/dvdnav/motion.c`). Then a still held over 10 s of sound in VOBUs of sound
//! only, read back the same way and played as a menu in libdvdnav, its bytes counted as
//! sound. Skipped, with a
//! message, where ffmpeg, ffprobe, a C compiler or libdvdnav's development files are
//! missing.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use image::{Rgb, RgbImage};
use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_compile::nav::{CallTarget, Instruction, Link, MenuKind, Target};
use ld_compile::{MenuRef, NavCommand, Operand};
use ld_dvd::ifo::{
    Cell, Domain, PROVIDER, Pgc, SECTOR, STILL_FOREVER, Streams, TitlesetLayout, VideoTsLayout,
    read, write,
};
use ld_dvd::{MotionStreams, MuxError, MuxedVob, PackKind, video_ts_bytes, video_ts_size};
use ld_ir::{ButtonHint, VideoStandard};
use ld_media::{
    Backdrop, Clip, Held, MOVIE_QUANTISER, OutputRect, Overlay, OverlayButton, Sound, Span,
    encode_clip, encode_held, encode_sound,
};
use ld_testkit::ScratchDir;

/// The pinned tool `name`, or `None` (with a message) if it is not installed.
fn tool(name: &str) -> Option<ExternalTool> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    match ExternalTool::find(ToolPin::pinned(name).unwrap(), &search_path) {
        Ok(tool) => Some(tool),
        Err(CacheError::ToolNotFound { .. }) => {
            eprintln!("skipped: {name} is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn be16(b: &[u8], at: usize) -> u32 {
    u32::from(u16::from_be_bytes([b[at], b[at + 1]]))
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// A PTS or DTS, from its five bytes.
fn timestamp(b: &[u8]) -> u32 {
    let v = (u64::from(b[0] & 0x0e) << 29)
        | (u64::from(b[1]) << 22)
        | (u64::from(b[2] >> 1) << 15)
        | (u64::from(b[3]) << 7)
        | u64::from(b[4] >> 1);
    u32::try_from(v).unwrap()
}

/// The time a pack takes at 10.08 Mbit/s, in 27 MHz ticks, rounded down.
const PACK_TICKS: u64 = 2048 * 27_000_000 / 1_260_000;

/// One packet of a stream.
#[derive(Debug)]
struct Packet {
    pack: usize,
    pts: Option<u32>,
    dts: Option<u32>,
    payload: Vec<u8>,
}

/// What the demuxer finds in a VOB.
#[derive(Debug, Default)]
struct Demuxed {
    /// The SCR of each pack, in 27 MHz ticks.
    scrs: Vec<u64>,
    /// The packets of each stream, by stream ID and sub-stream ID (0 for video).
    streams: BTreeMap<(u8, u8), Vec<Packet>>,
    /// The NAV packs.
    navs: Vec<usize>,
}

impl Demuxed {
    fn bytes(&self, key: (u8, u8)) -> Vec<u8> {
        self.streams[&key]
            .iter()
            .flat_map(|p| p.payload.clone())
            .collect()
    }
}

/// Reads `vob` pack by pack, checking that every pack is whole.
fn demux(vob: &[u8]) -> Demuxed {
    assert_eq!(vob.len() % SECTOR, 0, "whole packs");
    let mut out = Demuxed::default();
    for (n, pack) in vob.chunks(SECTOR).enumerate() {
        assert_eq!(pack[..4], [0, 0, 1, 0xba], "pack {n}: a pack header");
        let base = (u64::from(pack[4] & 0x38) << 27)
            | (u64::from(pack[4] & 0x03) << 28)
            | (u64::from(pack[5]) << 20)
            | (u64::from(pack[6] & 0xf8) << 12)
            | (u64::from(pack[6] & 0x03) << 13)
            | (u64::from(pack[7]) << 5)
            | (u64::from(pack[8]) >> 3);
        let ext = (u64::from(pack[8] & 3) << 7) | u64::from(pack[9] >> 1);
        out.scrs.push(base * 300 + ext);
        assert_eq!(pack[10..14], [0x01, 0x89, 0xc3, 0xf8], "pack {n}");
        let mut at = 14;
        while at < SECTOR {
            assert_eq!(pack[at..at + 3], [0, 0, 1], "pack {n} at {at}");
            let id = pack[at + 3];
            let length = be16(pack, at + 4) as usize;
            let body = &pack[at + 6..at + 6 + length];
            match id {
                0xbb => assert_eq!(at, 14, "pack {n}: the system header first"),
                0xbf => {
                    if body[0] == 0 {
                        assert_eq!(at, 38, "pack {n}: the PCI after the system header");
                        out.navs.push(n);
                    }
                }
                0xbe => assert!(body.iter().all(|&b| b == 0xff), "pack {n}: padding"),
                0xe0 | 0xbd => {
                    assert_eq!(body[0], 0x81, "pack {n}: an MPEG-2 PES header");
                    let header = usize::from(body[2]);
                    let fields = &body[3..3 + header];
                    let pts = (body[1] & 0x80 != 0).then(|| timestamp(fields));
                    let dts = (body[1] & 0x40 != 0).then(|| timestamp(&fields[5..]));
                    let mut payload = &body[3 + header..];
                    let sub = if id == 0xbd {
                        let sub = payload[0];
                        if sub == 0x80 {
                            // The first frame starting here, after the pointer.
                            let first = be16(payload, 2) as usize;
                            assert_eq!(pts.is_some(), first > 0, "pack {n}: a PTS for a frame");
                            if first > 0 {
                                assert_eq!(payload[3 + first..3 + first + 2], [0x0b, 0x77]);
                            }
                            payload = &payload[4..];
                        } else {
                            payload = &payload[1..];
                        }
                        sub
                    } else {
                        0
                    };
                    out.streams.entry((id, sub)).or_default().push(Packet {
                        pack: n,
                        pts,
                        dts,
                        payload: payload.to_vec(),
                    });
                }
                _ => panic!("pack {n}: stream {id:#x}"),
            }
            at += 6 + length;
        }
        assert_eq!(at, SECTOR, "pack {n}: packets fill the pack");
    }
    out
}

/// Writes `pictures` as a lossless QuickTime movie at `fps`, and returns its path.
fn movie(
    ffmpeg: &ExternalTool,
    dir: &Path,
    name: &str,
    fps: u32,
    pictures: &[RgbImage],
) -> PathBuf {
    let (width, height) = pictures[0].dimensions();
    let raw = dir.join(format!("{name}.rgb"));
    let bytes: Vec<u8> = pictures.iter().flat_map(|p| p.as_raw().clone()).collect();
    fs::write(&raw, bytes).unwrap();
    let path = dir.join(format!("{name}.mov"));
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "rawvideo", "-pixel_format", "rgb24"])
        .arg("-video_size")
        .arg(format!("{width}x{height}"))
        .arg("-framerate")
        .arg(fps.to_string())
        .arg("-i")
        .arg(&raw)
        .args(["-c:v", "qtrle", "-threads", "1", "-flags", "+bitexact"])
        .args(["-fflags", "+bitexact"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

/// `seconds` of a 440 Hz sine at half of full scale as a RIFF WAVE file, 16-bit mono at
/// 22,050 Hz, as a sound resource holds.
fn wave(seconds: f64) -> Vec<u8> {
    let rate = 22_050u32;
    let n = (f64::from(rate) * seconds) as usize;
    let samples: Vec<i16> = (0..n)
        .map(|i| (16_000.0 * (2.0 * PI * 440.0 * i as f64 / f64::from(rate)).sin()) as i16)
        .collect();
    let data = u32::try_from(samples.len() * 2).unwrap();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    for v in [2u16, 16] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// The encoded media of the tests: clips in both standards and one sound.
struct Media {
    dir: ScratchDir,
    /// By standard: a 3 s clip, a 1 s clip and a 0.4 s clip.
    clips: BTreeMap<&'static str, [Vec<u8>; 3]>,
    sound: Vec<u8>,
}

fn media(name: &str) -> Option<Media> {
    let ffmpeg = tool("ffmpeg")?;
    let ffprobe = tool("ffprobe")?;
    let dir = ScratchDir::new(name);
    let cache = Cache::new(dir.join("cache"));
    // A square moving over a gradient, and a cut half way to a flat colour, at 15
    // pictures a second.
    let pictures = |count: u32| -> Vec<RgbImage> {
        (0..count)
            .map(|n| {
                RgbImage::from_fn(320, 240, |x, y| {
                    if n > count / 2 && count > 20 {
                        return Rgb([30, 140, 60]);
                    }
                    let inside = (x.abs_diff(40 + n * 6) < 20) && (y.abs_diff(120) < 20);
                    if inside {
                        Rgb([250, 250, 250])
                    } else {
                        Rgb([(x * 3 / 4) as u8, (y + n * 4) as u8, 120])
                    }
                })
            })
            .collect()
    };
    let paths = [(45, "long"), (15, "short"), (6, "tiny")]
        .map(|(count, name)| movie(&ffmpeg, dir.path(), name, 15, &pictures(count)));
    let mut clips = BTreeMap::new();
    for standard in VideoStandard::ALL {
        let encoded = paths.clone().map(|movie| {
            let clip = Clip {
                movie: &movie,
                backdrop: Backdrop::FullScreen,
                standard,
                quantiser: MOVIE_QUANTISER,
                span: Span::WHOLE,
            };
            fs::read(encode_clip(&cache, &ffmpeg, &ffprobe, &clip).unwrap().path).unwrap()
        });
        clips.insert(standard.name(), encoded);
    }
    let sound = encode_sound(&cache, &ffmpeg, Sound::Wave(&wave(3.5))).unwrap();
    let sound = fs::read(sound.path).unwrap();
    Some(Media { dir, clips, sound })
}

/// Two buttons side by side, each the other's left and right, the first above the
/// second.
fn overlay(standard: VideoStandard) -> Overlay {
    let button = |number, left, right, hint| OverlayButton {
        number,
        rect: OutputRect {
            left,
            top: 100,
            right,
            bottom: 300,
        },
        hint,
        up: 1,
        down: 2,
        left: 3 - number,
        right: 3 - number,
    };
    Overlay::new(
        standard,
        vec![
            button(1, 40, 300, ButtonHint::Left),
            button(2, 300, 680, ButtonHint::Forward),
        ],
    )
    .unwrap()
}

/// The pictures of an elementary stream in coding order: their type and temporal
/// reference, and whether a GOP header comes before them.
fn pictures(video: &[u8]) -> Vec<(u8, u32, bool)> {
    let mut out = Vec::new();
    let mut gop = false;
    for i in 0..video.len().saturating_sub(6) {
        if video[i..i + 3] != [0, 0, 1] {
            continue;
        }
        match video[i + 3] {
            0xb8 => gop = true,
            0x00 => {
                let tr = u32::from(video[i + 4]) << 2 | u32::from(video[i + 5] >> 6);
                out.push(((video[i + 5] >> 3) & 7, tr, gop));
                gop = false;
            }
            _ => {}
        }
    }
    out
}

fn frame_ticks(standard: VideoStandard) -> u32 {
    match standard {
        VideoStandard::Pal => 3600,
        VideoStandard::Ntsc => 3003,
    }
}

#[test]
fn a_clip_and_its_sound_are_muxed_in_vobus_of_whole_gops() {
    let Some(media) = media("ld-dvd-motion-mux") else {
        return;
    };
    for standard in VideoStandard::ALL {
        let frame = frame_ticks(standard);
        let video = &media.clips[standard.name()][0];
        let overlay = overlay(standard);
        let subpicture = overlay.subpicture().unwrap();
        let streams = MotionStreams {
            standard,
            video,
            audio: &media.sound,
            overlay: Some(&overlay),
        };
        let muxed = MuxedVob::mux_motion(&streams).unwrap();
        assert_eq!(
            MuxedVob::mux_motion(&streams).unwrap(),
            muxed,
            "deterministic"
        );
        let commands: [NavCommand; 2] = [Link::Pgc(3).into(), Link::Pgc(2).into()];
        let vob = muxed.placed(100, 2, &commands).unwrap();
        let d = demux(&vob);
        let pics = pictures(video);
        let frames = u32::try_from(pics.len()).unwrap();
        assert_eq!(muxed.vob().frames, frames);
        assert_eq!(muxed.vob().sectors as usize * SECTOR, vob.len());
        assert_eq!(muxed.vob().palette, subpicture.palette);
        let navs: Vec<u32> = d.navs.iter().map(|&n| n as u32).collect();
        assert_eq!(
            muxed.vob().vobus,
            navs,
            "{standard}: a NAV pack starts each VOBU"
        );
        assert_eq!(d.navs[0], 0);

        // The streams, whole: the clip, the sound's frames that start before the
        // clip ends, the subpicture.
        assert_eq!(&d.bytes((0xe0, 0)), video, "{standard}: the clip");
        let sound_frames = (frames * frame).div_ceil(2880) as usize;
        assert!(
            media.sound.len() > sound_frames * 512,
            "the sound is longer"
        );
        assert_eq!(d.bytes((0xbd, 0x80)), media.sound[..sound_frames * 512]);
        assert_eq!(d.bytes((0xbd, 0x20)), subpicture.spu);

        // Clocks: SCRs a pack apart or more; every packet arrives before its
        // timestamps; video timestamps on frames, DTS before PTS.
        assert!(
            d.scrs.windows(2).all(|w| w[1] >= w[0] + PACK_TICKS),
            "{standard}: SCRs"
        );
        let start = d.streams[&(0xbd, 0x20)][0].pts.unwrap();
        for packet in d.streams.values().flatten() {
            if let Some(pts) = packet.pts {
                let arrived = (d.scrs[packet.pack] + PACK_TICKS) / 300;
                let due = packet.dts.unwrap_or(pts);
                assert!(
                    arrived <= u64::from(due),
                    "{standard}: pack {} late",
                    packet.pack
                );
                assert!(packet.dts.is_none_or(|dts| dts < pts));
            }
        }
        let video_pts: Vec<u32> = d.streams[&(0xe0, 0)].iter().filter_map(|p| p.pts).collect();
        assert!(video_pts.iter().all(|p| (p - start).is_multiple_of(frame)));
        assert_eq!(
            video_pts.iter().min(),
            Some(&start),
            "{standard}: the first picture shown at the start"
        );
        assert_eq!(
            d.streams[&(0xbd, 0x80)][0].pts,
            Some(start),
            "the sound starts with it"
        );

        // Each VOBU holds whole GOPs, of at least 0.4 s but for the last.
        let video_packs: Vec<usize> = d.streams[&(0xe0, 0)].iter().map(|p| p.pack).collect();
        let mut gops = Vec::new();
        let mut pos = 0;
        for packet in &d.streams[&(0xe0, 0)] {
            let vobu = d.navs.partition_point(|&n| n <= packet.pack) - 1;
            for (i, w) in packet.payload.windows(4).enumerate() {
                if w == [0, 0, 1, 0xb8] {
                    gops.push((pos + i, vobu));
                }
            }
            pos += packet.payload.len();
        }
        let mut gop_of_vobu = vec![Vec::new(); d.navs.len()];
        for (g, &(_, vobu)) in gops.iter().enumerate() {
            gop_of_vobu[vobu].push(g);
        }
        assert!(
            gop_of_vobu.iter().all(|g| !g.is_empty()),
            "{standard}: a GOP in every VOBU"
        );
        // The first GOP after each NAV pack starts the VOBU's video.
        for (v, &nav) in d.navs.iter().enumerate() {
            let first = video_packs.iter().find(|&&p| p > nav).unwrap();
            let packet = d.streams[&(0xe0, 0)]
                .iter()
                .find(|p| p.pack == *first)
                .unwrap();
            assert_eq!(packet.payload[..4], [0, 0, 1, 0xb3], "{standard}: VOBU {v}");
        }

        // The NAV packs.
        let rate = if standard == VideoStandard::Pal {
            0x40
        } else {
            0xc0
        };
        let min_frames = if standard == VideoStandard::Pal {
            10
        } else {
            12
        };
        let mut shown = 0;
        for (v, &nav) in d.navs.iter().enumerate() {
            let pack = &vob[nav * SECTOR..(nav + 1) * SECTOR];
            let pci = &pack[45..45 + 979];
            let dsi = &pack[1031..];
            let next = d.navs.get(v + 1).copied().unwrap_or(d.scrs.len());
            let last = v + 1 == d.navs.len();
            assert_eq!(be32(pci, 0), 100 + nav as u32, "nv_pck_lbn");
            assert_eq!(be32(dsi, 4), 100 + nav as u32, "nv_pck_lbn");
            assert_eq!(
                be32(pci, 0x0c),
                start + shown * frame,
                "{standard} VOBU {v}: s_ptm"
            );
            let e_ptm = be32(pci, 0x10);
            let length = (e_ptm - be32(pci, 0x0c)) / frame;
            assert!(
                last || length >= min_frames,
                "{standard} VOBU {v}: {length} frames"
            );
            assert_eq!(be32(pci, 0x14), if last { e_ptm } else { 0 }, "se_e_ptm");
            assert_eq!(pci[0x18..0x1c], dsi[0x1c..0x20], "elapsed time");
            assert_eq!(pci[0x1b] & 0xc0, rate);
            let hli = &pci[0x60..];
            assert_eq!(be16(hli, 0), if v == 0 { 1 } else { 2 }, "hli_ss");
            assert_eq!(be32(hli, 2), start);
            assert_eq!(hli[17..19], [2, 2], "two buttons in every VOBU");
            for (i, command) in commands.iter().enumerate() {
                let bytes: [u8; 8] = hli[46 + 18 * i + 10..46 + 18 * i + 18].try_into().unwrap();
                assert_eq!(NavCommand::decode(bytes).unwrap(), *command);
            }
            assert_eq!(be32(dsi, 0) as u64, d.scrs[nav] / 300, "nv_pck_scr");
            assert_eq!(be32(dsi, 8) as usize, next - 1 - nav, "vobu_ea");
            let first_ref = be32(dsi, 0x0c) as usize;
            assert!(first_ref > 0 && first_ref < next - nav, "1stref_ea");
            assert_eq!(be16(dsi, 0x18), 2, "vob_idn");
            assert_eq!(dsi[0x1b], 1, "c_idn");
            assert_eq!(be32(dsi, 0x2c), start);
            assert_eq!(be32(dsi, 0x30), start + frames * frame);
            let sri = &dsi[0xea..];
            let link = |other: Option<usize>, none| {
                other.map_or(none, |o: usize| 0x8000_0000 | o.abs_diff(nav) as u32)
            };
            let following = d.navs.get(v + 1).copied();
            let preceding = v.checked_sub(1).map(|w| d.navs[w]);
            assert_eq!(be32(sri, 0), link(following, 0xbfff_ffff), "next video");
            assert_eq!(be32(sri, 4 * 19), link(following, 0x3fff_ffff), "0.5 s on");
            assert_eq!(be32(sri, 80), link(following, 0x3fff_ffff), "next VOBU");
            assert_eq!(be32(sri, 84), link(preceding, 0x3fff_ffff), "previous VOBU");
            assert_eq!(
                be32(sri, 164),
                link(preceding, 0xbfff_ffff),
                "previous video"
            );
            assert_eq!(be32(sri, 4), 0x3fff_ffff, "nothing 120 s on");
            // The audio pack of the frame that plays when the VOBU starts.
            let synca = be16(dsi, 0x192);
            let s_ptm = be32(pci, 0x0c);
            // Frame i starts at byte 512 i of the sound and plays at the start plus
            // 2880 i ticks.
            let frame_at = (s_ptm - start).div_ceil(2880) as usize * 512;
            let mut pos = 0;
            let holding = d.streams[&(0xbd, 0x80)].iter().find(|p| {
                pos += p.payload.len();
                pos > frame_at
            });
            match holding {
                Some(p) if synca & 0x8000 == 0 => assert_eq!(p.pack, nav + synca as usize),
                Some(p) => assert_eq!(p.pack, nav - (synca & 0x7fff) as usize),
                None => assert_eq!(synca, 0x3fff),
            }
            assert_eq!(be32(dsi, 0x1a2), 0x7fff_ffff);
            shown += length;
        }
        assert_eq!(shown, frames);

        // ffmpeg decodes every picture and every audio frame without a complaint.
        let path = media.dir.join(format!("{}.vob", standard.name()));
        fs::write(&path, &vob).unwrap();
        let ffmpeg = tool("ffmpeg").unwrap();
        let output = ffmpeg
            .command()
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(&path)
            .args(["-map", "0:v", "-map", "0:a", "-f", "framemd5", "-"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stderr.trim().is_empty(),
            "{standard}: {stderr}"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        let lines = |stream: &str| {
            text.lines()
                .filter(|l| l.starts_with(&format!("{stream},")))
                .count()
        };
        assert_eq!(lines("0"), frames as usize, "{standard}: every picture");
        assert_eq!(lines("1"), sound_frames, "{standard}: every audio frame");
    }
}

#[test]
fn a_clip_that_does_not_start_closed_or_at_the_standard_rate_is_refused() {
    let Some(media) = media("ld-dvd-motion-refused") else {
        return;
    };
    let video = &media.clips["pal"][1];
    let streams = |standard, video| MotionStreams {
        standard,
        video,
        audio: &[],
        overlay: None,
    };
    let tiny = &media.clips["pal"][2];
    let muxed = MuxedVob::mux_motion(&streams(VideoStandard::Pal, tiny)).unwrap();
    assert_eq!(muxed.navs().len(), 1, "one GOP, one VOBU");
    assert!(matches!(
        MuxedVob::mux_motion(&streams(VideoStandard::Ntsc, video)),
        Err(MuxError::BadVideo(_))
    ));
    let gop = video.windows(4).position(|w| w == [0, 0, 1, 0xb8]).unwrap();
    let mut open = video.clone();
    open[gop + 7] &= !0x40;
    assert_eq!(
        MuxedVob::mux_motion(&streams(VideoStandard::Pal, &open)),
        Err(MuxError::OpenFirstGop)
    );
    assert!(matches!(
        MuxedVob::mux_motion(&MotionStreams {
            audio: &[0x0b, 0x77, 0, 0, 0xc0],
            ..streams(VideoStandard::Pal, video)
        }),
        Err(MuxError::BadAudio(0))
    ));
}

/// Runs `command`, which must succeed, and gives its standard output and error.
fn run(command: &mut Command) -> String {
    let output = command.output().expect("failed to run a tool");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{command:?}: {text}");
    text
}

/// The motion program compiled into `dir`, or `None` (with a message) where a C
/// compiler or libdvdnav's development files are missing.
fn compile_motion(dir: &Path) -> Option<PathBuf> {
    let found = Command::new("pkg-config")
        .args(["--exists", "dvdnav", "dvdread"])
        .status()
        .is_ok_and(|s| s.success());
    if !found || Command::new("cc").arg("--version").output().is_err() {
        eprintln!("skipped: cc, pkg-config or libdvdnav's development files are missing");
        return None;
    }
    let flags = run(Command::new("pkg-config").args(["--cflags", "--libs", "dvdnav", "dvdread"]));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dvdnav/motion.c");
    let binary = dir.join("motion");
    run(Command::new("cc")
        .args(["-Wall", "-O1", "-o"])
        .arg(&binary)
        .arg(&source)
        .args(flags.split_whitespace()));
    Some(binary)
}

/// The cell that plays `vob`, VOB `vob_id` of its domain from sector `first`, with
/// `still_time`.
fn cell(vob: &MuxedVob, vob_id: u16, first: u32, still_time: u8) -> Cell {
    let v = vob.vob();
    Cell {
        vob_id,
        cell_id: 1,
        first_sector: first,
        last_vobu_start: first + v.vobus.last().unwrap(),
        last_sector: first + v.sectors - 1,
        frames: v.frames,
        still_time,
        command: 0,
    }
}

/// Writes the VOBs of a domain, each with its button commands, into `path`, and gives
/// each one's first sector, the domain's VOBUs and its length.
fn write_domain(path: &Path, vobs: &[(&MuxedVob, &[NavCommand])]) -> (Vec<u32>, Vec<u32>, u32) {
    let mut bytes = Vec::new();
    let mut firsts = Vec::new();
    let mut vobus = Vec::new();
    for (&(vob, commands), id) in vobs.iter().zip(1..) {
        let first = u32::try_from(bytes.len() / SECTOR).unwrap();
        firsts.push(first);
        vobus.extend(vob.vob().vobus.iter().map(|v| first + v));
        bytes.extend(vob.placed(first, id, commands).unwrap());
    }
    fs::write(path, &bytes).unwrap();
    let sectors = u32::try_from(bytes.len() / SECTOR).unwrap();
    (firsts, vobus, sectors)
}

/// Authors a disc of one titleset whose first menu is a motion menu into `root`
/// (as `root/VIDEO_TS`), and gives its layout and the two motion VOBs:
///
/// - menu 1 plays two clips with the sound and two buttons, the first linking to
///   menu 3 and the second to menu 2, as two cells, the second with a still of 2 s, and
///   then links to menu 2;
/// - menus 2 and 3 play a short clip without sound or buttons and stay on its last
///   picture;
/// - the root menu links to menu 1, and first play jumps to it.
fn motion_disc(root: &Path, standard: VideoStandard, m: &Media) -> (VideoTsLayout, [MuxedVob; 2]) {
    let [long, short, tiny] = &m.clips[standard.name()];
    let overlay = overlay(standard);
    let menu = |video| {
        MuxedVob::mux_motion(&MotionStreams {
            standard,
            video,
            audio: &m.sound,
            overlay: Some(&overlay),
        })
        .unwrap()
    };
    let plain = MuxedVob::mux_motion(&MotionStreams {
        standard,
        video: tiny,
        audio: &[],
        overlay: None,
    })
    .unwrap();
    let (first, second) = (menu(long), menu(short));
    let commands: [NavCommand; 2] = [Link::Pgc(3).into(), Link::Pgc(2).into()];
    let dir = root.join("VIDEO_TS");
    fs::create_dir_all(&dir).unwrap();
    let (menu_at, menu_vobus, menu_sectors) = write_domain(
        &dir.join("VTS_01_0.VOB"),
        &[(&first, &commands), (&second, &commands), (&plain, &[])],
    );
    let (_, title_vobus, title_sectors) = write_domain(&dir.join("VTS_01_1.VOB"), &[(&plain, &[])]);

    let still = |vob: &MuxedVob, id, at| Pgc {
        entry: None,
        pre: Vec::new(),
        post: Vec::new(),
        cell_commands: Vec::new(),
        cells: vec![cell(vob, id, at, STILL_FOREVER)],
        palette: vob.vob().palette,
        go_up: 0,
    };
    let motion = Pgc {
        entry: None,
        pre: vec![Instruction::SelectButton(Operand::Constant(1)).into()],
        post: vec![Link::Pgc(2).into()],
        cell_commands: Vec::new(),
        cells: vec![
            cell(&first, 1, menu_at[0], 0),
            cell(&second, 2, menu_at[1], 2),
        ],
        palette: first.vob().palette,
        go_up: 0,
    };
    let mut title = still(&plain, 1, 0);
    title.cells[0].still_time = 0;
    title.post = vec![
        Instruction::Call {
            target: CallTarget::TitlesetMenu(MenuKind::Root),
            resume_cell: 1,
        }
        .into(),
    ];
    let layout = VideoTsLayout {
        standard,
        provider: PROVIDER.to_owned(),
        first_play: vec![
            Instruction::Jump(Target::TitlesetMenu {
                titleset: 1,
                title: 1,
                menu: MenuKind::Root,
            })
            .into(),
        ],
        manager_menus: Vec::new(),
        titlesets: vec![TitlesetLayout {
            menus: Domain {
                pgcs: vec![
                    motion,
                    still(&plain, 3, menu_at[2]),
                    still(&plain, 3, menu_at[2]),
                    Pgc::commands(Some(MenuKind::Root), vec![Link::Pgc(1).into()]),
                ],
                vob_sectors: menu_sectors,
                vobus: menu_vobus,
                streams: Streams {
                    audio: true,
                    subpicture: true,
                },
            },
            titles: Domain {
                pgcs: vec![title],
                vob_sectors: title_sectors,
                vobus: title_vobus,
                streams: Streams::default(),
            },
        }],
    };
    write(&layout).unwrap().write_to(&dir).unwrap();
    (layout, [first, second])
}

/// The files of a `VIDEO_TS` directory, by name.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    sorted_dir_entries(dir)
        .unwrap()
        .into_iter()
        .map(|e| {
            (
                e.file_name().into_string().unwrap(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_motion_menu_with_sound_and_buttons_plays_in_libdvdnav() {
    let Some(media) = media("ld-dvd-motion-disc") else {
        return;
    };
    let Some(motion) = compile_motion(media.dir.path()) else {
        return;
    };
    for standard in VideoStandard::ALL {
        let root = media.dir.join(standard.name());
        let (layout, [first, second]) = motion_disc(&root, standard, &media);
        let again = media.dir.join(format!("{}-again", standard.name()));
        motion_disc(&again, standard, &media);
        let built = files(&root.join("VIDEO_TS"));
        assert_eq!(
            built,
            files(&again.join("VIDEO_TS")),
            "{standard}: the same bytes twice"
        );

        // The IFOs read back as written.
        let titlesets = vec![built["VTS_01_0.IFO"].clone()];
        assert_eq!(read(&built["VIDEO_TS.IFO"], &titlesets).unwrap(), layout);

        // dvdunauthor reads the cells, the still and the buttons back.
        if Command::new("dvdunauthor").arg("-h").output().is_ok() {
            let out = media.dir.join(format!("{}-unauthored", standard.name()));
            fs::create_dir_all(&out).unwrap();
            run(Command::new("dvdunauthor")
                .arg(root.join("VIDEO_TS"))
                .current_dir(&out));
            let xml = fs::read_to_string(out.join("dvdauthor.xml")).unwrap();
            assert_eq!(xml.matches("<button name=").count(), 4, "{xml}");
            assert_eq!(xml.matches("jump pgc 3;").count(), 2, "{xml}");
            assert!(xml.contains(r#"program="1" pause="2"/>"#), "{xml}");
            assert_eq!(xml.matches(r#"pause="inf""#).count(), 2, "{xml}");
        } else {
            eprintln!("skipped: dvdunauthor is not installed");
        }

        let navs = first.navs().len() + second.navs().len();
        let play = |presses: &[(usize, &str)]| -> Vec<String> {
            let output = media.dir.join("played.txt");
            let mut command = Command::new(&motion);
            command.arg(&root).arg(&output);
            for (nav, key) in presses {
                command.arg(nav.to_string()).arg(key);
            }
            let printed = run(&mut command);
            assert!(!printed.contains("CHECK_VALUE"), "{standard}: {printed}");
            let lines: Vec<String> = fs::read_to_string(&output)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect();
            assert!(!lines.iter().any(|l| l.starts_with("error")), "{lines:?}");
            lines
        };
        let menu_navs = |lines: &[String]| -> Vec<(u32, u32)> {
            lines
                .iter()
                .filter_map(|l| {
                    let w: Vec<&str> = l.split(' ').collect();
                    (w[0] == "nav" && w[3] == "1")
                        .then(|| (w[5].parse().unwrap(), w[7].parse().unwrap()))
                })
                .collect()
        };

        // Left alone, both cells play with their buttons in every VOBU, the sound and
        // the subpicture; the still of 2 s ends the chain, whose post command leads to
        // menu 2.
        let lines = play(&[]);
        let shown = menu_navs(&lines);
        assert_eq!(shown.len(), navs, "{standard}: {lines:?}");
        assert!(
            shown
                .iter()
                .all(|&(buttons, button)| buttons == 2 && button == 1),
            "{lines:?}"
        );
        let cells: Vec<&String> = lines.iter().filter(|l| l.starts_with("cell")).collect();
        assert_eq!(
            cells,
            ["cell 1 1 1", "cell 1 1 2", "cell 1 2 1"],
            "{standard}"
        );
        let packs: Vec<Vec<u32>> = lines
            .iter()
            .filter(|l| l.starts_with("packs"))
            .map(|l| l.split(' ').skip(1).map(|n| n.parse().unwrap()).collect())
            .collect();
        assert!(
            packs[..2].iter().all(|p| p.iter().all(|&n| n > 0)),
            "{packs:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("still"))
                .collect::<Vec<_>>(),
            ["still 1 2", "still 2 255"]
        );

        // Moved to the second button while the first clip plays, which keeps it
        // selected, and pressed later: menu 2, before the clips end.
        let lines = play(&[(2, "Down"), (4, "Enter")]);
        let shown = menu_navs(&lines);
        assert_eq!(shown.len(), 4, "{standard}: {lines:?}");
        assert_eq!(shown.iter().map(|s| s.1).collect::<Vec<_>>(), [1, 1, 2, 2]);
        assert_eq!(
            lines.last().unwrap(),
            "still 2 255",
            "{standard}: {lines:?}"
        );
        assert!(!lines.contains(&"still 1 2".to_owned()));

        // The first button, pressed in the second cell: menu 3.
        let into_second = first.navs().len() + 1;
        let lines = play(&[(into_second, "Enter")]);
        assert_eq!(
            lines.last().unwrap(),
            "still 3 255",
            "{standard}: {lines:?}"
        );
    }
}

/// A still of one picture and 10 s of sound, encoded for `standard`.
struct HeldMedia {
    dir: ScratchDir,
    video: Vec<u8>,
    sound: Vec<u8>,
}

fn held_media(name: &str, standard: VideoStandard) -> Option<HeldMedia> {
    let ffmpeg = tool("ffmpeg")?;
    tool("ffprobe")?;
    let dir = ScratchDir::new(name);
    let cache = Cache::new(dir.join("cache"));
    let picture = RgbImage::from_fn(544, 332, |x, y| Rgb([(x / 3) as u8, (y * 3 / 4) as u8, 90]));
    let held = Held {
        picture: &picture,
        frames: 1,
        standard,
        quantiser: MOVIE_QUANTISER,
    };
    let video = fs::read(encode_held(&cache, &ffmpeg, &held).unwrap().path).unwrap();
    let sound = encode_sound(&cache, &ffmpeg, Sound::Wave(&wave(10.0))).unwrap();
    let sound = fs::read(sound.path).unwrap();
    Some(HeldMedia { dir, video, sound })
}

#[test]
fn a_still_is_held_over_its_sound_in_vobus_of_sound_only() {
    for standard in VideoStandard::ALL {
        let Some(m) = held_media(&format!("ld-dvd-held-mux-{standard}"), standard) else {
            return;
        };
        let frame = frame_ticks(standard);
        let vobu_frames = if standard == VideoStandard::Pal {
            12
        } else {
            15
        };
        assert_eq!(pictures(&m.video).len(), 1, "one picture");
        let overlay = overlay(standard);
        let subpicture = overlay.subpicture().unwrap();
        let streams = MotionStreams {
            standard,
            video: &m.video,
            audio: &m.sound,
            overlay: Some(&overlay),
        };
        let muxed = MuxedVob::mux_held(&streams).unwrap();
        assert_eq!(
            MuxedVob::mux_held(&streams).unwrap(),
            muxed,
            "deterministic"
        );
        let commands: [NavCommand; 2] = [Link::Pgc(3).into(), Link::Pgc(2).into()];
        let vob = muxed.placed(100, 2, &commands).unwrap();
        let d = demux(&vob);

        // The whole sound, the picture and the subpicture.
        let sound_frames = m.sound.len() / 512;
        let sound_ticks = u32::try_from(sound_frames).unwrap() * 2880;
        assert!(sound_ticks > 9 * 90_000, "{sound_frames} frames");
        assert_eq!(d.bytes((0xe0, 0)), m.video, "{standard}: the picture");
        assert_eq!(
            d.bytes((0xbd, 0x80)),
            m.sound,
            "{standard}: the whole sound"
        );
        assert_eq!(d.bytes((0xbd, 0x20)), subpicture.spu);
        let frames = sound_ticks.div_ceil(frame);
        assert_eq!(
            muxed.vob().frames,
            frames,
            "{standard}: the cell lasts the sound"
        );
        assert_eq!(muxed.vob().sectors as usize * SECTOR, vob.len());
        let navs: Vec<u32> = d.navs.iter().map(|&n| n as u32).collect();
        assert_eq!(muxed.vob().vobus, navs);
        assert_eq!(
            navs.len(),
            // A VOBU each half second, in which an audio frame starts.
            1 + (sound_ticks - 2880) as usize / (vobu_frames * frame) as usize,
            "{standard}: one VOBU each half second"
        );

        // Clocks, as for a clip.
        assert!(d.scrs.windows(2).all(|w| w[1] >= w[0] + PACK_TICKS));
        let start = d.streams[&(0xe0, 0)][0].pts.unwrap();
        assert_eq!(d.streams[&(0xbd, 0x80)][0].pts, Some(start));
        for packet in d.streams.values().flatten() {
            if let Some(pts) = packet.pts {
                let arrived = (d.scrs[packet.pack] + PACK_TICKS) / 300;
                assert!(
                    arrived <= u64::from(packet.dts.unwrap_or(pts)),
                    "{standard}: late"
                );
            }
        }
        // The picture is all in the first VOBU, with the sound of its time.
        assert!(d.streams[&(0xe0, 0)].iter().all(|p| p.pack < d.navs[1]));

        // The NAV packs.
        let mut s_ptm = start;
        for (v, &nav) in d.navs.iter().enumerate() {
            let pack = &vob[nav * SECTOR..(nav + 1) * SECTOR];
            let pci = &pack[45..45 + 979];
            let dsi = &pack[1031..];
            let next = d.navs.get(v + 1).copied().unwrap_or(d.scrs.len());
            let last = v + 1 == d.navs.len();
            assert_eq!(be32(pci, 0x0c), s_ptm, "{standard} VOBU {v}: s_ptm");
            let e_ptm = be32(pci, 0x10);
            let length = (e_ptm - s_ptm) / frame;
            assert_eq!((e_ptm - s_ptm) % frame, 0);
            if last {
                // Up to the frame in which the last audio frame ends.
                assert!((1..=vobu_frames + 1).contains(&length), "{length} frames");
            } else {
                assert_eq!(length, vobu_frames, "{standard} VOBU {v}");
            }
            let sequence_end = if v == 0 { start + frame } else { 0 };
            assert_eq!(be32(pci, 0x14), sequence_end, "se_e_ptm");
            assert_eq!(pci[0x18..0x1c], dsi[0x1c..0x20], "elapsed time");
            let hli = &pci[0x60..];
            assert_eq!(be16(hli, 0), if v == 0 { 1 } else { 2 }, "hli_ss");
            assert_eq!(hli[17..19], [2, 2], "two buttons in every VOBU");
            for (i, command) in commands.iter().enumerate() {
                let bytes: [u8; 8] = hli[46 + 18 * i + 10..46 + 18 * i + 18].try_into().unwrap();
                assert_eq!(NavCommand::decode(bytes).unwrap(), *command);
            }
            assert_eq!(be32(dsi, 8) as usize, next - 1 - nav, "vobu_ea");
            let first_ref = be32(dsi, 0x0c);
            if v == 0 {
                assert!(first_ref > 0);
            } else {
                assert_eq!(
                    dsi[0x0c..0x18],
                    [0; 12],
                    "{standard} VOBU {v}: no reference"
                );
            }
            assert_eq!(be32(dsi, 0x2c), start, "the video's start");
            assert_eq!(be32(dsi, 0x30), start + frame, "the video's end");
            let sri = &dsi[0xea..];
            assert_eq!(be32(sri, 0), 0xbfff_ffff, "no next video");
            let following = d.navs.get(v + 1).copied();
            let link = |other: Option<usize>, none| {
                other.map_or(none, |o: usize| 0x8000_0000 | o.abs_diff(nav) as u32)
            };
            assert_eq!(be32(sri, 80), link(following, 0x3fff_ffff), "next VOBU");
            let previous_video = (v > 0).then_some(d.navs[0]);
            assert_eq!(be32(sri, 164), link(previous_video, 0xbfff_ffff));
            // Each VOBU of sound only starts its audio with a frame, which A_SYNCA
            // gives; the first plays at the VOBU's start or within a frame of it.
            let synca = be16(dsi, 0x192);
            if v > 0 {
                assert!(synca & 0x8000 == 0 && synca > 0, "{standard} VOBU {v}");
                let audio = &d.streams[&(0xbd, 0x80)];
                let first = audio.iter().find(|p| p.pack > nav).unwrap();
                assert_eq!(first.pack, nav + synca as usize);
                assert_eq!(first.payload[..2], [0x0b, 0x77]);
                let pts = first.pts.unwrap();
                assert!(pts >= s_ptm && pts < s_ptm + 2880, "{standard} VOBU {v}");
                assert!(
                    audio
                        .iter()
                        .filter(|p| p.pack > nav && p.pack < next)
                        .all(|p| { p.pts.is_none_or(|pts| pts >= s_ptm && pts < e_ptm) })
                );
            }
            assert_eq!(be32(dsi, 0x1a2), 0x7fff_ffff, "sp_synca");
            s_ptm = e_ptm;
        }
        assert_eq!(
            s_ptm,
            start + frames * frame,
            "{standard}: the VOBUs last the sound"
        );

        // ffmpeg decodes the one picture and every audio frame without a complaint.
        let path = m.dir.join("held.vob");
        fs::write(&path, &vob).unwrap();
        let ffmpeg = tool("ffmpeg").unwrap();
        let output = ffmpeg
            .command()
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(&path)
            .args(["-map", "0:v", "-map", "0:a", "-f", "framemd5", "-"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stderr.trim().is_empty(),
            "{standard}: {stderr}"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        let lines = |stream: &str| -> Vec<&str> {
            text.lines()
                .filter(|l| l.starts_with(&format!("{stream},")))
                .collect()
        };
        assert_eq!(lines("0").len(), 1, "{standard}: one picture");
        assert_eq!(
            lines("1").len(),
            sound_frames,
            "{standard}: every audio frame"
        );
        // The last audio frame plays about 10 s after the first.
        let pts = |line: &str| -> i64 { line.split(',').nth(2).unwrap().trim().parse().unwrap() };
        let audio = lines("1");
        let span = pts(audio[audio.len() - 1]) - pts(audio[0]);
        assert_eq!(
            span,
            (sound_frames as i64 - 1) * 1536,
            "{standard}: 48 kHz samples"
        );
        // ffprobe gives the sound its length, within a tenth of a second.
        let probe = tool("ffprobe").unwrap();
        let printed = run(probe
            .command()
            .args(["-v", "error", "-select_streams", "a", "-show_entries"])
            .args(["stream=duration", "-of", "csv=p=0"])
            .arg(&path)
            .stdin(Stdio::null()));
        let seconds: f64 = printed.trim().parse().unwrap();
        let expected = f64::from(sound_ticks) / 90_000.0;
        assert!((seconds - expected).abs() < 0.1, "{standard}: {seconds} s");
    }
}

/// Authors a disc of one titleset whose first menu holds a still over its sound into
/// `root` (as `root/VIDEO_TS`), and gives the held VOB:
///
/// - menu 1 holds the still over the sound with two buttons, the first linking to menu
///   3 and the second to menu 2, in one cell with a still of 2 s, and then links to
///   menu 2;
/// - menus 2 and 3 show the still alone and stay on it;
/// - the root menu links to menu 1, and first play jumps to it.
fn held_disc(root: &Path, standard: VideoStandard, m: &HeldMedia) -> MuxedVob {
    let overlay = overlay(standard);
    let held = MuxedVob::mux_held(&MotionStreams {
        standard,
        video: &m.video,
        audio: &m.sound,
        overlay: Some(&overlay),
    })
    .unwrap();
    let plain = MuxedVob::mux_held(&MotionStreams {
        standard,
        video: &m.video,
        audio: &[],
        overlay: None,
    })
    .unwrap();
    let commands: [NavCommand; 2] = [Link::Pgc(3).into(), Link::Pgc(2).into()];
    let dir = root.join("VIDEO_TS");
    fs::create_dir_all(&dir).unwrap();
    let (menu_at, menu_vobus, menu_sectors) = write_domain(
        &dir.join("VTS_01_0.VOB"),
        &[(&held, &commands), (&plain, &[])],
    );
    let (_, title_vobus, title_sectors) = write_domain(&dir.join("VTS_01_1.VOB"), &[(&plain, &[])]);
    let still = |vob: &MuxedVob, id, at| Pgc {
        entry: None,
        pre: Vec::new(),
        post: Vec::new(),
        cell_commands: Vec::new(),
        cells: vec![cell(vob, id, at, STILL_FOREVER)],
        palette: vob.vob().palette,
        go_up: 0,
    };
    let menu = Pgc {
        entry: None,
        pre: vec![Instruction::SelectButton(Operand::Constant(1)).into()],
        post: vec![Link::Pgc(2).into()],
        cell_commands: Vec::new(),
        cells: vec![cell(&held, 1, menu_at[0], 2)],
        palette: held.vob().palette,
        go_up: 0,
    };
    let mut title = still(&plain, 1, 0);
    title.cells[0].still_time = 0;
    title.post = vec![
        Instruction::Call {
            target: CallTarget::TitlesetMenu(MenuKind::Root),
            resume_cell: 1,
        }
        .into(),
    ];
    let layout = VideoTsLayout {
        standard,
        provider: PROVIDER.to_owned(),
        first_play: vec![
            Instruction::Jump(Target::TitlesetMenu {
                titleset: 1,
                title: 1,
                menu: MenuKind::Root,
            })
            .into(),
        ],
        manager_menus: Vec::new(),
        titlesets: vec![TitlesetLayout {
            menus: Domain {
                pgcs: vec![
                    menu,
                    still(&plain, 2, menu_at[1]),
                    still(&plain, 2, menu_at[1]),
                    Pgc::commands(Some(MenuKind::Root), vec![Link::Pgc(1).into()]),
                ],
                vob_sectors: menu_sectors,
                vobus: menu_vobus,
                streams: Streams {
                    audio: true,
                    subpicture: true,
                },
            },
            titles: Domain {
                pgcs: vec![title],
                vob_sectors: title_sectors,
                vobus: title_vobus,
                streams: Streams::default(),
            },
        }],
    };
    write(&layout).unwrap().write_to(&dir).unwrap();
    held
}

#[test]
fn a_still_held_over_its_sound_plays_as_a_menu_in_libdvdnav() {
    for standard in VideoStandard::ALL {
        let Some(m) = held_media(&format!("ld-dvd-held-disc-{standard}"), standard) else {
            return;
        };
        let Some(motion) = compile_motion(m.dir.path()) else {
            return;
        };
        let root = m.dir.join("disc");
        let held = held_disc(&root, standard, &m);
        let navs = held.navs().len();
        let play = |presses: &[(usize, &str)]| -> Vec<String> {
            let output = m.dir.join("played.txt");
            let mut command = Command::new(&motion);
            command.arg(&root).arg(&output);
            for (nav, key) in presses {
                command.arg(nav.to_string()).arg(key);
            }
            let printed = run(&mut command);
            assert!(!printed.contains("CHECK_VALUE"), "{standard}: {printed}");
            let lines: Vec<String> = fs::read_to_string(&output)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect();
            assert!(!lines.iter().any(|l| l.starts_with("error")), "{lines:?}");
            lines
        };
        // NAV packs of menu 1: the buttons, the selected one, the start and end time.
        let menu_navs = |lines: &[String]| -> Vec<[u32; 4]> {
            lines
                .iter()
                .filter_map(|l| {
                    let w: Vec<&str> = l.split(' ').collect();
                    (w[0] == "nav" && w[3] == "1")
                        .then(|| [5, 7, 9, 10].map(|i| w[i].parse().unwrap()))
                })
                .collect()
        };

        // Left alone: every NAV pack is read with both buttons, the VOBUs follow each
        // other for the length of the sound, and only then the still of 2 s and the
        // post command to menu 2.
        let lines = play(&[]);
        let shown = menu_navs(&lines);
        assert_eq!(shown.len(), navs, "{standard}: {lines:?}");
        assert!(shown.iter().all(|s| s[0] == 2 && s[1] == 1), "{lines:?}");
        assert!(shown.windows(2).all(|w| w[0][3] == w[1][2]), "{lines:?}");
        let ticks = shown[navs - 1][3] - shown[0][2];
        let sound_ticks = u32::try_from(m.sound.len() / 512).unwrap() * 2880;
        assert!(
            ticks >= sound_ticks && ticks < sound_ticks + frame_ticks(standard),
            "{standard}: {ticks} ticks"
        );
        let packs: Vec<Vec<u32>> = lines
            .iter()
            .filter(|l| l.starts_with("packs"))
            .map(|l| l.split(' ').skip(1).map(|n| n.parse().unwrap()).collect())
            .collect();
        let audio_packs = u32::try_from(m.sound.len().div_ceil(2048 - 30)).unwrap();
        assert!(packs[0][0] > 0 && packs[0][1] >= audio_packs, "{packs:?}");
        let order: Vec<&String> = lines
            .iter()
            .filter(|l| l.starts_with("cell") || l.starts_with("still"))
            .collect();
        assert_eq!(
            order,
            ["cell 1 1 1", "still 1 2", "cell 1 2 1", "still 2 255"],
            "{standard}"
        );
        let last_nav = lines
            .iter()
            .rposition(|l| l.starts_with("nav") && l.contains(" pgc 1 "));
        let still = lines.iter().position(|l| l == "still 1 2");
        assert!(last_nav < still, "{lines:?}");

        // Moved to the second button and pressed half way through the sound: menu 2,
        // before the sound ends.
        let half = navs / 2;
        let lines = play(&[(3, "Down"), (half, "Enter")]);
        let shown = menu_navs(&lines);
        assert_eq!(shown.len(), half, "{standard}: {lines:?}");
        assert_eq!(shown[half - 1][1], 2, "the second button selected");
        assert_eq!(
            lines.last().unwrap(),
            "still 2 255",
            "{standard}: {lines:?}"
        );
        assert!(!lines.contains(&"still 1 2".to_owned()));

        // The first button, pressed near the end of the sound: menu 3.
        let lines = play(&[(navs - 1, "Enter")]);
        assert_eq!(
            lines.last().unwrap(),
            "still 3 255",
            "{standard}: {lines:?}"
        );
    }
}

#[test]
fn the_bytes_of_a_still_held_over_its_sound_count_as_sound() {
    let standard = VideoStandard::Pal;
    let Some(m) = held_media("ld-dvd-held-bytes", standard) else {
        return;
    };
    let root = m.dir.join("disc");
    let held = held_disc(&root, standard, &m);
    let bytes = video_ts_bytes(&root.join("VIDEO_TS")).unwrap();
    let menu = |menu| MenuRef { titleset: 1, menu };

    // Menu 1's cell is the held VOB: its sound in packs of their own, after one
    // picture.
    let held_bytes = &bytes.menus[&menu(1)];
    assert_eq!(
        held_bytes.total(),
        u64::from(held.vob().sectors) * SECTOR as u64
    );
    assert_eq!(held_bytes.of(PackKind::Padding), 0, "{held_bytes:?}");
    assert!(
        held_bytes.of(PackKind::Audio) >= 10 * 16_000,
        "{held_bytes:?}"
    );
    assert!(
        held_bytes.of(PackKind::Audio) > held_bytes.total() / 2,
        "{held_bytes:?}"
    );
    assert!(held_bytes.of(PackKind::Video) > 0, "{held_bytes:?}");
    assert_eq!(
        held_bytes.of(PackKind::Nav),
        held.navs().len() as u64 * 2048
    );
    assert!(held_bytes.of(PackKind::Subpicture) > 0, "{held_bytes:?}");

    // Menus 2 and 3 play the same VOB: it counts once, for menu 2. The title's VOB
    // and the root menu's chain of commands are no menu's.
    assert!(bytes.menus[&menu(2)].total() > 0);
    assert!(!bytes.menus.contains_key(&menu(3)));
    assert!(!bytes.menus.contains_key(&menu(4)));
    assert_eq!(bytes.rest.total(), bytes.menus[&menu(2)].total());
    let vob = |name: &str| {
        fs::metadata(root.join("VIDEO_TS").join(name))
            .unwrap()
            .len()
    };
    assert_eq!(bytes.menu_vobs, [vob("VTS_01_0.VOB")]);
    assert_eq!(bytes.vobs(), vob("VTS_01_0.VOB") + vob("VTS_01_1.VOB"));
    let ifos = [
        "VIDEO_TS.IFO",
        "VIDEO_TS.BUP",
        "VTS_01_0.IFO",
        "VTS_01_0.BUP",
    ];
    assert_eq!(
        bytes.files,
        bytes.vobs() + ifos.iter().map(|f| vob(f)).sum::<u64>()
    );
    assert_eq!(video_ts_size(&root.join("VIDEO_TS")).unwrap(), bytes.files);
}
