//! The native menu VOB muxer, read back with a demuxer of the test's own: the packs and
//! their clocks, the streams, and the NAV pack's highlight and search information.
//! Then a whole disc authored natively with the pinned ffmpeg's stills, built twice and
//! read back with the IFO reader and, where it is installed, ffprobe. Those last checks
//! are skipped, with a message, where ffmpeg is not installed.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::process::{Command, Stdio};

use common::{menu_rects, nav_buttons, picture, ring, ring_program, scratch, tool};
use ld_cache::Cache;
use ld_compile::nav::{Instruction, Link};
use ld_compile::{MenuRef, NavCommand};
use ld_dvd::ifo::{SECTOR, read};
use ld_dvd::{DiscMedia, MAX_BUTTONS, MuxError, MuxedVob, STILL_PTS, VobStreams, author_native};
use ld_ir::{ButtonHint, VideoStandard};
use ld_media::{OutputRect, Overlay, OverlayButton, decode_spu, encode_silence};

fn be16(b: &[u8], at: usize) -> u32 {
    u32::from(u16::from_be_bytes([b[at], b[at + 1]]))
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// A PTS or the base of an SCR, from its five bytes.
fn timestamp(b: &[u8]) -> u64 {
    (u64::from(b[0] & 0x0e) << 29)
        | (u64::from(b[1]) << 22)
        | (u64::from(b[2] >> 1) << 15)
        | (u64::from(b[3]) << 7)
        | u64::from(b[4] >> 1)
}

/// What the demuxer finds in a VOB.
#[derive(Debug, Default)]
struct Demuxed {
    /// The SCR of each pack, in 27 MHz ticks.
    scrs: Vec<u64>,
    /// The payload of each stream, by stream ID and, in private stream 1, sub-stream
    /// ID (0 for other streams), with the PTS of its first packet.
    streams: BTreeMap<(u8, u8), (Option<u64>, Vec<u8>)>,
    /// The first pack of each stream.
    first_pack: BTreeMap<(u8, u8), usize>,
    /// The NAV packs.
    navs: Vec<usize>,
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
        assert_eq!(pack[10..13], [0x01, 0x89, 0xc3], "pack {n}: 10.08 Mbit/s");
        assert_eq!(pack[13], 0xf8, "pack {n}: no pack stuffing");
        let mut at = 14;
        while at < SECTOR {
            assert_eq!(
                pack[at..at + 3],
                [0, 0, 1],
                "pack {n} at {at}: a start code"
            );
            let id = pack[at + 3];
            let length = usize::try_from(be16(pack, at + 4)).unwrap();
            let body = &pack[at + 6..at + 6 + length];
            match id {
                0xbb => assert_eq!(at, 14, "pack {n}: the system header first"),
                0xbf => {
                    if body[0] == 0 {
                        out.navs.push(n);
                    }
                }
                0xbe => assert!(body.iter().all(|&b| b == 0xff), "pack {n}: padding"),
                0xe0 | 0xbd => {
                    assert_eq!(body[0] & 0xc0, 0x80, "pack {n}: an MPEG-2 PES header");
                    let header = usize::from(body[2]);
                    let fields = &body[3..3 + header];
                    let pts = (body[1] & 0x80 != 0).then(|| timestamp(fields));
                    let mut payload = &body[3 + header..];
                    let sub = if id == 0xbd {
                        let sub = payload[0];
                        // AC-3 has 3 more bytes: frames and the first access unit.
                        payload = &payload[if sub == 0x80 { 4 } else { 1 }..];
                        sub
                    } else {
                        0
                    };
                    let key = (id, sub);
                    out.first_pack.entry(key).or_insert(n);
                    let stream = out.streams.entry(key).or_insert((pts, Vec::new()));
                    stream.1.extend(payload);
                }
                _ => panic!("pack {n}: stream {id:#x}"),
            }
            at += 6 + length;
        }
        assert_eq!(at, SECTOR, "pack {n}: packets fill the pack");
    }
    out
}

fn overlay(standard: VideoStandard) -> Overlay {
    let button = |number, left, right, hint, other| OverlayButton {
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
        left: other,
        right: other,
    };
    Overlay::new(
        standard,
        vec![
            button(2, 300, 680, ButtonHint::Forward, 1),
            button(1, 40, 300, ButtonHint::Left, 2),
        ],
    )
    .unwrap()
}

