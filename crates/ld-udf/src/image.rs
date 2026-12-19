//! Assembles a DVD-Video disc image: UDF 1.02 with an ISO 9660 bridge.
//!
//! The sectors, in order:
//!
//! | Sector | What |
//! |---|---|
//! | 0–15 | system area, zeros |
//! | 16, 17 | ISO 9660 primary volume descriptor and set terminator |
//! | 18–20 | UDF volume recognition sequence (`BEA01`, `NSR02`, `TEA01`) |
//! | 32–37, 48–53 | UDF main and reserve volume descriptor sequences |
//! | 64, 65 | UDF logical volume integrity descriptor and terminating descriptor |
//! | 256 | UDF anchor volume descriptor pointer |
//! | 257– | the UDF partition: file set descriptor, terminating descriptor, the file entries and file identifiers of the root, `VIDEO_TS` and `AUDIO_TS`, the file entries of the files; the ISO 9660 L and M path tables and directories of the root, `VIDEO_TS` and `AUDIO_TS`; then the `VIDEO_TS` files from `VIDEO_TS.IFO` to the end of the last title set, as [`layout`](crate::layout) places them, any space between them zeros |
//! | last | UDF anchor volume descriptor pointer |
//!
//! Both file systems share the file data: each file is one extent, recorded once. The
//! UDF partition runs to the end of the last title set and holds no free space. Every
//! date is the epoch; every name and identifier is fixed or comes from the file names,
//! so the image depends on nothing but the files and the epoch.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

use crate::error::{Error, IoContext, Result};
use crate::iso9660;
use crate::layout::{DvdFile, DvdLayout, SECTOR, sectors};
use crate::udf::{self, Entry, Identifier, Sequence};

/// The first sector of the ISO 9660 volume descriptors.
const ISO_DESCRIPTORS: u32 = 16;
/// The first sector of the UDF volume recognition sequence.
const RECOGNITION: u32 = 18;
/// The UDF main and reserve volume descriptor sequences.
const MAIN: Sequence = Sequence { start: 32 };
const RESERVE: Sequence = Sequence { start: 48 };
/// The UDF logical volume integrity sequence.
const INTEGRITY: u32 = 64;
/// The first UDF anchor volume descriptor pointer (ECMA-167 3/8.4.2.1).
const ANCHOR: u32 = 256;
/// The first sector of the UDF partition.
const PARTITION_START: u32 = 257;

/// The unique ID of the first file or directory after the root (UDF 3.2.1.1 keeps 1 to
/// 15 back).
const FIRST_UNIQUE: u64 = 16;

const BLOCK: usize = SECTOR as usize;

/// A directory's data: its records or descriptors, laid end to end.
struct DirData {
    bytes: Vec<u8>,
}

impl DirData {
    fn sectors(&self) -> u32 {
        sectors(self.bytes.len() as u64)
    }
}

/// The file identifier descriptors of a directory whose data starts at `block`.
fn identifiers(block: u32, ids: &[Identifier<'_>]) -> DirData {
    let mut bytes = Vec::new();
    for id in ids {
        let at = block + u32::try_from(bytes.len() / BLOCK).expect("small");
        bytes.extend(udf::file_identifier(at, id));
    }
    DirData { bytes }
}

/// The ISO 9660 directory records of a directory, none crossing a sector boundary
/// (ECMA-119 6.8.1.1), the last sector padded with zeros.
fn records(records: Vec<Vec<u8>>) -> DirData {
    let mut bytes = Vec::new();
    for record in records {
        let room = BLOCK - bytes.len() % BLOCK;
        if record.len() > room {
            bytes.resize(bytes.len() + room, 0);
        }
        bytes.extend(record);
    }
    bytes.resize(bytes.len().next_multiple_of(BLOCK), 0);
    DirData { bytes }
}

/// The ISO 9660 name of a `VIDEO_TS` file, with its version number.
fn iso_name(name: &str) -> Vec<u8> {
    format!("{name};1").into_bytes()
}

/// The sector `block` of the partition.
fn sector_of(block: u32) -> u32 {
    PARTITION_START + block
}

/// The image being assembled: everything before `VIDEO_TS.IFO`.
struct Metadata {
    bytes: Vec<u8>,
}

impl Metadata {
    fn put(&mut self, sector: u32, data: &[u8]) {
        let at = sector as usize * BLOCK;
        if self.bytes.len() < at + data.len() {
            self.bytes
                .resize((at + data.len()).next_multiple_of(BLOCK), 0);
        }
        self.bytes[at..at + data.len()].copy_from_slice(data);
    }
}

/// The output file, written front to back.
struct Output<'a> {
    file: BufWriter<File>,
    path: &'a Path,
    /// The bytes written so far.
    at: u64,
}

