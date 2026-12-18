//! Menu VOBs muxed natively: a still, one AC-3 frame of silence and the highlight
//! subpicture in one MPEG-2 program stream, with the NAV pack that holds the buttons.
//! Motion VOBs, of a clip and its sound in many VOBUs, are muxed by
//! [`MuxedVob::mux_motion`], and a still held over its sound in VOBUs of sound only by
//! [`MuxedVob::mux_held`] (the `motion` module).
//!
//! [`MuxedVob::mux`] makes the VOB of one still ([`VobStreams`]): one VOBU of whole
//! 2048-byte packs, in this order:
//!
//! 1. the **NAV pack**: the system header, then the PCI (presentation control) and the
//!    DSI (data search) packets;
//! 2. the **video** packs: the still's elementary stream (one I-frame and the
//!    sequence end code), with its PTS in the first;
//! 3. one **audio** pack: the AC-3 frame, private stream 1 sub-stream `0x80`;
//! 4. the **subpicture** packs, if the still has an overlay: its unit split over
//!    private stream 1 packets of sub-stream `0x20`, with the PTS in the first.
//!
//! Every pack's SCR is the time its first byte arrives at the DVD multiplex rate of
//! 10.08 Mbit/s from 0 at the NAV pack; every stream's PTS is [`STILL_PTS`] (half a
//! second), long after the last pack of the largest still the VBV buffer holds has
//! arrived. The first packet of each stream gives its P-STD buffer size, and a pack
//! that its packet does not fill ends with stuffing in the packet header (under 6
//! bytes) or a padding packet.
//!
//! # The NAV pack
//!
//! The PCI holds the VOBU's start and end time (one frame) and, for a menu, the
//! highlight information: one button group, the highlight and select colours of the
//! overlay ([`Subpicture`]) as the only colour entry, and for each button in number
//! order its rectangle with inclusive end coordinates, its neighbours and its command.
//! The DSI holds the VOBU's last pack, the last pack of its I-frame, the VOB and cell
//! IDs, the video start and end time, and the sync addresses of the audio and
//! subpicture packs; the search information says that no VOBU comes before or after it
//! in its cell. Values the specification leaves to the author follow what `dvdauthor`
//! 0.7.2 writes for the same menu; in particular the subpicture sync address is
//! `0x7fffffff` when there is a subpicture, as dvdauthor writes it.
//!
//! The sector of the NAV pack, the VOB ID and the button commands depend on where the
//! VOB goes and what the program does, so [`MuxedVob::mux`] leaves them empty and
//! [`NavPack::place`] fills them in: the size of the VOB, which the IFO writer needs
//! before the commands are known, does not depend on them.

use ld_compile::NavCommand;
use ld_compile::nav::EncodeError;
use ld_ir::VideoStandard;
use ld_media::{Overlay, OverlayButton, PALETTE_BLACK, SpuError, Subpicture, VBV_BUFFER_BITS};
use thiserror::Error;

use crate::NativeVob;
use crate::ifo::SECTOR;

mod motion;

pub use motion::MotionStreams;

/// The PTS of every stream of a muxed still, in 90 kHz ticks: half a second.
pub const STILL_PTS: u32 = 45_000;

/// The most buttons a NAV pack holds.
pub const MAX_BUTTONS: usize = 36;

/// The multiplex rate, in units of 50 bytes per second: 10.08 Mbit/s.
const MUX_RATE: u32 = 25_200;

/// The system header of every NAV pack: the multiplex rate, one audio and one video
/// stream, and the P-STD buffers of the video (232 KB), MPEG audio (4 KB), private
/// stream 1 (58 KB) and private stream 2 (2 KB).
const SYSTEM_HEADER: [u8; 24] = [
    0x00, 0x00, 0x01, 0xbb, 0x00, 0x12, 0x80, 0xc4, 0xe1, 0x04, 0xe1, 0xff, 0xb9, 0xe0, 0xe8, 0xb8,
    0xc0, 0x20, 0xbd, 0xe0, 0x3a, 0xbf, 0xe0, 0x02,
];

/// Stream IDs.
const VIDEO: u8 = 0xe0;
const PRIVATE_1: u8 = 0xbd;
const PRIVATE_2: u8 = 0xbf;
const PADDING: u8 = 0xbe;

