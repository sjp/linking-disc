//! Motion VOBs: a clip, its sound and the highlight subpicture muxed into VOBUs of one
//! or more GOPs each.
//!
//! [`MuxedVob::mux_motion`] reads the clip's pictures (an MPEG-2 elementary stream as
//! the clip stage writes it, `ld_media::encode_clip`) and the sound's AC-3 frames (as
//! the sound stage writes them, `ld_media::encode_sound`) and muxes them:
//!
//! - **VOBUs.** A VOBU starts at a GOP (its sequence header) and holds whole GOPs: a
//!   GOP starts a new VOBU once the VOBU before it lasts at least 0.4 s. With the
//!   clips' GOPs of at most 15 or 18 frames (0.6 s) a VOBU is one GOP, or a GOP
//!   shorter than 0.4 s (cut short by a scene change) and the next, under 1 s together;
//!   only the last VOBU may be shorter than 0.4 s. The video of a VOBU is only its own
//!   GOPs; audio and subpicture packs go wherever their time puts them.
//! - **Closed GOPs.** Only the clip's first GOP has to be closed, and the muxer refuses
//!   a clip whose first GOP is not: a VOB is always played from its start, as one cell,
//!   so the B-pictures that open each later GOP always follow the GOP they refer to.
//!   The clip stage's encoder closes only its first GOP (`+cgop` cannot be combined with
//!   its scene-change detection), which is all a cell needs. A cell that started inside
//!   a clip, or a jump into the middle of one, would need closed GOPs there.
//! - **Timestamps.** Picture `n` in display order shows at `S + n` frames and picture
//!   `k` in coding order is decoded at `S + k - r` frames, where `r` is how far ahead of
//!   its place in display order a picture is coded, at most: 1 with B-pictures, 0
//!   without. Audio frame `i` plays at
//!   `S + i × 2880` ticks (32 ms), so the sound starts with the picture; frames that
//!   would start after the last picture has ended are left out, as the cell ends with
//!   its video. The subpicture shows from `S`. A packet carries the timestamps of the
//!   first picture or audio frame that starts in it.
//! - **Interleaving.** Packs are scheduled one at a time, each carrying the stream whose
//!   next byte is needed soonest (its picture's decoding time, its audio frame's or
//!   subpicture's presentation time), among the streams whose buffer has room for a
//!   pack: 224 KB of video (the VBV buffer), 4 KB of audio and 58 KB of subpicture, as
//!   the system header declares, each picture or frame leaving its buffer when it is
//!   decoded or played. A pack arrives in one pack time at 10.08 Mbit/s after its SCR,
//!   which rises by at least that much from pack to pack and jumps ahead when no buffer
//!   has room. `S`, counted in 90 kHz ticks from 0 at the first pack, starts at
//!   `r + 1` frames; while some byte arrives after it is needed, the streams are muxed
//!   again with `S` later by however late the latest byte was, in whole frames (the
//!   test clips start at two frames, 80 or 67 ms). Past 10 s the clip is refused.
//!
//! [`MuxedVob::mux_held`] muxes the same streams but keeps the whole sound: after the
//! clip's VOBUs, the decoder holds the clip's last picture (the clip ends with a
//! sequence end code) while the rest of the sound plays in **VOBUs of sound only**. A
//! still with sound is a clip of one picture, one closed GOP of one I-frame, followed
//! by such VOBUs.
//!
//! - Each lasts a whole number of frames, about half a second: 12 frames in PAL
//!   (0.48 s), 15 in NTSC (0.5 s). The clip's last VOBU, if shorter, lasts as long (a
//!   still's one VOBU then holds its picture and the sound of its first half second).
//!   The last lasts until the sound ends, rounded up to a whole frame, and the cell's
//!   playback time covers the sound.
//! - Each holds its NAV pack and the audio frames that start playing in its time, its
//!   first audio pack starting with its first frame; no video. The audio before the
//!   first of them goes with the clip's VOBUs, which it does not pass, and the first
//!   starts once the video is all sent. The subpicture goes wherever its time puts it.
//! - Their NAV packs are as below, with no reference pictures (`VOBU_1STREF_EA` to
//!   `VOBU_3RDREF_EA` 0), no next VOBU with video, and the clip's last VOBU as the
//!   previous VOBU with video. The video's start and end time are the clip's, and the
//!   end of the sequence, the clip's end, is in the clip's last VOBU.
//!
//! Each VOBU's NAV pack has, in the PCI, its start and end time, the end of the
//! sequence in the clip's last VOBU, its elapsed time in the cell, and the same
//! highlight information as a still menu's (status 1, new, in the first VOBU and 2, as
//! before, in the others, with every button repeated), shown from `S`; in the DSI, its
//! SCR, its last pack and the last packs of its first three reference pictures, the
//! cell's elapsed time, the VOB's video start and end time, the audio sync address (the
//! pack where the first audio frame playing at or after the VOBU's start begins,
//! backwards with bit 15 set; `0x3fff` if there is none), the subpicture sync address
//! as for a still, and the search information: the next and previous VOBU with video
//! and without, and the VOBU at or after each of the forward times (120 s down to
//! 0.5 s) and at or before each backward time, each as `0x80000000` and its distance in
//! sectors, or "none in the cell". The VOB is one cell.