/// A stand-in for an encoded still: a sequence header, `size` bytes in all, and the
/// sequence end code.
fn video(size: usize) -> Vec<u8> {
    let mut v: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
    v[..4].copy_from_slice(&[0, 0, 1, 0xb3]);
    let end = v.len() - 4;
    v[end..].copy_from_slice(&[0, 0, 1, 0xb7]);
    v
}

fn link(menu: u16) -> NavCommand {
    Instruction::Link(Link::Pgc(menu)).into()
}

#[test]
fn a_muxed_menu_holds_its_streams_and_buttons_in_whole_packs() {
    let audio: Vec<u8> = (0..768).map(|i| (i % 13) as u8).collect();
    for standard in VideoStandard::ALL {
        let overlay = overlay(standard);
        let subpicture = overlay.subpicture().unwrap();
        // Sizes that fill the last video pack exactly, leave it a gap too small for a
        // padding packet, or leave a padding packet.
        for size in [100_000, 2017 + 2025 * 3, 2017 + 2025 * 3 - 3, 2_000] {
            let video = video(size);
            let streams = VobStreams {
                standard,
                video: &video,
                audio: &audio,
                overlay: Some(&overlay),
            };
            let muxed = MuxedVob::mux(&streams).unwrap();
            let commands = [link(7), link(9)];
            let vob = muxed.placed(40, 3, &commands).unwrap();
            assert_eq!(MuxedVob::mux(&streams).unwrap(), muxed, "deterministic");
            assert_eq!(vob.len(), muxed.vob().sectors as usize * SECTOR);
            assert_eq!(muxed.vob().vobus, [0]);
            assert_eq!(muxed.vob().frames, 1);
            assert_eq!(muxed.vob().palette, subpicture.palette);

            let d = demux(&vob);
            assert_eq!(d.navs, [0], "{standard} {size}: one VOBU");
            assert!(d.scrs.windows(2).all(|w| w[0] < w[1]), "SCRs rise");
            let last_arrival = *d.scrs.last().unwrap() / 300;
            let pts = u64::from(STILL_PTS);
            assert!(last_arrival < pts, "every pack arrives before it is shown");
            assert_eq!(d.streams[&(0xe0, 0)], (Some(pts), video.clone()));
            assert_eq!(d.streams[&(0xbd, 0x80)], (Some(pts), audio.clone()));
            assert_eq!(
                d.streams[&(0xbd, 0x20)],
                (Some(pts), subpicture.spu.clone())
            );
            assert_eq!(d.streams.len(), 3);
            let spu = decode_spu(&d.streams[&(0xbd, 0x20)].1).unwrap();
            assert_eq!(spu.area, subpicture.area);

            // The NAV pack.
            let nav = &vob[..SECTOR];
            let pci = &nav[45..45 + 979];
            let dsi = &nav[1031..];
            let frame = if standard == VideoStandard::Pal {
                3600
            } else {
                3003
            };
            let rate = if standard == VideoStandard::Pal {
                0x40
            } else {
                0xc0
            };
            assert_eq!(be32(pci, 0), 40, "nv_pck_lbn");
            assert_eq!(be32(pci, 0x0c), STILL_PTS);
            assert_eq!(be32(pci, 0x10), STILL_PTS + frame);
            assert_eq!(be32(pci, 0x14), STILL_PTS + frame);
            assert_eq!(pci[0x18..0x1c], [0, 0, 0, rate]);
            let hli = &pci[0x60..];
            assert_eq!(be16(hli, 0), 1, "new highlights");
            assert_eq!(be32(hli, 2), STILL_PTS);
            assert_eq!((be32(hli, 6), be32(hli, 10)), (u32::MAX, u32::MAX));
            assert_eq!(be16(hli, 14), 0x1000, "one button group");
            assert_eq!(hli[17..19], [2, 2]);
            assert_eq!(be32(hli, 22), subpicture.highlight.pci());
            assert_eq!(be32(hli, 26), subpicture.select.pci());
            assert!(hli[30..46].iter().all(|&b| b == 0));
            // In number order, with inclusive ends, colour 1 and the neighbours.
            assert_eq!(
                nav_buttons(&vob),
                [vec![[40, 299, 100, 299], [300, 679, 100, 299]]]
            );
            for (i, command) in commands.iter().enumerate() {
                let e = &hli[46 + 18 * i..];
                assert_eq!(e[0] >> 6, 1, "colour 1");
                let n = u8::try_from(i + 1).unwrap();
                assert_eq!(e[6..10], [n, n, 3 - n, 3 - n], "neighbours");
                let bytes: [u8; 8] = e[10..18].try_into().unwrap();
                assert_eq!(NavCommand::decode(bytes).unwrap(), *command);
            }
            assert!(hli[46 + 36..46 + 18 * MAX_BUTTONS].iter().all(|&b| b == 0));

            let video_packs = d.first_pack[&(0xbd, 0x80)] - 1;
            let last = muxed.vob().sectors - 1;
            assert_eq!(be32(dsi, 0x04), 40, "nv_pck_lbn");
            assert_eq!(be32(dsi, 0x08), last, "vobu_ea");
            for k in 0..3 {
                assert_eq!(be32(dsi, 0x0c + 4 * k) as usize, video_packs, "ref_ea");
            }
            assert_eq!(be16(dsi, 0x18), 3, "vob_idn");
            assert_eq!(dsi[0x1b], 1, "c_idn");
            assert_eq!(dsi[0x1c..0x20], [0, 0, 0, rate]);
            assert_eq!(
                (be32(dsi, 0x2c), be32(dsi, 0x30)),
                (STILL_PTS, STILL_PTS + frame)
            );
            let sri = &dsi[0xea..];
            assert_eq!(be32(sri, 0), 0xbfff_ffff);
            assert_eq!(be32(sri, 80), 0x3fff_ffff, "no next VOBU");
            assert_eq!(be32(sri, 84), 0x3fff_ffff, "no previous VOBU");
            assert_eq!(be32(sri, 164), 0xbfff_ffff);
            assert_eq!(be16(dsi, 0x192) as usize, d.first_pack[&(0xbd, 0x80)]);
            assert_eq!(be32(dsi, 0x1a2), 0x7fff_ffff);

            // Placed elsewhere, only the addresses and commands change.
            let other = muxed.placed(0, 1, &[link(1), link(1)]).unwrap();
            let differ: Vec<usize> = (0..vob.len()).filter(|&i| vob[i] != other[i]).collect();
            assert!(differ.iter().all(|&i| i < SECTOR), "{differ:?}");
        }
    }
}