/// Sub-stream IDs in private stream 1.
const AC3: u8 = 0x80;
const SUBPICTURE: u8 = 0x20;

/// P-STD buffer fields (`01`, scale, size) of the first packet of each stream: 232 KB
/// of video, 4 KB of audio, 58 KB of subpicture.
const VIDEO_PSTD: u16 = 0x60e8;
const AUDIO_PSTD: u16 = 0x6004;
const SUBPICTURE_PSTD: u16 = 0x603a;

/// The size of a pack header (no stuffing).
const PACK_HEADER: usize = 14;

/// Where things are in the NAV pack: the PCI and DSI data, after their sub-stream ID.
const PCI: usize = PACK_HEADER + 24 + 6 + 1;
const PCI_SIZE: usize = 979;
const DSI: usize = PCI + PCI_SIZE + 6 + 1;
const DSI_SIZE: usize = 1017;

/// Offsets in the PCI.
mod pci {
    pub const LBN: usize = 0x00;
    pub const S_PTM: usize = 0x0c;
    pub const E_PTM: usize = 0x10;
    pub const SE_E_PTM: usize = 0x14;
    pub const E_ELTM: usize = 0x18;
    pub const HLI: usize = 0x60;
    /// Offsets in the highlight information.
    pub const HLI_SS: usize = 0;
    pub const HLI_S_PTM: usize = 2;
    pub const HLI_E_PTM: usize = 6;
    pub const BTN_SL_E_PTM: usize = 10;
    pub const BTN_MD: usize = 14;
    pub const BTN_NS: usize = 17;
    pub const NSL_BTN_NS: usize = 18;
    pub const BTN_COLIT: usize = 22;
    pub const BTNI: usize = 46;
    /// The size of a button's entry, and where its command is in it.
    pub const BTNI_SIZE: usize = 18;
    pub const BTN_CMD: usize = 10;
}

/// Offsets in the DSI.
mod dsi {
    pub const SCR: usize = 0x00;
    pub const LBN: usize = 0x04;
    pub const VOBU_EA: usize = 0x08;
    pub const REF_EA: usize = 0x0c;
    pub const VOB_IDN: usize = 0x18;
    pub const C_IDN: usize = 0x1b;
    pub const C_ELTM: usize = 0x1c;
    pub const VOB_V_S_PTM: usize = 0x2c;
    pub const VOB_V_E_PTM: usize = 0x30;
    pub const SRI: usize = 0xea;
    pub const A_SYNCA: usize = 0x192;
    pub const SP_SYNCA: usize = 0x1a2;
}

/// The search information's "no VOBU there" and "the next VOBU with video is none".
const SRI_END_OF_CELL: u32 = 0x3fff_ffff;
const SRI_NO_VIDEO: u32 = 0xbfff_ffff;

/// The subpicture sync address dvdauthor writes for a VOBU with a subpicture.
const SP_SYNCA: u32 = 0x7fff_ffff;

/// What one VOB shows.
#[derive(Clone, Copy, Debug)]
pub struct VobStreams<'a> {
    /// The video standard.
    pub standard: VideoStandard,
    /// The still: an MPEG-2 elementary stream holding one I-frame.
    pub video: &'a [u8],
    /// One AC-3 frame of the sound.
    pub audio: &'a [u8],
    /// The buttons and their highlights, or `None` for a VOB without buttons.
    pub overlay: Option<&'a Overlay>,
}