use ld_ir::VideoStandard;
use ld_media::{Overlay, PALETTE_BLACK};

use super::{
    AC3, DSI, MuxError, MuxedVob, NavPack, PACK_HEADER, PADDING, PCI, PRIVATE_1, SP_SYNCA,
    SRI_END_OF_CELL, SRI_NO_VIDEO, SUBPICTURE, VIDEO, buttons, dsi, frame_ticks, nav_skeleton,
    pack_header_at, pci, pes_header, put_highlights, put16, put32,
};
use crate::NativeVob;
use crate::ifo::{SECTOR, time};

/// What a motion VOB shows.
#[derive(Clone, Copy, Debug)]
pub struct MotionStreams<'a> {
    /// The video standard.
    pub standard: VideoStandard,
    /// The clip: an MPEG-2 elementary stream of the standard's frame rate, starting with
    /// a sequence header and a closed GOP.
    pub video: &'a [u8],
    /// The sound: AC-3 frames at 48 kHz, or nothing.
    pub audio: &'a [u8],
    /// The buttons and their highlights, or `None` for a VOB without buttons.
    pub overlay: Option<&'a Overlay>,
}

/// The time one pack takes to arrive at 10.08 Mbit/s, in 27 MHz ticks, rounded up.
const PACK_TICKS: u64 = 43_886;

/// The bytes of a pack before a PES packet's optional fields: the pack header, the
/// packet's start code and length, and its two flag bytes and header length.
const FIXED: usize = PACK_HEADER + 6 + 3;

/// The buffers of the decoder, in bytes: video (the VBV buffer), audio, subpicture.
const VIDEO_BUFFER: usize = (ld_media::VBV_BUFFER_BITS / 8) as usize;
const AUDIO_BUFFER: usize = 4 * 1024;
const SUBPICTURE_BUFFER: usize = 58 * 1024;

/// P-STD buffer fields of the first packet of each stream in a VOBU.
const PSTD: [u16; 3] = [super::VIDEO_PSTD, super::AUDIO_PSTD, super::SUBPICTURE_PSTD];

/// 90 kHz ticks per AC-3 frame of 1536 samples at 48 kHz.
const AUDIO_FRAME_TICKS: u32 = 2880;

/// The shortest VOBU, in tenths of a second, before the next GOP starts a new one.
const MIN_VOBU_TENTHS: u32 = 4;

/// The frames of a VOBU of sound only: about half a second.
fn sound_vobu_frames(standard: VideoStandard) -> u32 {
    match standard {
        VideoStandard::Pal => 12,
        VideoStandard::Ntsc => 15,
    }
}

/// The search information's times, in half seconds.
const SEARCH_TIMES: [u32; 19] = [
    240, 120, 60, 20, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1,
];

/// AC-3 frame sizes at 48 kHz in 16-bit words, by frame size code over 2.
const AC3_WORDS: [usize; 19] = [
    64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 896, 1024, 1152, 1280,
];

/// The streams, as indices.
const V: usize = 0;
const A: usize = 1;
const S: usize = 2;

/// A picture, an audio frame or a subpicture unit: bytes `start..end` of its stream,
/// its access unit starting at `at`.
#[derive(Clone, Copy, Debug)]
struct Unit {
    start: usize,
    at: usize,
    end: usize,
    /// For a picture, its picture type (1 I, 2 P, 3 B) and whether a GOP starts with it.
    kind: u8,
    gop: bool,
    /// When it is shown and when it leaves the buffer, in frames or ticks as below.
    show: u32,
    decode: u32,
}

