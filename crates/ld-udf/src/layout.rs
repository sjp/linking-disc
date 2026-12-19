//! Where each `VIDEO_TS` file goes on a DVD-Video disc, as its IFOs say.
//!
//! A DVD-Video disc holds the video manager (`VIDEO_TS.IFO`, the optional menu VOB
//! `VIDEO_TS.VOB`, `VIDEO_TS.BUP`) and then each title set (`VTS_nn_0.IFO`, the
//! optional menu VOB `VTS_nn_0.VOB`, the title VOBs `VTS_nn_1.VOB` to `VTS_nn_9.VOB`,
//! `VTS_nn_0.BUP`), contiguous and in that order. Players may find a file from the
//! sectors the IFOs record rather than through the file system, so every file must
//! start where they say, all relative to the start of `VIDEO_TS.IFO`:
//!
//! - in an IFO, the last sector of its video manager or title set (byte 12), the last
//!   sector of the IFO itself (byte 28), the start of the menu VOB (byte 192, 0 if
//!   none) and, in a title set, the start of the first title VOB (byte 196); the BUP
//!   ends on the last sector, so starts that last sector less the IFO's;
//! - in the video manager's title search pointer table (whose sector is at byte 196),
//!   the start of the title set of each title.
//!
//! Space the IFOs reserve but no file fills is padding: dvdauthor leaves some after
//! `VIDEO_TS.IFO` when the video manager has no menus, recording a `VIDEO_TS.VOB` there
//! that it does not write.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};

/// Sector size in bytes.
pub(crate) const SECTOR: u32 = 2048;

/// The largest file a disc image can hold: one UDF allocation descriptor and one ISO
/// 9660 extent each. DVD-Video splits title VOBs before 1 GiB, so every `VIDEO_TS` file
/// fits.
pub const MAX_FILE_SIZE: u64 = (1 << 30) - 1;

/// A `VIDEO_TS` file and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DvdFile {
    /// The file name.
    pub name: String,
    /// The file.
    pub path: PathBuf,
    /// Its length in bytes.
    pub size: u64,
    /// Its first sector, relative to the start of `VIDEO_TS.IFO`.
    pub start: u32,
}

impl DvdFile {
    /// The sector after the file's last, relative to the start of `VIDEO_TS.IFO`.
    pub fn end(&self) -> u32 {
        self.start + sectors(self.size)
    }
}

/// Every `VIDEO_TS` file in disc order, and the sectors they take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DvdLayout {
    /// The files, by start.
    pub files: Vec<DvdFile>,
    /// The sectors from the start of `VIDEO_TS.IFO` to the end of the last title set.
    pub sectors: u32,
}

/// What a `VIDEO_TS` file is, from its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Ifo,
    MenuVob,
    /// Title VOB 1 to 9.
    TitleVob(u8),
    Bup,
}

/// The title set (0 for the video manager) and kind of the file called `name`, if it is
/// a DVD-Video file.
fn parse(name: &str) -> Option<(u8, Kind)> {
    let (stem, ext) = name.split_once('.')?;
    let (set, part) = if stem == "VIDEO_TS" {
        (0, 0)
    } else {
        let digits = stem.strip_prefix("VTS_")?;
        let (set, part) = digits.split_once('_')?;
        let all_digits = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
        if !all_digits(set, 2) || !all_digits(part, 1) {
            return None;
        }
        let set: u8 = set.parse().ok()?;
        if set == 0 {
            return None;
        }
        (set, part.parse().ok()?)
    };
    let kind = match (ext, part) {
        ("IFO", 0) => Kind::Ifo,
        ("BUP", 0) => Kind::Bup,
        ("VOB", 0) => Kind::MenuVob,
        ("VOB", n) if set > 0 => Kind::TitleVob(n),
        _ => return None,
    };
    Some((set, kind))
}

/// The sectors `bytes` take.
pub(crate) fn sectors(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(u64::from(SECTOR))).expect("at most MAX_FILE_SIZE")
}

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// The fields of an IFO that place the files of its video manager or title set.
struct IfoHeader {
    /// The last sector of the video manager or title set.
    last: u32,
    /// The last sector of the IFO.
    ifo_last: u32,
    /// The start of the menu VOB, 0 if none.
    menu: u32,
    /// In a title set, the start of the first title VOB; in the video manager, the
    /// sector of the title search pointer table.
    at_196: u32,
}

