//! `debug sound-trial`: writes a small disc of synthetic media to try on players a
//! still held over its sound in VOBUs of sound only (`MuxedVob::mux_held`), with its
//! buttons live while the sound plays.
//!
//! The disc has one titleset. Its first menu holds colour bars over 20 s of a tone that
//! changes pitch each second, with two buttons: the first (an arrow up) goes to the
//! second menu, the second (a ring) starts the first menu again. After the tone the
//! first menu stays on its picture until a button is pressed. The second menu is a
//! plain still, a grey ramp, with one button (an arrow left) back to the first. First
//! play goes to the first menu. Nothing comes from the game.

use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use image::{Rgb, RgbImage};
use ld_cache::{Cache, ExternalTool};
use ld_compile::nav::{CallTarget, Instruction, Link, MenuKind, Target};
use ld_compile::{NavCommand, Operand};
use ld_dvd::ifo::{
    Cell, Domain, PROVIDER, Pgc, SECTOR, STILL_FOREVER, Streams, TitlesetLayout, VideoTsLayout,
    write,
};
use ld_dvd::{MotionStreams, MuxedVob};
use ld_ir::{ButtonHint, VideoStandard};
use ld_media::{
    Held, MOVIE_QUANTISER, OutputRect, Overlay, OverlayButton, Sound, encode_held, encode_sound,
};
use ld_udf::{GenisoimageWriter, ImageWriter};

use crate::pipeline::SOURCE_DATE_EPOCH;
use crate::tools::Tools;

/// How long the first menu's tone lasts, in seconds.
const TONE_SECONDS: u32 = 20;

/// The sample rate of the tone, as a sound resource has it.
const TONE_RATE: u32 = 22_050;

/// Writes the trial disc of each of `standards` to
/// `work/debug/sound-trial/<standard>/`: its `VIDEO_TS` and `trial.iso`. The media and
/// the image are made through a cache of their own there.
pub fn sound_trial(tools: &Tools, work: &Path, standards: &[VideoStandard]) -> Result<()> {
    let ffmpeg = tools.get("ffmpeg")?;
    let genisoimage = tools.get("genisoimage")?;
    let out = work.join("debug/sound-trial");
    let cache = Cache::new(out.join("cache"));
    let sound =
        encode_sound(&cache, &ffmpeg, Sound::Wave(&tone())).context("cannot encode the tone")?;
    let sound =
        fs::read(&sound.path).with_context(|| format!("cannot read {}", sound.path.display()))?;
    for &standard in standards {
        let dir = out.join(standard.name());
        if dir.exists() {
            fs::remove_dir_all(&dir).with_context(|| format!("cannot remove {}", dir.display()))?;
        }
        let video_ts = dir.join("VIDEO_TS");
        fs::create_dir_all(&video_ts)
            .with_context(|| format!("cannot create {}", video_ts.display()))?;
        write_disc(&cache, &ffmpeg, standard, &sound, &video_ts)?;
        let writer = GenisoimageWriter::new(cache.clone(), genisoimage.clone(), SOURCE_DATE_EPOCH)?;
        let image = writer
            .write_image(&video_ts)
            .context("cannot write the disc image")?;
        let iso = dir.join("trial.iso");
        fs::copy(&image.path, &iso).with_context(|| format!("cannot write {}", iso.display()))?;
        let size = fs::metadata(&iso)
            .with_context(|| format!("cannot read {}", iso.display()))?
            .len();
        println!(
            "{standard}: {} and {} ({:.1} MB)",
            video_ts.display(),
            iso.display(),
            size as f64 / 1e6
        );
    }
    Ok(())
}