#[test]
fn a_title_has_no_subpicture_or_highlights() {
    let video = video(30_000);
    let muxed = MuxedVob::mux(&VobStreams {
        standard: VideoStandard::Ntsc,
        video: &video,
        audio: &[0x0b, 0x77, 0, 0],
        overlay: None,
    })
    .unwrap();
    let vob = muxed.placed(0, 1, &[]).unwrap();
    let d = demux(&vob);
    assert_eq!(
        d.streams.keys().copied().collect::<Vec<_>>(),
        [(0xbd, 0x80), (0xe0, 0)]
    );
    assert!(vob[45 + 0x60..45 + 979].iter().all(|&b| b == 0), "no HLI");
    assert_eq!(be32(&vob, 1031 + 0x1a2), 0, "no subpicture");
    assert_eq!(muxed.vob().palette, [ld_media::PALETTE_BLACK; 16]);
}

#[test]
fn what_a_nav_pack_cannot_hold_is_refused() {
    let standard = VideoStandard::Pal;
    let overlay = overlay(standard);
    let audio = [0u8; 768];
    let streams = |video: &'static [u8], audio| VobStreams {
        standard,
        video,
        audio,
        overlay: Some(&overlay),
    };
    let big = Box::leak(vec![0u8; 229_377].into_boxed_slice());
    assert_eq!(
        MuxedVob::mux(&streams(big, &audio)),
        Err(MuxError::VideoTooLarge(229_377))
    );
    let audio_big = [0u8; 2100];
    assert_eq!(
        MuxedVob::mux(&streams(&[0; 10], &audio_big)),
        Err(MuxError::AudioTooLarge(2100))
    );
    let muxed = MuxedVob::mux(&streams(&[0; 10], &audio)).unwrap();
    assert_eq!(
        muxed.placed(0, 1, &[link(1)]),
        Err(MuxError::Commands {
            buttons: 2,
            commands: 1
        })
    );

    let many: Vec<OverlayButton> = (1..=37)
        .map(|n| OverlayButton {
            number: n,
            rect: OutputRect {
                left: 10 * n,
                top: 100,
                right: 10 * n + 8,
                bottom: 120,
            },
            hint: ButtonHint::Other,
            up: n,
            down: n,
            left: n,
            right: n,
        })
        .collect();
    let many = Overlay::new(standard, many).unwrap();
    assert_eq!(
        MuxedVob::mux(&VobStreams {
            overlay: Some(&many),
            ..streams(&[0; 10], &audio)
        }),
        Err(MuxError::TooManyButtons(37))
    );
}