/// Why a still cannot be muxed or its NAV pack placed.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MuxError {
    /// The still does not fit the decoder's buffer.
    #[error("the still is {0} bytes, more than the VBV buffer")]
    VideoTooLarge(usize),
    /// The audio frame does not fit one pack.
    #[error("the audio frame is {0} bytes, more than one pack holds")]
    AudioTooLarge(usize),
    /// The overlay has more buttons than a NAV pack holds.
    #[error("{0} buttons, more than the {MAX_BUTTONS} a NAV pack holds")]
    TooManyButtons(usize),
    /// The overlay's buttons are not numbered 1 to their number.
    #[error("the buttons are not numbered from 1 without gaps")]
    ButtonNumbers,
    /// The overlay cannot be encoded as a subpicture.
    #[error(transparent)]
    Subpicture(#[from] SpuError),
    /// The NAV pack is given a different number of commands than it has buttons.
    #[error("{commands} commands for {buttons} buttons")]
    Commands {
        /// The number of buttons.
        buttons: usize,
        /// The number of commands.
        commands: usize,
    },
    /// A button's command cannot be encoded.
    #[error("button {0}: {1}")]
    Encode(usize, EncodeError),
    /// The clip cannot be read as an MPEG-2 elementary stream of the standard.
    #[error("the clip cannot be muxed: {0}")]
    BadVideo(String),
    /// The clip's first GOP is not closed.
    #[error("the clip's first GOP is not closed")]
    OpenFirstGop,
    /// The sound is not AC-3 frames at 48 kHz.
    #[error("the sound is not AC-3 at 48 kHz at byte {0}")]
    BadAudio(usize),
    /// No start of the streams lets every byte arrive in time.
    #[error("the streams cannot arrive in time at the multiplex rate")]
    Late,
}

/// The NAV pack of a muxed VOB, without its sector, VOB ID and button commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPack {
    pack: Vec<u8>,
    buttons: usize,
}

impl NavPack {
    /// The number of buttons.
    pub fn buttons(&self) -> usize {
        self.buttons
    }

    /// The NAV pack at sector `sector` of its domain's VOB, in VOB `vob_id` (its cell
    /// is cell 1), with the command of each button in number order.
    pub fn place(
        &self,
        sector: u32,
        vob_id: u16,
        commands: &[NavCommand],
    ) -> Result<Vec<u8>, MuxError> {
        if commands.len() != self.buttons {
            return Err(MuxError::Commands {
                buttons: self.buttons,
                commands: commands.len(),
            });
        }
        let mut pack = self.pack.clone();
        put32(&mut pack, PCI + pci::LBN, sector);
        put32(&mut pack, DSI + dsi::LBN, sector);
        put16(&mut pack, DSI + dsi::VOB_IDN, vob_id);
        for (i, command) in commands.iter().enumerate() {
            let bytes = command.encode().map_err(|e| MuxError::Encode(i + 1, e))?;
            let at = PCI + pci::HLI + pci::BTNI + i * pci::BTNI_SIZE + pci::BTN_CMD;
            pack[at..at + bytes.len()].copy_from_slice(&bytes);
        }
        Ok(pack)
    }
}

/// A VOB muxed: its packs, with a NAV pack to place at the start of each VOBU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MuxedVob {
    /// Each VOBU's NAV pack, by the VOBU's first sector in the VOB.
    navs: Vec<(u32, NavPack)>,
    /// The whole VOB, each NAV pack's sector left as zeros.
    packs: Vec<u8>,
    vob: NativeVob,
}