struct Planner<'a> {
    dir: &'a Path,
    files: BTreeMap<(u8, Kind), (String, PathBuf, u64)>,
    placed: Vec<DvdFile>,
}

impl Planner<'_> {
    fn error(&self, reason: impl Into<String>) -> Error {
        Error::VideoTs {
            path: self.dir.to_owned(),
            reason: reason.into(),
        }
    }

    fn read_ifo(&self, set: u8, magic: &[u8; 12]) -> Result<(Vec<u8>, IfoHeader)> {
        let Some((name, path, _)) = self.files.get(&(set, Kind::Ifo)) else {
            return Err(self.error(format!("no {}", ifo_name(set))));
        };
        let bytes = fs::read(path).at(path)?;
        if bytes.len() < SECTOR as usize || &bytes[..12] != magic {
            return Err(self.error(format!("{name} is not a DVD-Video IFO")));
        }
        let header = IfoHeader {
            last: be32(&bytes, 12),
            ifo_last: be32(&bytes, 28),
            menu: be32(&bytes, 192),
            at_196: be32(&bytes, 196),
        };
        if header.ifo_last > header.last {
            return Err(self.error(format!(
                "{name} ends (sector {}) after its {} (sector {})",
                header.ifo_last,
                if set == 0 {
                    "video manager"
                } else {
                    "title set"
                },
                header.last
            )));
        }
        Ok((bytes, header))
    }

    /// Places the file of `set` and `kind`, which must exist if `required`, at `start`.
    fn place(&mut self, set: u8, kind: Kind, start: u32, required: bool) -> Result<bool> {
        match self.files.remove(&(set, kind)) {
            Some((name, path, size)) => {
                self.placed.push(DvdFile {
                    name,
                    path,
                    size,
                    start,
                });
                Ok(true)
            }
            None if required => Err(self.error(format!("no {}", file_name(set, kind)))),
            None => Ok(false),
        }
    }

    /// Places the IFO, menu VOB, title VOBs and BUP of `set` from `start`, returning the
    /// sector after the set.
    fn place_set(&mut self, set: u8, start: u32, header: &IfoHeader) -> Result<u32> {
        let at = |offset: u32| start.checked_add(offset);
        let end = at(header.last)
            .and_then(|s| s.checked_add(1))
            .ok_or_else(|| self.error(format!("{} ends past the last sector", ifo_name(set))))?;
        self.place(set, Kind::Ifo, start, true)?;
        if header.menu != 0 {
            // dvdauthor records a menu VOB in a video manager without menus, but writes
            // none: the space is padding.
            self.place(
                set,
                Kind::MenuVob,
                at(header.menu).expect("before end"),
                set > 0,
            )?;
        } else if self.files.contains_key(&(set, Kind::MenuVob)) {
            return Err(self.error(format!(
                "{} records no menu VOB, but there is {}",
                ifo_name(set),
                file_name(set, Kind::MenuVob)
            )));
        }
        if set > 0 {
            let mut next = at(header.at_196).expect("before end");
            let mut any = false;
            for n in 1..=9 {
                let Some((_, _, size)) = self.files.get(&(set, Kind::TitleVob(n))) else {
                    break;
                };
                let size = *size;
                if header.at_196 == 0 {
                    return Err(self.error(format!(
                        "{} records no title VOBs, but there is {}",
                        ifo_name(set),
                        file_name(set, Kind::TitleVob(n))
                    )));
                }
                self.place(set, Kind::TitleVob(n), next, true)?;
                next += sectors(size);
                any = true;
            }
            if header.at_196 != 0 && !any {
                return Err(self.error(format!("no {}", file_name(set, Kind::TitleVob(1)))));
            }
        }
        self.place(
            set,
            Kind::Bup,
            start + (header.last - header.ifo_last),
            true,
        )?;
        Ok(end)
    }
}

fn ifo_name(set: u8) -> String {
    file_name(set, Kind::Ifo)
}