/// Reads the clip's pictures in coding order, each with the headers before it, and
/// gives their display order in `show` and coding order in `decode` (frames).
fn pictures(video: &[u8], standard: VideoStandard) -> Result<Vec<Unit>, MuxError> {
    let bad = |what: &str| MuxError::BadVideo(what.to_owned());
    let rate_code = match standard {
        VideoStandard::Pal => 3,
        VideoStandard::Ntsc => 4,
    };
    let mut units: Vec<Unit> = Vec::new();
    // Where the headers before the next picture start, and whether a GOP starts.
    let mut headers: Option<usize> = None;
    let mut gop = false;
    let mut i = 0;
    while i + 3 < video.len() {
        if video[i..i + 3] != [0, 0, 1] {
            i += 1;
            continue;
        }
        let code = video[i + 3];
        if i == 0 {
            if code != 0xb3 {
                return Err(bad("it does not start with a sequence header"));
            }
            if video.get(7).map(|b| b & 0x0f) != Some(rate_code) {
                return Err(bad("its frame rate is not the standard's"));
            }
        }
        match code {
            0xb3 | 0xb8 => {
                headers.get_or_insert(i);
                if code == 0xb8 {
                    gop = true;
                    let closed = video.get(i + 7).is_some_and(|b| b & 0x40 != 0);
                    if units.is_empty() && !closed {
                        return Err(MuxError::OpenFirstGop);
                    }
                }
            }
            0x00 => {
                let (Some(&b4), Some(&b5)) = (video.get(i + 4), video.get(i + 5)) else {
                    return Err(bad("a picture header is cut short"));
                };
                let start = headers.take().unwrap_or(i);
                if let Some(last) = units.last_mut() {
                    last.end = start;
                }
                units.push(Unit {
                    start,
                    at: i,
                    end: video.len(),
                    kind: (b5 >> 3) & 7,
                    gop: std::mem::take(&mut gop),
                    show: u32::from(b4) << 2 | u32::from(b5 >> 6),
                    decode: 0,
                });
            }
            _ => {}
        }
        i += 4;
    }
    if units.first().is_none_or(|u| u.start != 0) {
        return Err(bad("it does not start with a sequence header"));
    }
    if !units[0].gop || units[0].kind != 1 {
        return Err(bad("it does not start with a GOP and an I-picture"));
    }
    if units.iter().any(|u| !(1..=3).contains(&u.kind)) {
        return Err(bad("a picture is not I, P or B"));
    }
    // Display order: the GOP's first frame and the temporal reference.
    let mut base = 0;
    let mut in_gop = 0;
    for (k, unit) in units.iter_mut().enumerate() {
        if unit.gop {
            base += in_gop;
            in_gop = 0;
        }
        in_gop += 1;
        unit.show += base;
        unit.decode = u32::try_from(k).map_err(|_| bad("too many pictures"))?;
    }
    let mut shown: Vec<u32> = units.iter().map(|u| u.show).collect();
    shown.sort_unstable();
    if shown.iter().zip(0u32..).any(|(&s, n)| s != n) {
        return Err(bad(
            "its temporal references do not number every picture once",
        ));
    }
    if units.iter().any(|u| u.end - u.start > VIDEO_BUFFER) {
        return Err(MuxError::VideoTooLarge(VIDEO_BUFFER));
    }
    Ok(units)
}

/// Reads the AC-3 frames.
fn audio_frames(audio: &[u8]) -> Result<Vec<Unit>, MuxError> {
    let mut frames = Vec::new();
    let mut at = 0;
    while at < audio.len() {
        let header = audio.get(at..at + 5).ok_or(MuxError::BadAudio(at))?;
        let code = usize::from(header[4] & 0x3f);
        if header[..2] != [0x0b, 0x77] || header[4] >> 6 != 0 || code >= 38 {
            return Err(MuxError::BadAudio(at));
        }
        let end = at + 2 * AC3_WORDS[code / 2];
        if end > audio.len() {
            return Err(MuxError::BadAudio(at));
        }
        frames.push(Unit {
            start: at,
            at,
            end,
            kind: 0,
            gop: false,
            show: 0,
            decode: 0,
        });
        at = end;
    }
    Ok(frames)
}

/// One stream being scheduled.
struct Stream<'a> {
    data: &'a [u8],
    units: Vec<Unit>,
    /// Each unit's deadline: when it leaves the buffer, in 27 MHz ticks.
    deadlines: Vec<u64>,
    /// Each unit's PTS and DTS, in 90 kHz ticks.
    stamps: Vec<(u32, u32)>,
    buffer: usize,
    pos: usize,
    removed: usize,
}