impl MuxedVob {
    /// Muxes `streams`.
    pub fn mux(streams: &VobStreams<'_>) -> Result<Self, MuxError> {
        let VobStreams {
            standard,
            video,
            audio,
            overlay,
        } = *streams;
        if video.len() > (VBV_BUFFER_BITS / 8) as usize {
            return Err(MuxError::VideoTooLarge(video.len()));
        }
        let (buttons, subpicture) = buttons(overlay)?;

        let mut packs = Packs::default();
        packs.count += 1; // the NAV pack, written last
        packs.stream(VIDEO, &[], VIDEO_PSTD, video);
        let last_video = packs.count - 1;
        let audio_pack = packs.count;
        // One frame, whose first byte is the first after the pointer.
        packs.stream(PRIVATE_1, &[AC3, 1, 0, 1], AUDIO_PSTD, audio);
        if packs.count != audio_pack + 1 {
            return Err(MuxError::AudioTooLarge(audio.len()));
        }
        if let Some(subpicture) = &subpicture {
            packs.stream(PRIVATE_1, &[SUBPICTURE], SUBPICTURE_PSTD, &subpicture.spu);
        }

        let end = STILL_PTS + frame_ticks(standard);
        let (_, rate_flag) = crate::ifo::frame_rate(standard);
        let mut nav = nav_skeleton(0);

        put32(&mut nav, PCI + pci::S_PTM, STILL_PTS);
        put32(&mut nav, PCI + pci::E_PTM, end);
        put32(&mut nav, PCI + pci::SE_E_PTM, end);
        nav[PCI + pci::E_ELTM + 3] = rate_flag;
        if let Some(subpicture) = &subpicture {
            put_highlights(&mut nav, &buttons, subpicture, 1, STILL_PTS);
        }

        put32(&mut nav, DSI + dsi::SCR, 0);
        put32(&mut nav, DSI + dsi::VOBU_EA, sector(packs.count - 1));
        for k in 0..3 {
            put32(&mut nav, DSI + dsi::REF_EA + 4 * k, sector(last_video));
        }
        nav[DSI + dsi::C_IDN] = 1;
        nav[DSI + dsi::C_ELTM + 3] = rate_flag;
        put32(&mut nav, DSI + dsi::VOB_V_S_PTM, STILL_PTS);
        put32(&mut nav, DSI + dsi::VOB_V_E_PTM, end);
        let sri = DSI + dsi::SRI;
        put32(&mut nav, sri, SRI_NO_VIDEO);
        // Next video, 19 forward VOBUs, next and previous VOBU, 19 backward, previous
        // video.
        for k in 1..41 {
            put32(&mut nav, sri + 4 * k, SRI_END_OF_CELL);
        }
        put32(&mut nav, sri + 4 * 41, SRI_NO_VIDEO);
        put16(
            &mut nav,
            DSI + dsi::A_SYNCA,
            u16::try_from(audio_pack).expect("a few hundred packs"),
        );
        if subpicture.is_some() {
            put32(&mut nav, DSI + dsi::SP_SYNCA, SP_SYNCA);
        }

        let palette = subpicture.map_or([PALETTE_BLACK; 16], |s| s.palette);
        let mut bytes = vec![0; SECTOR];
        bytes.extend(packs.bytes);
        Ok(MuxedVob {
            vob: NativeVob {
                sectors: sector(packs.count),
                vobus: vec![0],
                frames: 1,
                palette,
            },
            navs: vec![(
                0,
                NavPack {
                    pack: nav,
                    buttons: buttons.len(),
                },
            )],
            packs: bytes,
        })
    }

    /// Where the VOB puts its pieces, for the IFO writer.
    pub fn vob(&self) -> &NativeVob {
        &self.vob
    }

    /// The NAV packs, to be placed, each with the sector of its VOBU in the VOB.
    pub fn navs(&self) -> &[(u32, NavPack)] {
        &self.navs
    }

    /// The whole VOB with every NAV pack's sector left as zeros.
    pub fn packs(&self) -> &[u8] {
        &self.packs
    }

    /// The whole VOB placed at sector `first_sector` of its domain's VOB, its NAV packs
    /// placed with [`NavPack::place`].
    pub fn placed(
        &self,
        first_sector: u32,
        vob_id: u16,
        commands: &[NavCommand],
    ) -> Result<Vec<u8>, MuxError> {
        let mut bytes = self.packs.clone();
        for (at, nav) in &self.navs {
            let pack = nav.place(first_sector + at, vob_id, commands)?;
            let at = *at as usize * SECTOR;
            bytes[at..at + SECTOR].copy_from_slice(&pack);
        }
        Ok(bytes)
    }
}

/// The buttons of `overlay` in number order, checked, and its subpicture.
fn buttons(
    overlay: Option<&Overlay>,
) -> Result<(Vec<OverlayButton>, Option<Subpicture>), MuxError> {
    let mut buttons = overlay.map(Overlay::buttons).unwrap_or_default().to_vec();
    buttons.sort_by_key(|b| b.number);
    if buttons.len() > MAX_BUTTONS {
        return Err(MuxError::TooManyButtons(buttons.len()));
    }
    if buttons.iter().zip(1u32..).any(|(b, n)| b.number != n) {
        return Err(MuxError::ButtonNumbers);
    }
    let subpicture = overlay.map(Overlay::subpicture).transpose()?;
    Ok((buttons, subpicture))
}

