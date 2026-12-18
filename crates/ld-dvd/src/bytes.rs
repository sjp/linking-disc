//! What the bytes of a `VIDEO_TS` directory are: each menu's, by the kind of pack.
//!
//! [`video_ts_bytes`] reads the IFOs back ([`ifo::read`]) and finds each titleset menu's
//! cells in the titleset's menu VOB, as they play: menu `m` of a titleset is its menu
//! chain `m`, with either backend. Every sector of a VOB is one pack, counted by the
//! stream its first packet belongs to ([`PackKind`]): a VOBU that holds only sound
//! counts as sound, wherever it is. A sector that several menus' cells play (a clip's
//! VOB shared by the chains of a titleset) counts once, for the first menu in menu
//! order; the sectors no menu plays (the titles' VOBs, the video manager's) count apart.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::Path;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::MenuRef;

use crate::error::{IoContext, Result};
use crate::ifo::{self, SECTOR};

/// What a pack of a VOB holds, by the stream of its first packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PackKind {
    /// A NAV pack: the system header, then the PCI and DSI.
    Nav,
    /// MPEG video.
    Video,
    /// Sound: AC-3, LPCM, DTS or MPEG audio.
    Audio,
    /// A subpicture: a menu's highlights.
    Subpicture,
    /// Padding, or anything else.
    Padding,
}

impl PackKind {
    /// The kind of the pack `sector` (a whole sector, starting with its pack header).
    pub fn of(sector: &[u8]) -> PackKind {
        if sector.len() < 14 || sector[..4] != [0, 0, 1, 0xba] {
            return PackKind::Padding;
        }
        let at = 14 + usize::from(sector[13] & 7);
        let Some(packet) = sector.get(at..at + 9) else {
            return PackKind::Padding;
        };
        if packet[..3] != [0, 0, 1] {
            return PackKind::Padding;
        }
        match packet[3] {
            0xbb | 0xbf => PackKind::Nav,
            0xe0..=0xef => PackKind::Video,
            0xc0..=0xdf => PackKind::Audio,
            0xbd => {
                let sub = at + 9 + usize::from(packet[8]);
                match sector.get(sub) {
                    Some(0x20..=0x3f) => PackKind::Subpicture,
                    Some(0x80..=0x8f | 0xa0..=0xa7) => PackKind::Audio,
                    _ => PackKind::Padding,
                }
            }
            _ => PackKind::Padding,
        }
    }
}

/// Bytes of packs, by their kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackBytes(pub BTreeMap<PackKind, u64>);

impl PackBytes {
    /// The bytes of packs of `kind`.
    pub fn of(&self, kind: PackKind) -> u64 {
        self.0.get(&kind).copied().unwrap_or(0)
    }

    /// The bytes of every pack.
    pub fn total(&self) -> u64 {
        self.0.values().sum()
    }

    fn add_sector(&mut self, kind: PackKind) {
        *self.0.entry(kind).or_default() += SECTOR as u64;
    }
}

/// The bytes of a `VIDEO_TS` directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoTsBytes {
    /// The packs each titleset menu's cells play, every sector once.
    pub menus: BTreeMap<MenuRef, PackBytes>,
    /// The packs of the VOBs that no titleset menu plays: the titles' and the video
    /// manager's menu VOB, and any sector of a titleset's menu VOB outside its menus'
    /// cells.
    pub rest: PackBytes,
    /// The size of each titleset's menu VOB, `VTS_nn_0.VOB`, titleset 1 first.
    pub menu_vobs: Vec<u64>,
    /// The size of every file, the IFOs and BUPs included.
    pub files: u64,
}

impl VideoTsBytes {
    /// The bytes of every VOB.
    pub fn vobs(&self) -> u64 {
        self.menus.values().map(PackBytes::total).sum::<u64>() + self.rest.total()
    }
}

/// The size of every file of `dir`, which holds no directories.
pub fn video_ts_size(dir: &Path) -> Result<u64> {
    let mut size = 0;
    for entry in sorted_dir_entries(dir).at(dir)? {
        let path = entry.path();
        size += fs::metadata(&path).at(&path)?.len();
    }
    Ok(size)
}