impl Stream<'_> {
    /// The bytes in the buffer at `t`.
    fn level(&mut self, t: u64) -> usize {
        while self.removed < self.units.len() && self.deadlines[self.removed] <= t {
            self.removed += 1;
        }
        let base = self
            .units
            .get(self.removed)
            .map_or(self.data.len(), |u| u.start);
        self.pos.saturating_sub(base)
    }

    /// The unit holding byte `pos`.
    fn unit_of(&self, pos: usize) -> usize {
        self.units.partition_point(|u| u.start <= pos) - 1
    }

    /// The deadline of the next unit to leave the buffer, if one is in it.
    fn next_removal(&self) -> Option<u64> {
        (self.removed < self.units.len() && self.units[self.removed].start < self.pos)
            .then(|| self.deadlines[self.removed])
    }
}

/// What a pack carries.
#[derive(Clone, Copy, Debug)]
enum Content {
    /// The NAV pack of a VOBU.
    Nav(usize),
    /// Bytes of a stream, with the unit whose timestamps the packet carries, if any,
    /// and whether it gives the P-STD buffer.
    Data {
        stream: usize,
        from: usize,
        len: usize,
        stamped: Option<usize>,
        pstd: bool,
    },
}

/// A schedule: each pack's SCR and content, and how late the latest byte arrived.
struct Schedule {
    packs: Vec<(u64, Content)>,
    late: u64,
}

/// The length of a packet of `stream` from its byte `pos`, up to `limit`, and the unit
/// whose timestamps it carries.
fn packet(
    stream: &Stream<'_>,
    which: usize,
    pos: usize,
    limit: usize,
    pstd: bool,
) -> (usize, Option<usize>) {
    let sub = match which {
        A => 4,
        S => 1,
        _ => 0,
    };
    let extension = if pstd { 3 } else { 0 };
    let next = stream.units.partition_point(|u| u.at < pos);
    let remain = limit - pos;
    if let Some(unit) = stream.units.get(next) {
        let (pts, dts) = stream.stamps[next];
        let fields = if pts == dts { 5 } else { 10 } + extension;
        let room = SECTOR - FIXED - sub - fields;
        if unit.at < pos + room.min(remain) {
            return (room.min(remain), Some(next));
        }
    }
    let room = SECTOR - FIXED - sub - extension;
    let to_next = stream.units.get(next).map_or(usize::MAX, |u| u.at - pos);
    (room.min(remain).min(to_next), None)
}