/// Writes the highlight information of `buttons` into the NAV pack `nav`: status `status`
/// (1 for new, 2 for the same as the VOBU before), shown from `start`, one button group
/// with the highlight and select colours of `subpicture`. Nothing if there are no
/// buttons.
fn put_highlights(
    nav: &mut [u8],
    buttons: &[OverlayButton],
    subpicture: &Subpicture,
    status: u16,
    start: u32,
) {
    if buttons.is_empty() {
        return;
    }
    let hli = PCI + pci::HLI;
    let count = u8::try_from(buttons.len()).expect("at most 36 buttons");
    put16(nav, hli + pci::HLI_SS, status);
    put32(nav, hli + pci::HLI_S_PTM, start);
    put32(nav, hli + pci::HLI_E_PTM, u32::MAX);
    put32(nav, hli + pci::BTN_SL_E_PTM, u32::MAX);
    // One button group, shown as is.
    put16(nav, hli + pci::BTN_MD, 0x1000);
    nav[hli + pci::BTN_NS] = count;
    nav[hli + pci::NSL_BTN_NS] = count;
    put32(nav, hli + pci::BTN_COLIT, subpicture.highlight.pci());
    put32(nav, hli + pci::BTN_COLIT + 4, subpicture.select.pci());
    for (i, b) in buttons.iter().enumerate() {
        let at = hli + pci::BTNI + i * pci::BTNI_SIZE;
        // Colour entry 1, no automatic action, inclusive ends.
        put24(nav, at, 1 << 22 | span(b.rect.left, b.rect.right));
        put24(nav, at + 3, span(b.rect.top, b.rect.bottom));
        for (k, n) in [b.up, b.down, b.left, b.right].into_iter().enumerate() {
            nav[at + 6 + k] = u8::try_from(n).map_or(0, |n| n & 0x3f);
        }
    }
}

/// The ticks of 90 kHz per frame of `standard`.
fn frame_ticks(standard: VideoStandard) -> u32 {
    let rate = standard.frame_rate();
    90_000 * rate.den / rate.num
}

/// The columns or lines from `start` up to `end` (exclusive) as a button's 10-bit
/// start and inclusive end.
fn span(start: u32, end: u32) -> u32 {
    (start & 0x3ff) << 12 | (end.saturating_sub(1) & 0x3ff)
}