/// What the bytes of the `VIDEO_TS` directory `dir` are, by menu and kind of pack.
pub fn video_ts_bytes(dir: &Path) -> Result<VideoTsBytes> {
    let read = |name: &str| {
        let path = dir.join(name);
        fs::read(&path).at(path)
    };
    let vmg = read("VIDEO_TS.IFO")?;
    let mut titlesets = Vec::new();
    while dir
        .join(format!("VTS_{:02}_0.IFO", titlesets.len() + 1))
        .is_file()
    {
        titlesets.push(read(&format!("VTS_{:02}_0.IFO", titlesets.len() + 1))?);
    }
    let layout = ifo::read(&vmg, &titlesets)?;

    let mut bytes = VideoTsBytes {
        files: video_ts_size(dir)?,
        ..VideoTsBytes::default()
    };
    for (t, titleset) in (1u32..).zip(&layout.titlesets) {
        // The menu each sector of the menu VOB counts for: the first that plays it.
        let path = dir.join(format!("VTS_{t:02}_0.VOB"));
        let size = if path.is_file() {
            fs::metadata(&path).at(&path)?.len()
        } else {
            0
        };
        bytes.menu_vobs.push(size);
        let mut owner: Vec<Option<MenuRef>> = vec![None; (size / SECTOR as u64) as usize];
        for (menu, pgc) in (1u32..).zip(&titleset.menus.pgcs) {
            let at = MenuRef { titleset: t, menu };
            for cell in &pgc.cells {
                let last = (cell.last_sector as usize).min(owner.len().saturating_sub(1));
                for slot in owner
                    .iter_mut()
                    .take(last + 1)
                    .skip(cell.first_sector as usize)
                {
                    slot.get_or_insert(at);
                }
            }
        }
        if size > 0 {
            count_packs(&path, |sector, kind| {
                match owner.get(sector).copied().flatten() {
                    Some(at) => bytes.menus.entry(at).or_default().add_sector(kind),
                    None => bytes.rest.add_sector(kind),
                }
            })?;
        }
    }
    // Every other VOB: the titles' and the video manager's.
    for entry in sorted_dir_entries(dir).at(dir)? {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let menu_vob = name.starts_with("VTS_") && name.ends_with("_0.VOB");
        if name.ends_with(".VOB") && !menu_vob {
            count_packs(&path, |_, kind| bytes.rest.add_sector(kind))?;
        }
    }
    Ok(bytes)
}

/// Reads the VOB at `path` a sector at a time, giving `f` each sector's number and the
/// kind of its pack.
fn count_packs(path: &Path, mut f: impl FnMut(usize, PackKind)) -> Result<()> {
    let mut reader = BufReader::with_capacity(1 << 20, File::open(path).at(path)?);
    let mut sector = vec![0; SECTOR];
    let mut n = 0;
    loop {
        let mut filled = 0;
        while filled < SECTOR {
            let got = reader.read(&mut sector[filled..]).at(path)?;
            if got == 0 {
                break;
            }
            filled += got;
        }
        if filled == 0 {
            return Ok(());
        }
        sector[filled..].fill(0);
        f(n, PackKind::of(&sector));
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pack whose first packet is of stream `id`, its data starting with `first`.
    fn pack(id: u8, first: u8) -> Vec<u8> {
        let mut sector = vec![0; SECTOR];
        sector[..4].copy_from_slice(&[0, 0, 1, 0xba]);
        sector[13] = 0xf8;
        sector[14..18].copy_from_slice(&[0, 0, 1, id]);
        // A PES header with 5 bytes of header data (a PTS).
        sector[22] = 5;
        sector[23 + 5] = first;
        sector
    }

    #[test]
    fn packs_are_told_apart_by_their_first_stream() {
        assert_eq!(PackKind::of(&pack(0xbb, 0)), PackKind::Nav);
        assert_eq!(PackKind::of(&pack(0xe0, 0)), PackKind::Video);
        assert_eq!(PackKind::of(&pack(0xbd, 0x80)), PackKind::Audio);
        assert_eq!(PackKind::of(&pack(0xbd, 0xa0)), PackKind::Audio);
        assert_eq!(PackKind::of(&pack(0xc0, 0)), PackKind::Audio);
        assert_eq!(PackKind::of(&pack(0xbd, 0x20)), PackKind::Subpicture);
        assert_eq!(PackKind::of(&pack(0xbe, 0)), PackKind::Padding);
        assert_eq!(PackKind::of(&[0; SECTOR]), PackKind::Padding);
    }

    #[test]
    fn pack_bytes_add_up_by_kind() {
        let mut bytes = PackBytes::default();
        bytes.add_sector(PackKind::Video);
        bytes.add_sector(PackKind::Video);
        bytes.add_sector(PackKind::Audio);
        assert_eq!(bytes.of(PackKind::Video), 4096);
        assert_eq!(bytes.of(PackKind::Audio), 2048);
        assert_eq!(bytes.of(PackKind::Nav), 0);
        assert_eq!(bytes.total(), 6144);
    }
}