/// Schedules the packs of `streams`, video in `vobus` (the first unit of each VOBU) and
/// then the sound alone in VOBUs whose audio starts at the bytes `sound_vobus`.
fn schedule(streams: &mut [Stream<'_>; 3], vobus: &[usize], sound_vobus: &[usize]) -> Schedule {
    let video_vobu_end: Vec<usize> = (0..vobus.len())
        .map(|v| {
            vobus
                .get(v + 1)
                .map_or(streams[V].data.len(), |&u| streams[V].units[u].start)
        })
        .collect();
    let vobu_of = |pos: usize| video_vobu_end.partition_point(|&end| end <= pos);
    let mut packs = vec![(0, Content::Nav(0))];
    let mut t = PACK_TICKS;
    let mut vobu = 0;
    let mut pstd = [true; 3];
    let mut late = 0;
    loop {
        let mut best: Option<(u64, usize, usize, Option<usize>, bool)> = None;
        let mut waiting = false;
        let video_sent = streams[V].pos >= streams[V].data.len();
        for which in [S, A, V] {
            let s = &mut streams[which];
            if s.pos >= s.data.len() {
                continue;
            }
            waiting = true;
            let (limit, new_vobu) = if which == V {
                let v = vobu_of(s.pos);
                (video_vobu_end[v], v != vobu)
            } else if which == A && !sound_vobus.is_empty() {
                // Before the first sound-only VOBU, the audio goes with the video; a
                // sound-only VOBU starts once the video is all sent.
                let j = sound_vobus.partition_point(|&at| at <= s.pos);
                let limit = sound_vobus.get(j).copied().unwrap_or(s.data.len());
                let new_vobu = j > 0 && vobus.len() + j - 1 != vobu;
                if new_vobu && !video_sent {
                    continue;
                }
                (limit, new_vobu)
            } else {
                (s.data.len(), false)
            };
            let first = pstd[which] || new_vobu;
            let (len, stamped) = packet(s, which, s.pos, limit, first);
            let arrives = t + if new_vobu { PACK_TICKS } else { 0 };
            if s.level(arrives) + len > s.buffer {
                continue;
            }
            let deadline = s.deadlines[s.unit_of(s.pos)];
            if best.is_none_or(|b| deadline < b.0) {
                best = Some((deadline, which, len, stamped, new_vobu));
            }
        }
        if !waiting {
            break;
        }
        let Some((deadline, which, len, stamped, new_vobu)) = best else {
            t = streams
                .iter_mut()
                .filter_map(|s| {
                    s.level(t);
                    s.next_removal()
                })
                .min()
                .expect("a full buffer empties")
                .max(t);
            continue;
        };
        if new_vobu {
            vobu += 1;
            packs.push((t, Content::Nav(vobu)));
            t += PACK_TICKS;
            pstd = [true; 3];
        }
        let s = &mut streams[which];
        packs.push((
            t,
            Content::Data {
                stream: which,
                from: s.pos,
                len,
                stamped,
                pstd: pstd[which],
            },
        ));
        pstd[which] = false;
        s.pos += len;
        t += PACK_TICKS;
        late = late.max(t.saturating_sub(deadline));
    }
    Schedule { packs, late }
}

/// A timestamp's five bytes, after the four-bit `prefix`.
fn stamp(prefix: u8, v: u32) -> [u8; 5] {
    let v = u64::from(v);
    [
        prefix << 4 | ((v >> 29) & 0x0e) as u8 | 1,
        (v >> 22) as u8,
        ((v >> 14) & 0xfe) as u8 | 1,
        (v >> 7) as u8,
        ((v << 1) & 0xfe) as u8 | 1,
    ]
}

/// One data pack: the packet of `stream`'s bytes `data` with the sub-stream header
/// `sub`, timestamps `stamps` (PTS, and DTS if it differs) and the P-STD field.
fn data_pack(
    scr: u64,
    stream: u8,
    sub: &[u8],
    stamps: Option<(u32, u32)>,
    pstd: Option<u16>,
    data: &[u8],
) -> Vec<u8> {
    let mut flags = 0u8;
    let mut fields = Vec::new();
    if let Some((pts, dts)) = stamps {
        if pts == dts {
            flags |= 0x80;
            fields.extend(stamp(0b0010, pts));
        } else {
            flags |= 0xc0;
            fields.extend(stamp(0b0011, pts));
            fields.extend(stamp(0b0001, dts));
        }
    }
    if let Some(pstd) = pstd {
        flags |= 0x01;
        fields.push(0x10);
        fields.extend(pstd.to_be_bytes());
    }
    let gap = SECTOR - FIXED - fields.len() - sub.len() - data.len();
    if gap < 6 {
        fields.resize(fields.len() + gap, 0xff);
    }
    let mut pack = pack_header_at(scr).to_vec();
    pack.extend(pes_header(
        stream,
        3 + fields.len() + sub.len() + data.len(),
    ));
    pack.extend([
        0x81,
        flags,
        u8::try_from(fields.len()).expect("a short header"),
    ]);
    pack.extend(&fields);
    pack.extend(sub);
    pack.extend(data);
    if gap >= 6 {
        pack.extend(pes_header(PADDING, gap - 6));
        pack.resize(SECTOR, 0xff);
    }
    debug_assert_eq!(pack.len(), SECTOR);
    pack
}

impl MuxedVob {
    /// Muxes a clip with its sound and buttons as a VOB of many VOBUs: see the module
    /// documentation.
    pub fn mux_motion(streams: &MotionStreams<'_>) -> Result<Self, MuxError> {
        mux_clip(streams, false)
    }

    /// Muxes a clip with its sound and buttons, holding the clip's last picture for as
    /// long as the sound plays after it, in VOBUs of sound only: see the module
    /// documentation. The clip is often one picture, a still with sound.
    pub fn mux_held(streams: &MotionStreams<'_>) -> Result<Self, MuxError> {
        mux_clip(streams, true)
    }
}

/// Muxes `streams`, the sound cut at the clip's end, or held past it with `hold`.
fn mux_clip(streams: &MotionStreams<'_>, hold: bool) -> Result<MuxedVob, MuxError> {
    let MotionStreams {
        standard,
        video,
        audio,
        overlay,
    } = *streams;
    let (buttons, subpicture) = buttons(overlay)?;
    let frame = frame_ticks(standard);
    let pictures = pictures(video, standard)?;
    let frames = u32::try_from(pictures.len()).expect("counted in a u32");
    // How many frames a picture is decoded before it is shown, at most.
    let reorder = pictures
        .iter()
        .map(|p| p.decode.saturating_sub(p.show))
        .max()
        .unwrap_or(0);
    let mut sound = audio_frames(audio)?;
    if !hold {
        sound.truncate(
            usize::try_from((frames * frame).div_ceil(AUDIO_FRAME_TICKS)).expect("small"),
        );
    }
    let audio = &audio[..sound.last().map_or(0, |f| f.end)];
    let spu = subpicture
        .as_ref()
        .map(|s| s.spu.clone())
        .unwrap_or_default();
    let spu_units = if spu.is_empty() {
        Vec::new()
    } else {
        vec![Unit {
            start: 0,
            at: 0,
            end: spu.len(),
            kind: 0,
            gop: false,
            show: 0,
            decode: 0,
        }]
    };

    // VOBUs: whole GOPs, a new one once the VOBU lasts long enough.
    let rate = standard.frame_rate();
    let min_frames = (MIN_VOBU_TENTHS * rate.num).div_ceil(10 * rate.den);
    let mut vobus = vec![0usize];
    let mut in_vobu = 0;
    for (k, p) in pictures.iter().enumerate() {
        if p.gop && k > 0 && in_vobu >= min_frames {
            vobus.push(k);
            in_vobu = 0;
        }
        in_vobu += 1;
    }
    // Each VOBU's first picture shown and its number of pictures.
    let mut spans: Vec<(u32, u32)> = (0..vobus.len())
        .map(|v| {
            let end = vobus.get(v + 1).copied().unwrap_or(pictures.len());
            let range = &pictures[vobus[v]..end];
            let first = range.iter().map(|p| p.show).min().expect("a GOP");
            (first, u32::try_from(range.len()).expect("small"))
        })
        .collect();

    // The sound past the clip's end: VOBUs of the same number of frames, each starting
    // with the first audio frame that plays at or after its start, the last one lasting
    // until the sound ends. The clip's last VOBU lasts at least as long.
    let mut sound_vobus = Vec::new();
    if hold {
        let ticks = u32::try_from(sound.len()).expect("small") * AUDIO_FRAME_TICKS;
        let total = ticks.div_ceil(frame).max(frames);
        let last = spans.last().expect("a VOBU").0;
        let mut first = frames.max(last + sound_vobu_frames(standard));
        while first < total {
            let i = usize::try_from((first * frame).div_ceil(AUDIO_FRAME_TICKS)).expect("small");
            let Some(unit) = sound.get(i) else {
                break;
            };
            sound_vobus.push(unit.start);
            spans.push((first, 0));
            first += sound_vobu_frames(standard);
        }
        for k in vobus.len() - 1..spans.len() {
            let end = spans.get(k + 1).map_or(total, |s| s.0);
            spans[k].1 = end - spans[k].0;
        }
    }

    // Mux with the start moved later until nothing arrives late.
    let mut start = (reorder + 1) * frame;
    let (schedule, streams) = loop {
        // Ticks from the first picture shown, and from it less the reordering delay.
        let stamps = |shown: u32, decoded: u32| (start + shown, start + decoded - reorder * frame);
        let mut streams = [
            Stream {
                data: video,
                stamps: pictures
                    .iter()
                    .map(|p| stamps(p.show * frame, p.decode * frame))
                    .collect(),
                deadlines: Vec::new(),
                units: pictures.clone(),
                buffer: VIDEO_BUFFER,
                pos: 0,
                removed: 0,
            },
            Stream {
                data: audio,
                stamps: (0..sound.len() as u32)
                    .map(|i| {
                        let at = i * AUDIO_FRAME_TICKS;
                        (start + at, start + at)
                    })
                    .collect(),
                deadlines: Vec::new(),
                units: sound.clone(),
                buffer: AUDIO_BUFFER,
                pos: 0,
                removed: 0,
            },
            Stream {
                data: &spu,
                stamps: spu_units.iter().map(|_| (start, start)).collect(),
                deadlines: Vec::new(),
                units: spu_units.clone(),
                buffer: SUBPICTURE_BUFFER,
                pos: 0,
                removed: 0,
            },
        ];
        for s in &mut streams {
            s.deadlines = s
                .stamps
                .iter()
                .map(|&(_, dts)| u64::from(dts) * 300)
                .collect();
        }
        let schedule = schedule(&mut streams, &vobus, &sound_vobus);
        if schedule.late == 0 {
            break (schedule, streams);
        }
        let later = u32::try_from(schedule.late.div_ceil(300)).map_err(|_| MuxError::Late)?;
        start = start
            .checked_add(later.div_ceil(frame) * frame)
            .ok_or(MuxError::Late)?;
        if start > 90_000 * 10 {
            return Err(MuxError::Late);
        }
    };
    Ok(assemble(
        &schedule,
        &Muxed {
            standard,
            streams: &streams,
            vobus: &vobus,
            spans: &spans,
            start,
            buttons: &buttons,
            subpicture: subpicture.as_ref(),
        },
    ))
}

/// What [`assemble`] needs besides the schedule.
struct Muxed<'a> {
    standard: VideoStandard,
    streams: &'a [Stream<'a>; 3],
    /// The first picture of each VOBU of the clip.
    vobus: &'a [usize],
    /// Each VOBU's first frame shown and its number of frames, the clip's and then the
    /// sound-only ones.
    spans: &'a [(u32, u32)],
    /// The PTS of the first picture shown.
    start: u32,
    buttons: &'a [ld_media::OverlayButton],
    subpicture: Option<&'a ld_media::Subpicture>,
}

