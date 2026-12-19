//! A synthetic DVD-Video `VIDEO_TS` directory, for tests of the disc image writer.
//!
//! The files are not playable. Only the fields that describe the layout of the disc are
//! written, as an image writer laying out `VIDEO_TS` reads them: in the video manager
//! IFO the last sector of the manager and of its IFO, the number of title sets, the
//! start of the menu VOB and the title search pointer table (sector 1), which gives the
//! title set of each title and where it starts; in each title set IFO the last sector of the title set and
//! of its IFO and the start of its menu and title VOBs. All sectors are relative to the
//! start of the IFO that holds them, and every title set starts where the one before it
//! ends. The rest of each IFO is zero; VOBs are filled with a pattern that differs per
//! file.
//!
//! [`VideoTsBuilder::reserved_after_vmg_ifo`] declares sectors between the manager's IFO
//! and the rest of the manager that no file fills, as dvdauthor does for a manager
//! without a menu VOB. An image writer must pad them.

use std::fs;
use std::io;
use std::path::Path;

/// Sector size in bytes.
const SECTOR: usize = 2048;

/// One title set: the length of its IFO, menu VOB and title VOB in sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TitleSet {
    ifo: u32,
    menu: u32,
    title: u32,
}

/// Builds a synthetic `VIDEO_TS` directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoTsBuilder {
    vmg_ifo: u32,
    reserved: u32,
    vmg_menu: u32,
    title_sets: Vec<TitleSet>,
}

impl Default for VideoTsBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoTsBuilder {
    /// A video manager with a 2-sector IFO, no menu VOB and no title sets.
    pub fn new() -> Self {
        VideoTsBuilder {
            vmg_ifo: 2,
            reserved: 0,
            vmg_menu: 0,
            title_sets: Vec::new(),
        }
    }

    /// Declares `sectors` reserved sectors after the video manager's IFO.
    pub fn reserved_after_vmg_ifo(mut self, sectors: u32) -> Self {
        self.reserved = sectors;
        self
    }

    /// Gives the video manager a menu VOB (`VIDEO_TS.VOB`) of `sectors` sectors.
    pub fn vmg_menu(mut self, sectors: u32) -> Self {
        self.vmg_menu = sectors;
        self
    }

    /// Adds a title set with an IFO of `ifo` sectors (at least 1), a menu VOB of `menu`
    /// sectors (none if 0) and one title VOB of `title` sectors (at least 1).
    pub fn title_set(mut self, ifo: u32, menu: u32, title: u32) -> Self {
        assert!(
            ifo >= 1 && title >= 1,
            "a title set has an IFO and a title VOB"
        );
        self.title_sets.push(TitleSet { ifo, menu, title });
        self
    }

    /// The names of the files, in the order they are laid out on a disc.
    pub fn file_names(&self) -> Vec<String> {
        let mut names = vec!["VIDEO_TS.IFO".to_owned()];
        if self.vmg_menu > 0 {
            names.push("VIDEO_TS.VOB".to_owned());
        }
        names.push("VIDEO_TS.BUP".to_owned());
        for (i, set) in self.title_sets.iter().enumerate() {
            let n = i + 1;
            names.push(format!("VTS_{n:02}_0.IFO"));
            if set.menu > 0 {
                names.push(format!("VTS_{n:02}_0.VOB"));
            }
            names.push(format!("VTS_{n:02}_1.VOB"));
            names.push(format!("VTS_{n:02}_0.BUP"));
        }
        names
    }

    /// Writes the files into `dir`, which must exist.
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        let vmg_len = 2 * self.vmg_ifo + self.reserved + self.vmg_menu;
        let mut vmg = vec![0; sector_bytes(self.vmg_ifo)];
        vmg[..12].copy_from_slice(b"DVDVIDEO-VMG");
        put32(&mut vmg, 12, vmg_len - 1);
        put32(&mut vmg, 28, self.vmg_ifo - 1);
        let sets = u16::try_from(self.title_sets.len()).expect("at most 99 title sets");
        vmg[62..64].copy_from_slice(&sets.to_be_bytes());
        let menu_start = if self.vmg_menu > 0 {
            self.vmg_ifo + self.reserved
        } else {
            0
        };
        put32(&mut vmg, 192, menu_start);
        put32(&mut vmg, 196, 1);
        // The title search pointer table: one title per title set.
        vmg[SECTOR..SECTOR + 2].copy_from_slice(&sets.to_be_bytes());
        let mut start = vmg_len;
        for (i, set) in self.title_sets.iter().enumerate() {
            let entry = SECTOR + 8 + i * 12;
            vmg[entry + 6] = u8::try_from(i + 1).expect("at most 99 title sets");
            vmg[entry + 7] = 1;
            put32(&mut vmg, entry + 8, start);
            start += 2 * set.ifo + set.menu + set.title;
        }
        fs::write(dir.join("VIDEO_TS.IFO"), &vmg)?;
        fs::write(dir.join("VIDEO_TS.BUP"), &vmg)?;
        if self.vmg_menu > 0 {
            fs::write(dir.join("VIDEO_TS.VOB"), vob(0, 0, self.vmg_menu))?;
        }

        for (i, set) in self.title_sets.iter().enumerate() {
            let n = i + 1;
            let mut ifo = vec![0; sector_bytes(set.ifo)];
            ifo[..12].copy_from_slice(b"DVDVIDEO-VTS");
            put32(&mut ifo, 12, 2 * set.ifo + set.menu + set.title - 1);
            put32(&mut ifo, 28, set.ifo - 1);
            put32(&mut ifo, 192, if set.menu > 0 { set.ifo } else { 0 });
            put32(&mut ifo, 196, set.ifo + set.menu);
            fs::write(dir.join(format!("VTS_{n:02}_0.IFO")), &ifo)?;
            fs::write(dir.join(format!("VTS_{n:02}_0.BUP")), &ifo)?;
            if set.menu > 0 {
                fs::write(dir.join(format!("VTS_{n:02}_0.VOB")), vob(n, 0, set.menu))?;
            }
            fs::write(dir.join(format!("VTS_{n:02}_1.VOB")), vob(n, 1, set.title))?;
        }
        Ok(())
    }
}

fn sector_bytes(sectors: u32) -> usize {
    usize::try_from(sectors).expect("fits") * SECTOR
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// The bytes of VOB `vob` of title set `set` (0 for the video manager).
fn vob(set: usize, vob: usize, sectors: u32) -> Vec<u8> {
    let seed = u8::try_from(set * 2 + vob).expect("small") + 1;
    (0..sector_bytes(sectors))
        .map(|i| {
            let i = u8::try_from(i % 251).expect("below 251");
            i.wrapping_mul(seed) | 1
        })
        .collect()
}