/// The tone: a sine at half of full scale, 440 Hz and 660 Hz by turns each second, as a
/// RIFF WAVE file, 16-bit mono.
fn tone() -> Vec<u8> {
    let samples: Vec<i16> = (0..TONE_SECONDS * TONE_RATE)
        .map(|i| {
            let pitch = if (i / TONE_RATE).is_multiple_of(2) {
                440.0
            } else {
                660.0
            };
            let t = f64::from(i) / f64::from(TONE_RATE);
            (16_000.0 * (2.0 * PI * pitch * t).sin()) as i16
        })
        .collect();
    let data = u32::try_from(samples.len() * 2).expect("a short tone");
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&TONE_RATE.to_le_bytes());
    out.extend_from_slice(&(TONE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Colour bars, at a card's size.
fn bars() -> RgbImage {
    const COLOURS: [[u8; 3]; 7] = [
        [180, 180, 180],
        [180, 180, 16],
        [16, 180, 180],
        [16, 180, 16],
        [180, 16, 180],
        [180, 16, 16],
        [16, 16, 180],
    ];
    RgbImage::from_fn(544, 332, |x, _| Rgb(COLOURS[(x * 7 / 544) as usize]))
}

/// A grey ramp from left to right, at a card's size.
fn ramp() -> RgbImage {
    RgbImage::from_fn(544, 332, |x, _| {
        let v = (16 + x * 219 / 543) as u8;
        Rgb([v, v, v])
    })
}

/// A button in the middle band of the frame, from `left` to `right`.
fn button(number: u32, left: u32, right: u32, hint: ButtonHint, other: u32) -> OverlayButton {
    OverlayButton {
        number,
        rect: OutputRect {
            left,
            top: 160,
            right,
            bottom: 320,
        },
        hint,
        up: number,
        down: number,
        left: other,
        right: other,
    }
}

/// The picture encoded as a clip of one frame.
fn held(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    standard: VideoStandard,
    picture: &RgbImage,
) -> Result<Vec<u8>> {
    let clip = encode_held(
        cache,
        ffmpeg,
        &Held {
            picture,
            frames: 1,
            standard,
            quantiser: MOVIE_QUANTISER,
        },
    )
    .context("cannot encode a picture")?;
    fs::read(&clip.path).with_context(|| format!("cannot read {}", clip.path.display()))
}

/// The cell that plays `vob`, VOB `vob_id` of its domain from sector `first`.
fn cell(vob: &MuxedVob, vob_id: u16, first: u32, still_time: u8) -> Cell {
    let v = vob.vob();
    Cell {
        vob_id,
        cell_id: 1,
        first_sector: first,
        last_vobu_start: first + v.vobus.last().expect("a VOBU"),
        last_sector: first + v.sectors - 1,
        frames: v.frames,
        still_time,
        command: 0,
    }
}

/// A program chain of one cell, with `pre` and `post` commands.
fn chain(
    vob: &MuxedVob,
    vob_id: u16,
    first: u32,
    pre: Vec<NavCommand>,
    post: Vec<NavCommand>,
) -> Pgc {
    Pgc {
        entry: None,
        pre,
        post,
        cell_commands: Vec::new(),
        cells: vec![cell(vob, vob_id, first, STILL_FOREVER)],
        palette: vob.vob().palette,
        go_up: 0,
    }
}

/// Writes the VOBs of a domain, each with its button commands, into `path`, and gives
/// each one's first sector, the domain's VOBUs and its length.
fn write_domain(
    path: &Path,
    vobs: &[(&MuxedVob, &[NavCommand])],
) -> Result<(Vec<u32>, Vec<u32>, u32)> {
    let mut bytes = Vec::new();
    let mut firsts = Vec::new();
    let mut vobus = Vec::new();
    for (&(vob, commands), id) in vobs.iter().zip(1..) {
        let first = u32::try_from(bytes.len() / SECTOR)?;
        firsts.push(first);
        vobus.extend(vob.vob().vobus.iter().map(|v| first + v));
        bytes.extend(vob.placed(first, id, commands)?);
    }
    fs::write(path, &bytes).with_context(|| format!("cannot write {}", path.display()))?;
    Ok((firsts, vobus, u32::try_from(bytes.len() / SECTOR)?))
}

/// Writes the trial disc's `VIDEO_TS` for `standard` into `dir`.
fn write_disc(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    standard: VideoStandard,
    sound: &[u8],
    dir: &Path,
) -> Result<()> {
    let bars = held(cache, ffmpeg, standard, &bars())?;
    let ramp = held(cache, ffmpeg, standard, &ramp())?;
    let first_overlay = Overlay::new(
        standard,
        vec![
            button(1, 80, 340, ButtonHint::Forward, 2),
            button(2, 380, 640, ButtonHint::Use, 1),
        ],
    )?;
    let second_overlay = Overlay::new(standard, vec![button(1, 230, 490, ButtonHint::Left, 1)])?;
    let trial = MuxedVob::mux_held(&MotionStreams {
        standard,
        video: &bars,
        audio: sound,
        overlay: Some(&first_overlay),
    })?;
    let second = MuxedVob::mux_held(&MotionStreams {
        standard,
        video: &ramp,
        audio: &[],
        overlay: Some(&second_overlay),
    })?;
    let plain = MuxedVob::mux_held(&MotionStreams {
        standard,
        video: &ramp,
        audio: &[],
        overlay: None,
    })?;
    let first_commands: [NavCommand; 2] = [Link::Pgc(2).into(), Link::Pgc(1).into()];
    let second_commands: [NavCommand; 1] = [Link::Pgc(1).into()];
    let (menu_at, menu_vobus, menu_sectors) = write_domain(
        &dir.join("VTS_01_0.VOB"),
        &[(&trial, &first_commands), (&second, &second_commands)],
    )?;
    let (_, title_vobus, title_sectors) =
        write_domain(&dir.join("VTS_01_1.VOB"), &[(&plain, &[])])?;

    let select_first = || vec![Instruction::SelectButton(Operand::Constant(1)).into()];
    let mut title = chain(&plain, 1, 0, Vec::new(), Vec::new());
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
                    chain(&trial, 1, menu_at[0], select_first(), Vec::new()),
                    chain(&second, 2, menu_at[1], select_first(), Vec::new()),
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
    write(&layout)?
        .write_to(dir)
        .with_context(|| format!("cannot write the IFOs in {}", dir.display()))
}