fn sector(n: usize) -> u32 {
    u32::try_from(n).expect("a VOB of a few hundred packs")
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

fn put24(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 3].copy_from_slice(&v.to_be_bytes()[1..]);
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// The optional fields of a stream's first PES header, [`STILL_PTS`] and the P-STD
/// buffer field `pstd`, and the flags that announce them.
fn first_fields(pstd: u16) -> ([u8; 2], Vec<u8>) {
    let p = STILL_PTS;
    let mut fields = vec![
        0x21 | ((p >> 29) & 0x0e) as u8,
        (p >> 22) as u8,
        ((p >> 14) & 0xfe) as u8 | 1,
        (p >> 7) as u8,
        ((p << 1) & 0xfe) as u8 | 1,
    ];
    // The extension holds only the P-STD buffer field.
    fields.push(0x10);
    fields.extend(pstd.to_be_bytes());
    // Original; a PTS and an extension.
    ([0x81, 0x81], fields)
}

/// The packs after the NAV pack, as they are made.
#[derive(Default)]
struct Packs {
    bytes: Vec<u8>,
    /// The number of packs, the NAV pack included.
    count: usize,
}

impl Packs {
    /// Adds `data` as packets of `stream`, one per pack, each starting with `sub` (a
    /// private stream's sub-stream header), the first with the PTS and the P-STD buffer
    /// field `pstd`.
    fn stream(&mut self, stream: u8, sub: &[u8], pstd: u16, mut data: &[u8]) {
        let mut first = true;
        while !data.is_empty() {
            let (flags, mut fields) = if first {
                first_fields(pstd)
            } else {
                // Original; nothing optional.
                ([0x81, 0x00], Vec::new())
            };
            first = false;
            let fixed = PACK_HEADER + 6 + 3 + fields.len() + sub.len();
            let room = SECTOR - fixed;
            let take = room.min(data.len());
            let gap = room - take;
            // A padding packet needs 6 bytes; a smaller gap is stuffing in the header.
            if gap < 6 {
                fields.resize(fields.len() + gap, 0xff);
            }
            let start = self.bytes.len();
            self.bytes.extend(pack_header(self.count));
            let length = 3 + fields.len() + sub.len() + take;
            self.bytes.extend(pes_header(stream, length));
            self.bytes.extend(flags);
            self.bytes
                .push(u8::try_from(fields.len()).expect("a short header"));
            self.bytes.extend(&fields);
            self.bytes.extend(sub);
            self.bytes.extend(&data[..take]);
            data = &data[take..];
            if gap >= 6 {
                self.bytes.extend(pes_header(PADDING, gap - 6));
                self.bytes.resize(start + SECTOR, 0xff);
            }
            debug_assert_eq!(self.bytes.len(), start + SECTOR);
            self.count += 1;
        }
    }
}

/// The start code, stream ID and length of a PES packet of `length` bytes after them.
fn pes_header(stream: u8, length: usize) -> [u8; 6] {
    let [hi, lo] = u16::try_from(length)
        .expect("a packet in a pack")
        .to_be_bytes();
    [0x00, 0x00, 0x01, stream, hi, lo]
}

/// The header of pack `n`: its SCR, the time its first byte arrives at [`MUX_RATE`]
/// from 0 at pack 0, and the multiplex rate.
fn pack_header(n: usize) -> [u8; PACK_HEADER] {
    let bytes = u64::try_from(n * SECTOR).expect("a small VOB");
    // 27 MHz ticks; the rate is in units of 50 bytes per second.
    pack_header_at(bytes * 27_000_000 / (u64::from(MUX_RATE) * 50))
}

/// A NAV pack with the SCR `scr` (27 MHz ticks): its system header and its PCI and DSI
/// packets, empty.
fn nav_skeleton(scr: u64) -> Vec<u8> {
    let mut nav = pack_header_at(scr).to_vec();
    nav.extend(SYSTEM_HEADER);
    nav.extend(pes_header(PRIVATE_2, PCI_SIZE + 1));
    nav.push(0x00);
    nav.resize(PCI + PCI_SIZE, 0);
    nav.extend(pes_header(PRIVATE_2, DSI_SIZE + 1));
    nav.push(0x01);
    nav.resize(DSI + DSI_SIZE, 0);
    debug_assert_eq!(nav.len(), SECTOR);
    nav
}

/// A pack header with the SCR `scr` (27 MHz ticks) and the multiplex rate.
fn pack_header_at(scr: u64) -> [u8; PACK_HEADER] {
    let (base, ext) = (scr / 300, scr % 300);
    let rate = MUX_RATE;
    [
        0x00,
        0x00,
        0x01,
        0xba,
        0x44 | ((base >> 27) & 0x38) as u8 | ((base >> 28) & 0x03) as u8,
        (base >> 20) as u8,
        0x04 | ((base >> 12) & 0xf8) as u8 | ((base >> 13) & 0x03) as u8,
        (base >> 5) as u8,
        0x04 | ((base << 3) & 0xf8) as u8 | ((ext >> 7) & 0x03) as u8,
        0x01 | ((ext << 1) & 0xfe) as u8,
        (rate >> 14) as u8,
        (rate >> 6) as u8,
        0x03 | ((rate << 2) & 0xfc) as u8,
        0xf8,
    ]
}

/// Checks on the bytes, against a demuxer written for them.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_headers_count_time_at_the_multiplex_rate() {
        let h = pack_header(0);
        assert_eq!(
            h,
            [0, 0, 1, 0xba, 0x44, 0, 4, 0, 4, 1, 0x01, 0x89, 0xc3, 0xf8]
        );
        // Pack 7 arrives 7 × 2048 bytes / 1,260,000 bytes/s later: 307,200 ticks of
        // 27 MHz, base 1024 and extension 0.
        let h = pack_header(7);
        let base = (u64::from(h[4] & 0x38) << 27)
            | (u64::from(h[4] & 0x03) << 28)
            | (u64::from(h[5]) << 20)
            | (u64::from(h[6] & 0xf8) << 12)
            | (u64::from(h[6] & 0x03) << 13)
            | (u64::from(h[7]) << 5)
            | (u64::from(h[8]) >> 3);
        assert_eq!(base, 1024);
        assert_eq!((h[8] & 3, h[9] >> 1), (0, 0));
    }

    #[test]
    fn spans_have_inclusive_ends() {
        assert_eq!(span(40, 300), 40 << 12 | 299);
    }

    #[test]
    fn a_frame_lasts_3600_or_3003_ticks() {
        assert_eq!(frame_ticks(VideoStandard::Pal), 3600);
        assert_eq!(frame_ticks(VideoStandard::Ntsc), 3003);
    }
}