#[test]
fn a_ring_authored_natively_builds_the_same_twice_and_reads_back() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    for standard in VideoStandard::ALL {
        let program = ring_program(5, 200, standard);
        let mut built = Vec::new();
        for run in ["a", "b"] {
            let dir = scratch(&format!("native-{standard}-{run}"));
            let cache = Cache::new(dir.join("cache"));
            let disc = ring(5);
            let stills = disc
                .scenes
                .iter()
                .map(|s| {
                    let e = ld_media::encode_still(&cache, &ffmpeg, &picture(s.id.0), standard)
                        .unwrap();
                    (s.still, e.path)
                })
                .collect();
            let media = DiscMedia::new(&disc, stills);
            let silence = fs::read(encode_silence(&cache, &ffmpeg).unwrap().path).unwrap();
            let video_ts = dir.join("VIDEO_TS");
            fs::create_dir(&video_ts).unwrap();
            let native = author_native(&video_ts, &program, &media, &silence).unwrap();
            let files: BTreeMap<String, Vec<u8>> = ld_cache::fs::sorted_dir_entries(&video_ts)
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e.file_name().into_string().unwrap(),
                        fs::read(e.path()).unwrap(),
                    )
                })
                .collect();
            built.push((native, files, dir));
        }
        let (native, files, dir) = &built[0];
        assert!(
            *files == built[1].1,
            "{standard}: two builds, the same bytes"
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
            ]
        );
        let layout = read(&files["VIDEO_TS.IFO"], &[files["VTS_01_0.IFO"].clone()]).unwrap();
        assert_eq!(layout, native.layout);

        // Each menu's VOB is where its cell says, with its own NAV pack and buttons.
        let menus = &files["VTS_01_0.VOB"];
        let d = demux(menus);
        let pgcs = &native.layout.titlesets[0].menus.pgcs;
        let starts: Vec<usize> = pgcs[..5]
            .iter()
            .map(|p| p.cells[0].first_sector as usize)
            .collect();
        assert_eq!(d.navs, starts, "{standard}");
        assert_eq!(
            native.layout.titlesets[0].menus.vobus,
            starts
                .iter()
                .map(|&s| u32::try_from(s).unwrap())
                .collect::<Vec<_>>()
        );
        assert_eq!(nav_buttons(menus), menu_rects(&program, 1));
        for (m, &start) in (1u16..).zip(&starts) {
            let nav = &menus[start * SECTOR..];
            assert_eq!(be32(nav, 45) as usize, start, "menu {m}: nv_pck_lbn");
            assert_eq!(be16(nav, 1031 + 0x18), u32::from(m), "menu {m}: vob_idn");
            let at = MenuRef {
                titleset: 1,
                menu: u32::from(m),
            };
            for (i, command) in native.buttons[&at].iter().enumerate() {
                let e = 45 + 0x60 + 46 + 18 * i + 10;
                let bytes: [u8; 8] = nav[e..e + 8].try_into().unwrap();
                assert_eq!(NavCommand::decode(bytes).unwrap(), *command, "menu {m}");
            }
        }
        let title = demux(&files["VTS_01_1.VOB"]);
        assert_eq!(title.navs, [0]);
        assert!(!title.streams.contains_key(&(0xbd, 0x20)));

        // ffprobe sees the NAV packets, one still, the silence and the subpicture.
        #[allow(
            clippy::disallowed_methods,
            reason = "the test looks ffprobe up like the CLI looks up tools"
        )]
        let search_path = std::env::var_os("PATH").unwrap_or_default();
        let Some(ffprobe) = ld_cache::tools::find_in_path("ffprobe", &search_path) else {
            eprintln!("ffprobe is not installed; the VOBs are not probed");
            continue;
        };
        let first_menu = dir.join("menu1.vob");
        fs::write(&first_menu, &menus[..starts[1] * SECTOR]).unwrap();
        let output = Command::new(ffprobe)
            .args([
                "-v",
                "error",
                "-of",
                "json",
                "-show_streams",
                "-count_frames",
            ])
            .arg(&first_menu)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut streams: Vec<(String, String)> = info["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["codec_name"].as_str().unwrap().to_owned(),
                    s["nb_read_frames"].as_str().unwrap_or("").to_owned(),
                )
            })
            .collect();
        streams.sort();
        assert_eq!(
            streams,
            [
                ("ac3".to_owned(), "1".to_owned()),
                ("dvd_nav_packet".to_owned(), String::new()),
                ("dvd_subtitle".to_owned(), "1".to_owned()),
                ("mpeg2video".to_owned(), "1".to_owned()),
            ],
            "{standard}"
        );
    }
}