/// Search information entries: `0x80000000` and the distance in sectors, or `none`.
fn search(distance: Option<usize>, none: u32) -> u32 {
    distance.map_or(none, |d| {
        0x8000_0000 | u32::try_from(d).expect("a small VOB")
    })
}

/// Writes out the packs of `schedule`.
fn assemble(schedule: &Schedule, m: &Muxed<'_>) -> MuxedVob {
    let frame = frame_ticks(m.standard);
    let frames = m.spans.last().map_or(0, |&(first, count)| first + count);
    let total = schedule.packs.len();
    let navs: Vec<usize> = (0..total)
        .filter(|&n| matches!(schedule.packs[n].1, Content::Nav(_)))
        .collect();
    // The first byte of each packet of each stream, and its pack.
    let mut packets: [Vec<(usize, usize)>; 3] = Default::default();
    for (n, (_, content)) in schedule.packs.iter().enumerate() {
        if let Content::Data { stream, from, .. } = *content {
            packets[stream].push((from, n));
        }
    }
    let pack_of = |stream: usize, byte: usize| {
        let p = &packets[stream];
        p[p.partition_point(|&(from, _)| from <= byte) - 1].1
    };
    // Each VOBU's start time.
    let starts: Vec<u32> = m.spans.iter().map(|&(b, _)| m.start + b * frame).collect();

    let mut packs = vec![0u8; total * SECTOR];
    let mut nav_packs = Vec::new();
    for (n, &(scr, content)) in schedule.packs.iter().enumerate() {
        let pack = match content {
            Content::Nav(v) => {
                let nav = nav_pack(m, scr, n, v, &navs, &starts, &pack_of, total);
                nav_packs.push((
                    u32::try_from(n).expect("a small VOB"),
                    NavPack {
                        pack: nav,
                        buttons: m.buttons.len(),
                    },
                ));
                continue;
            }
            Content::Data {
                stream,
                from,
                len,
                stamped,
                pstd,
            } => {
                let s = &m.streams[stream];
                let bytes = &s.data[from..from + len];
                let stamps = stamped.map(|u| s.stamps[u]);
                let pstd = pstd.then_some(PSTD[stream]);
                match stream {
                    V => data_pack(scr, VIDEO, &[], stamps, pstd, bytes),
                    A => {
                        let starting = s
                            .units
                            .iter()
                            .filter(|u| (from..from + len).contains(&u.at))
                            .count();
                        let pointer = stamped.map_or(0, |u| s.units[u].at - from + 1);
                        let [hi, lo] = u16::try_from(pointer).expect("in a pack").to_be_bytes();
                        let sub = [AC3, u8::try_from(starting).expect("a few"), hi, lo];
                        data_pack(scr, PRIVATE_1, &sub, stamps, pstd, bytes)
                    }
                    _ => data_pack(scr, PRIVATE_1, &[SUBPICTURE], stamps, pstd, bytes),
                }
            }
        };
        packs[n * SECTOR..(n + 1) * SECTOR].copy_from_slice(&pack);
    }
    MuxedVob {
        navs: nav_packs,
        packs,
        vob: NativeVob {
            sectors: u32::try_from(total).expect("a small VOB"),
            vobus: navs
                .iter()
                .map(|&n| u32::try_from(n).expect("a small VOB"))
                .collect(),
            frames,
            palette: m.subpicture.map_or([PALETTE_BLACK; 16], |s| s.palette),
        },
    }
}