fn file_name(set: u8, kind: Kind) -> String {
    let stem = if set == 0 {
        "VIDEO_TS".to_owned()
    } else {
        format!(
            "VTS_{set:02}_{}",
            if let Kind::TitleVob(n) = kind { n } else { 0 }
        )
    };
    let ext = match kind {
        Kind::Ifo => "IFO",
        Kind::Bup => "BUP",
        Kind::MenuVob | Kind::TitleVob(_) => "VOB",
    };
    format!("{stem}.{ext}")
}

/// Checks that every file of `files` (by name) fits an extent.
pub(crate) fn check_sizes(files: &[(String, PathBuf)]) -> Result<()> {
    for (_, path) in files {
        let size = fs::metadata(path).at(path)?.len();
        if size > MAX_FILE_SIZE {
            return Err(Error::FileTooLarge {
                path: path.clone(),
                size,
            });
        }
    }
    Ok(())
}

/// Lays out the `VIDEO_TS` directory at `dir`, whose files are `files` (by name), as
/// its IFOs say (see the module documentation).
pub(crate) fn plan(dir: &Path, files: &[(String, PathBuf)]) -> Result<DvdLayout> {
    let mut planner = Planner {
        dir,
        files: BTreeMap::new(),
        placed: Vec::new(),
    };
    for (name, path) in files {
        let Some(key) = parse(name) else {
            return Err(planner.error(format!("{name} is not a DVD-Video file")));
        };
        let size = fs::metadata(path).at(path)?.len();
        if size > MAX_FILE_SIZE {
            return Err(Error::FileTooLarge {
                path: path.clone(),
                size,
            });
        }
        planner
            .files
            .insert(key, (name.clone(), path.clone(), size));
    }

    let (vmg, header) = planner.read_ifo(0, b"DVDVIDEO-VMG")?;
    let title_sets = be16(&vmg, 62);
    if title_sets > 99 {
        return Err(planner.error(format!("VIDEO_TS.IFO records {title_sets} title sets")));
    }
    // Where the title search pointer table puts each title set.
    let mut starts: BTreeMap<u8, u32> = BTreeMap::new();
    let table = usize::try_from(header.at_196).expect("fits") * SECTOR as usize;
    if header.at_196 != 0 {
        let titles = vmg
            .get(table..table + 2)
            .map(|b| usize::from(be16(b, 0)))
            .ok_or_else(|| planner.error("VIDEO_TS.IFO: the title table is past its end"))?;
        for title in 0..titles {
            let entry = table + 8 + title * 12;
            let Some(entry) = vmg.get(entry..entry + 12) else {
                return Err(planner.error("VIDEO_TS.IFO: the title table is past its end"));
            };
            let set = entry[6];
            let start = be32(entry, 8);
            if set == 0 || u16::from(set) > title_sets {
                return Err(planner.error(format!(
                    "VIDEO_TS.IFO: title {} is in title set {set}, of {title_sets}",
                    title + 1
                )));
            }
            if *starts.entry(set).or_insert(start) != start {
                return Err(planner.error(format!(
                    "VIDEO_TS.IFO: the titles of title set {set} start at different sectors"
                )));
            }
        }
    }

    let mut end = planner.place_set(0, 0, &header)?;
    for set in 1..=u8::try_from(title_sets).expect("at most 99") {
        let start = starts.get(&set).copied().unwrap_or(end);
        if start < end {
            return Err(planner.error(format!(
                "title set {set} starts at sector {start}, before the end of what comes \
                 before it (sector {end})"
            )));
        }
        let (_, header) = planner.read_ifo(set, b"DVDVIDEO-VTS")?;
        end = planner.place_set(set, start, &header)?;
    }
    if let Some((name, _, _)) = planner.files.values().next() {
        return Err(planner.error(format!("{name} is not in a title set VIDEO_TS.IFO records")));
    }

    let mut files = planner.placed;
    files.sort_by_key(|f| f.start);
    for pair in files.windows(2) {
        if pair[0].end() > pair[1].start {
            return Err(Error::VideoTs {
                path: dir.to_owned(),
                reason: format!(
                    "{} (sectors {} to {}) runs into {}, which the IFOs put at sector {}",
                    pair[0].name,
                    pair[0].start,
                    pair[0].end() - 1,
                    pair[1].name,
                    pair[1].start
                ),
            });
        }
    }
    let last = files.last().expect("VIDEO_TS.IFO");
    if last.end() > end {
        return Err(Error::VideoTs {
            path: dir.to_owned(),
            reason: format!(
                "{} ends at sector {}, after the end the IFOs give (sector {})",
                last.name,
                last.end() - 1,
                end - 1
            ),
        });
    }
    Ok(DvdLayout {
        files,
        sectors: end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ld_testkit::{ScratchDir, VideoTsBuilder};

    fn files(dir: &Path) -> Vec<(String, PathBuf)> {
        crate::writer::video_ts_files(dir).unwrap()
    }

    fn write(name: &str, builder: &VideoTsBuilder) -> ScratchDir {
        let dir = ScratchDir::new(&format!("ld-udf-layout-{name}"));
        builder.write(dir.path()).unwrap();
        dir
    }

    #[test]
    fn names_parse() {
        assert_eq!(parse("VIDEO_TS.IFO"), Some((0, Kind::Ifo)));
        assert_eq!(parse("VIDEO_TS.VOB"), Some((0, Kind::MenuVob)));
        assert_eq!(parse("VTS_12_0.BUP"), Some((12, Kind::Bup)));
        assert_eq!(parse("VTS_01_9.VOB"), Some((1, Kind::TitleVob(9))));
        for name in [
            "VTS_00_0.IFO",
            "VTS_01_1.IFO",
            "VTS_1_0.IFO",
            "VTS_01_0.TXT",
            "VIDEO_TS",
            "README",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
        for (set, kind) in [(0, Kind::Bup), (3, Kind::TitleVob(2)), (99, Kind::MenuVob)] {
            assert_eq!(parse(&file_name(set, kind)), Some((set, kind)));
        }
    }

    #[test]
    fn files_go_where_the_ifos_say_with_reserved_space_left_free() {
        let builder = VideoTsBuilder::new()
            .reserved_after_vmg_ifo(20)
            .title_set(3, 10, 5)
            .title_set(2, 0, 4);
        let dir = write("synthetic", &builder);
        let layout = plan(dir.path(), &files(dir.path())).unwrap();
        let placed: Vec<(&str, u32)> = layout
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.start))
            .collect();
        assert_eq!(
            placed,
            [
                ("VIDEO_TS.IFO", 0),
                ("VIDEO_TS.BUP", 22),
                ("VTS_01_0.IFO", 24),
                ("VTS_01_0.VOB", 27),
                ("VTS_01_1.VOB", 37),
                ("VTS_01_0.BUP", 42),
                ("VTS_02_0.IFO", 45),
                ("VTS_02_1.VOB", 47),
                ("VTS_02_0.BUP", 51),
            ]
        );
        assert_eq!(layout.sectors, 53);
    }

    #[test]
    fn a_manager_menu_follows_its_ifo() {
        let builder = VideoTsBuilder::new().vmg_menu(4).title_set(1, 0, 1);
        let dir = write("menu", &builder);
        let layout = plan(dir.path(), &files(dir.path())).unwrap();
        let names: Vec<&str> = layout.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, builder.file_names());
        assert_eq!(layout.files[1].start, 2);
        assert_eq!(layout.sectors, 2 + 4 + 2 + 1 + 1 + 1);
    }

    #[test]
    fn inconsistent_directories_are_rejected() {
        let builder = VideoTsBuilder::new().title_set(1, 0, 1);
        let dir = write("bad", &builder);
        let mut list = files(dir.path());

        // A file no IFO accounts for.
        let extra = dir.join("VTS_02_1.VOB");
        fs::write(&extra, [0; 2048]).unwrap();
        list.push(("VTS_02_1.VOB".to_owned(), extra.clone()));
        let error = plan(dir.path(), &list).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("VTS_02_1.VOB is not in a title set"),
            "{error}"
        );
        list.pop();

        // Something that is not a DVD-Video file.
        list.push(("NOTES.TXT".to_owned(), extra.clone()));
        assert!(matches!(
            plan(dir.path(), &list),
            Err(Error::VideoTs { .. })
        ));
        list.pop();

        // A title VOB longer than the IFO allows.
        fs::write(dir.join("VTS_01_1.VOB"), [1; 2 * 2048]).unwrap();
        let error = plan(dir.path(), &list).unwrap_err();
        assert!(
            error.to_string().contains("runs into VTS_01_0.BUP"),
            "{error}"
        );
    }
}