impl Output<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.file.write_all(bytes).at(self.path)?;
        self.at += bytes.len() as u64;
        Ok(())
    }

    /// Writes zeros up to the start of `sector`.
    fn zeros_to(&mut self, sector: u32) -> Result<()> {
        let to = u64::from(sector) * u64::from(SECTOR);
        let zeros = [0; BLOCK];
        while self.at < to {
            let n = usize::try_from((to - self.at).min(BLOCK as u64)).expect("a sector");
            self.write(&zeros[..n])?;
        }
        Ok(())
    }

    /// Copies the file `file` in, then zeros to the end of its last sector.
    fn copy(&mut self, file: &DvdFile) -> Result<()> {
        let source = File::open(&file.path).at(&file.path)?;
        let copied = io::copy(&mut source.take(file.size), &mut self.file).at(self.path)?;
        if copied != file.size {
            return Err(Error::Io {
                path: file.path.clone(),
                source: io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("{copied} bytes read of {}; the file changed", file.size),
                ),
            });
        }
        self.at += copied;
        let end = self.at.next_multiple_of(u64::from(SECTOR));
        let zeros = [0; BLOCK];
        let n = usize::try_from(end - self.at).expect("under a sector");
        self.write(&zeros[..n])
    }
}

/// Writes the disc image of `layout`, dated at `epoch`, to `path`.
pub(crate) fn write(path: &Path, layout: &DvdLayout, epoch: u64) -> Result<()> {
    let mut by_name: Vec<&DvdFile> = layout.files.iter().collect();
    by_name.sort_by(|a, b| a.name.cmp(&b.name));
    let file_count = u32::try_from(by_name.len()).expect("under 1300 files");

    // The UDF partition: blocks 0 and 1 hold the file set descriptor and its
    // terminating descriptor, then come the directories (file entry, then file
    // identifiers) and the file entries of the files.
    const ROOT_ENTRY: u32 = 2;
    let root_unique = 0;
    let video_unique = FIRST_UNIQUE;
    let audio_unique = FIRST_UNIQUE + 1;
    let file_unique = |i: usize| FIRST_UNIQUE + 2 + i as u64;

    // A directory's file identifiers record where its entries are, but their length
    // depends only on the names, so every block can be given out first.
    let length = |names: &[Option<&str>]| -> u32 {
        let bytes: usize = names.iter().map(|n| udf::identifier_length(*n)).sum();
        sectors(bytes as u64)
    };
    let root_fids = ROOT_ENTRY + 1;
    let video_entry = root_fids + length(&[None, Some("AUDIO_TS"), Some("VIDEO_TS")]);
    let video_fids = video_entry + 1;
    let mut video_names = vec![None];
    video_names.extend(by_name.iter().map(|f| Some(f.name.as_str())));
    let audio_entry = video_fids + length(&video_names);
    let audio_fids = audio_entry + 1;
    let first_file_entry = audio_fids + length(&[None]);
    let file_entry = |i: usize| first_file_entry + u32::try_from(i).expect("small");
    let udf_end = sector_of(first_file_entry + file_count);

    let root_dir = identifiers(
        root_fids,
        &[
            Identifier {
                name: None,
                directory: true,
                entry: ROOT_ENTRY,
                unique: root_unique,
            },
            Identifier {
                name: Some("AUDIO_TS"),
                directory: true,
                entry: audio_entry,
                unique: audio_unique,
            },
            Identifier {
                name: Some("VIDEO_TS"),
                directory: true,
                entry: video_entry,
                unique: video_unique,
            },
        ],
    );
    let mut video_ids = vec![Identifier {
        name: None,
        directory: true,
        entry: ROOT_ENTRY,
        unique: root_unique,
    }];
    video_ids.extend(by_name.iter().enumerate().map(|(i, f)| Identifier {
        name: Some(f.name.as_str()),
        directory: false,
        entry: file_entry(i),
        unique: file_unique(i),
    }));
    let video_dir = identifiers(video_fids, &video_ids);
    let audio_dir = identifiers(
        audio_fids,
        &[Identifier {
            name: None,
            directory: true,
            entry: ROOT_ENTRY,
            unique: root_unique,
        }],
    );

    // The ISO 9660 path tables and directories, after the UDF metadata. The path table
    // lists the root, then its subdirectories by name.
    let path_table_size = [&b"\0"[..], b"AUDIO_TS", b"VIDEO_TS"]
        .iter()
        .map(|n| iso9660::path_record_length(n))
        .sum::<usize>();
    let path_table_sectors = sectors(path_table_size as u64);
    let l_path_table = udf_end;
    let m_path_table = l_path_table + path_table_sectors;
    let iso_root = m_path_table + path_table_sectors;
    // Every directory's records but `VIDEO_TS`'s fit a sector.
    let iso_video = iso_root + 1;
    let video_records_len = {
        let mut names: Vec<Vec<u8>> = vec![vec![0], vec![1]];
        names.extend(by_name.iter().map(|f| iso_name(&f.name)));
        records(
            names
                .iter()
                .map(|n| vec![0; iso9660::record_length(n.len())])
                .collect(),
        )
        .sectors()
    };
    let iso_audio = iso_video + video_records_len;
    let video_ts = iso_audio + 1;
    let partition_end = video_ts + layout.sectors;
    let last_anchor = partition_end;
    let total = last_anchor + 1;
    let start_of = |f: &DvdFile| video_ts + f.start;

    let volume = udf::Volume {
        epoch,
        partition_start: PARTITION_START,
        partition_length: partition_end - PARTITION_START,
        integrity: INTEGRITY,
    };

    let mut meta = Metadata { bytes: Vec::new() };

    // ISO 9660 volume descriptors.
    meta.put(
        ISO_DESCRIPTORS,
        &iso9660::primary_volume(&iso9660::Volume {
            epoch,
            sectors: total,
            path_table_size: u32::try_from(path_table_size).expect("small"),
            l_path_table,
            m_path_table,
            root: iso_root,
            root_length: SECTOR,
        }),
    );
    meta.put(ISO_DESCRIPTORS + 1, &iso9660::terminator());

    // UDF volume structure.
    for (i, descriptor) in udf::recognition_sequence().iter().enumerate() {
        meta.put(RECOGNITION + u32::try_from(i).expect("3"), descriptor);
    }
    for sequence in [MAIN, RESERVE] {
        for (i, descriptor) in udf::volume_descriptors(&volume, sequence)
            .iter()
            .enumerate()
        {
            meta.put(sequence.start + u32::try_from(i).expect("6"), descriptor);
        }
    }
    meta.put(
        INTEGRITY,
        &udf::integrity(&volume, file_unique(by_name.len()), file_count, 3),
    );
    meta.put(INTEGRITY + 1, &udf::terminating(INTEGRITY + 1));
    meta.put(ANCHOR, &udf::anchor(ANCHOR, MAIN, RESERVE));

    // The UDF file set and files.
    meta.put(sector_of(0), &udf::file_set(&volume, ROOT_ENTRY));
    meta.put(sector_of(1), &udf::terminating(1));
    for (entry, data, dir, unique, links) in [
        // The root is its own parent and the parent of both directories.
        (ROOT_ENTRY, root_fids, &root_dir, root_unique, 3),
        (video_entry, video_fids, &video_dir, video_unique, 1),
        (audio_entry, audio_fids, &audio_dir, audio_unique, 1),
    ] {
        let fe = Entry {
            directory: true,
            length: dir.bytes.len() as u64,
            data,
            links,
            unique,
        };
        meta.put(sector_of(entry), &udf::file_entry(&volume, entry, &fe));
        meta.put(sector_of(data), &dir.bytes);
    }
    for (i, file) in by_name.iter().enumerate() {
        let fe = Entry {
            directory: false,
            length: file.size,
            data: start_of(file) - PARTITION_START,
            links: 1,
            unique: file_unique(i),
        };
        let block = file_entry(i);
        meta.put(sector_of(block), &udf::file_entry(&volume, block, &fe));
    }

    // The ISO 9660 path tables and directories.
    let dirs: [(&[u8], u32); 3] = [
        (b"\0", iso_root),
        (b"AUDIO_TS", iso_audio),
        (b"VIDEO_TS", iso_video),
    ];
    for (table, big_endian) in [(l_path_table, false), (m_path_table, true)] {
        let mut bytes = Vec::new();
        // The root is directory 1, and the parent of every directory.
        for (name, extent) in dirs {
            bytes.extend(iso9660::path_record(name, extent, 1, big_endian));
        }
        meta.put(table, &bytes);
    }
    let dir_record = |id: &[u8], extent: u32, length: u32| {
        iso9660::directory_record(id, extent, length, true, epoch)
    };
    let video_length = video_records_len * SECTOR;
    let root_records = records(vec![
        dir_record(&[0], iso_root, SECTOR),
        dir_record(&[1], iso_root, SECTOR),
        dir_record(b"AUDIO_TS", iso_audio, SECTOR),
        dir_record(b"VIDEO_TS", iso_video, video_length),
    ]);
    let mut video_records = vec![
        dir_record(&[0], iso_video, video_length),
        dir_record(&[1], iso_root, SECTOR),
    ];
    video_records.extend(by_name.iter().map(|f| {
        let length = u32::try_from(f.size).expect("at most MAX_FILE_SIZE");
        iso9660::directory_record(&iso_name(&f.name), start_of(f), length, false, epoch)
    }));
    let video_records = records(video_records);
    assert_eq!(video_records.sectors(), video_records_len);
    let audio_records = records(vec![
        dir_record(&[0], iso_audio, SECTOR),
        dir_record(&[1], iso_root, SECTOR),
    ]);
    meta.put(iso_root, &root_records.bytes);
    meta.put(iso_video, &video_records.bytes);
    meta.put(iso_audio, &audio_records.bytes);
    assert!(meta.bytes.len() <= video_ts as usize * BLOCK);

    let file = File::create(path).at(path)?;
    let mut out = Output {
        file: BufWriter::new(file),
        path,
        at: 0,
    };
    out.write(&meta.bytes)?;
    for file in &layout.files {
        out.zeros_to(start_of(file))?;
        out.copy(file)?;
    }
    out.zeros_to(last_anchor)?;
    let mut anchor = udf::anchor(last_anchor, MAIN, RESERVE);
    anchor.resize(BLOCK, 0);
    out.write(&anchor)?;
    let file = out.file.into_inner().map_err(|e| Error::Io {
        path: path.to_owned(),
        source: e.into_error(),
    })?;
    file.sync_all().at(path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ld_testkit::{ScratchDir, VideoTsBuilder};

    use super::*;
    use crate::fixup::normalise;
    use crate::layout::plan;
    use crate::writer::video_ts_files;

    const EPOCH: u64 = 1_000_000_000;

    /// The rewrite made on genisoimage's output checks the layout of `VIDEO_TS` and
    /// sets what genisoimage leaves varying to what this writer records, so it finds
    /// the native image already as it would make it.
    #[test]
    fn the_genisoimage_rewrite_accepts_the_image_and_changes_nothing() {
        let dir = ScratchDir::new("ld-udf-image-rewrite");
        let video_ts = dir.join("VIDEO_TS");
        fs::create_dir(&video_ts).unwrap();
        VideoTsBuilder::new()
            .reserved_after_vmg_ifo(20)
            .title_set(3, 10, 5)
            .title_set(2, 0, 4)
            .write(&video_ts)
            .unwrap();
        let layout = plan(&video_ts, &video_ts_files(&video_ts).unwrap()).unwrap();
        let path = dir.join("disc.iso");
        write(&path, &layout, EPOCH).unwrap();
        let written = fs::read(&path).unwrap();
        let fixups = normalise(&path, EPOCH).unwrap();
        assert_eq!(fixups.udf_descriptors, 4);
        assert_eq!(fixups.pad_sectors, 20);
        assert_eq!(fixups.dirty_pad_sectors, 0);
        assert!(
            fs::read(&path).unwrap() == written,
            "the rewrite changed the image"
        );
    }
}