/// The NAV pack of VOBU `v`, pack `n` of `total`, sent at `scr`.
#[allow(
    clippy::too_many_arguments,
    reason = "the pieces of one VOB the NAV pack describes"
)]
fn nav_pack(
    m: &Muxed<'_>,
    scr: u64,
    n: usize,
    v: usize,
    navs: &[usize],
    starts: &[u32],
    pack_of: &impl Fn(usize, usize) -> usize,
    total: usize,
) -> Vec<u8> {
    let frame = frame_ticks(m.standard);
    let pictures = &m.streams[V].units;
    let (first, count) = m.spans[v];
    let s_ptm = starts[v];
    let e_ptm = s_ptm + count * frame;
    // The clip's last VOBU, which holds the sequence end.
    let sequence_end = v + 1 == m.vobus.len();
    let eltm = time(first, m.standard);
    let rel = |k: usize| u32::try_from(k - n).expect("a small VOB");

    let mut nav = nav_skeleton(scr);
    put32(&mut nav, PCI + pci::S_PTM, s_ptm);
    put32(&mut nav, PCI + pci::E_PTM, e_ptm);
    if sequence_end {
        let video_end = m.start + u32::try_from(pictures.len()).expect("small") * frame;
        put32(&mut nav, PCI + pci::SE_E_PTM, video_end);
    }
    nav[PCI + pci::E_ELTM..PCI + pci::E_ELTM + 4].copy_from_slice(&eltm);
    if let Some(subpicture) = m.subpicture {
        let status = if v == 0 { 1 } else { 2 };
        put_highlights(&mut nav, m.buttons, subpicture, status, m.start);
    }

    let last = navs.get(v + 1).map_or(total, |&k| k) - 1;
    put32(&mut nav, DSI + dsi::SCR, (scr / 300) as u32);
    put32(&mut nav, DSI + dsi::VOBU_EA, rel(last));
    // A VOBU of sound only has no reference pictures.
    let range = match (m.vobus.get(v), m.vobus.get(v + 1)) {
        (Some(&from), Some(&to)) => from..to,
        (Some(&from), None) => from..pictures.len(),
        _ => 0..0,
    };
    let references = pictures[range].iter().filter(|p| p.kind != 3).take(3);
    for (k, p) in references.enumerate() {
        put32(
            &mut nav,
            DSI + dsi::REF_EA + 4 * k,
            rel(pack_of(V, p.end - 1)),
        );
    }
    nav[DSI + dsi::C_IDN] = 1;
    nav[DSI + dsi::C_ELTM..DSI + dsi::C_ELTM + 4].copy_from_slice(&eltm);
    put32(&mut nav, DSI + dsi::VOB_V_S_PTM, m.start);
    put32(
        &mut nav,
        DSI + dsi::VOB_V_E_PTM,
        m.start + u32::try_from(pictures.len()).expect("small") * frame,
    );

    // Next video, 19 forward times, next and previous VOBU, 19 backward times, previous
    // video.
    let sri = DSI + dsi::SRI;
    let next = navs.get(v + 1).map(|&k| k - n);
    let previous = v.checked_sub(1).map(|w| n - navs[w]);
    // The next and previous VOBUs with video: VOBUs of sound only come last.
    let next_video = next.filter(|_| v + 1 < m.vobus.len());
    let previous_video = v.checked_sub(1).map(|w| n - navs[w.min(m.vobus.len() - 1)]);
    put32(&mut nav, sri, search(next_video, SRI_NO_VIDEO));
    for (j, &half) in SEARCH_TIMES.iter().enumerate() {
        let ahead = s_ptm + half * 45_000;
        let forward = (v + 1..navs.len())
            .find(|&w| starts[w] >= ahead)
            .map(|w| navs[w] - n);
        put32(
            &mut nav,
            sri + 4 * (1 + j),
            search(forward, SRI_END_OF_CELL),
        );
        let back = s_ptm
            .checked_sub(half * 45_000)
            .and_then(|behind| (0..v).rev().find(|&w| starts[w] <= behind))
            .map(|w| n - navs[w]);
        put32(&mut nav, sri + 4 * (40 - j), search(back, SRI_END_OF_CELL));
    }
    put32(&mut nav, sri + 4 * 20, search(next, SRI_END_OF_CELL));
    put32(&mut nav, sri + 4 * 21, search(previous, SRI_END_OF_CELL));
    put32(&mut nav, sri + 4 * 41, search(previous_video, SRI_NO_VIDEO));

    let audio = &m.streams[A];
    if !audio.units.is_empty() {
        let synca = audio
            .stamps
            .iter()
            .position(|&(pts, _)| pts >= s_ptm)
            .map_or(0x3fff, |i| {
                let at = pack_of(A, audio.units[i].start);
                let distance = u16::try_from(at.abs_diff(n)).expect("a small VOB");
                if at >= n { distance } else { 0x8000 | distance }
            });
        put16(&mut nav, DSI + dsi::A_SYNCA, synca);
    }
    if m.subpicture.is_some() {
        put32(&mut nav, DSI + dsi::SP_SYNCA, SP_SYNCA);
    }
    nav
}
