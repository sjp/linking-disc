//! Writes a synthetic `VIDEO_TS` as a disc image with the native writer, checks that
//! two writes from separate directories give the same bytes, that every file sits
//! where the IFOs say, and reads the image back through both file systems: with a
//! small UDF reader here, the ISO 9660 reader, and `isoinfo`, `udfinfo`, `7z` and
//! `xorriso` where they are installed. Where genisoimage is installed, the image is
//! compared with the one it writes: the same files, laid out alike.

use std::collections::BTreeMap;
use std::fs;
use std::process::{Command, Stdio};

use ld_cache::tools::find_in_path;
use ld_cache::{Cache, ExternalTool, ToolPin};
use ld_source::{EntryKind, SourceIso};
use ld_testkit::{ScratchDir, VideoTsBuilder};
use ld_udf::{Error, GenisoimageWriter, ImageWriter, MAX_EPOCH, MAX_FILE_SIZE, NativeWriter};

/// The epoch the tests write with: 2001-09-09 01:46:40 UTC.
const EPOCH: u64 = 1_000_000_000;

const SECTOR: usize = 2048;

/// The sectors reserved after the video manager's IFO, which the writer pads.
const RESERVED: usize = 20;

fn search_path() -> std::ffi::OsString {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    path
}

fn scratch(name: &str) -> ScratchDir {
    ScratchDir::new(&format!("ld-udf-native-{name}"))
}

/// A video manager without a menu VOB, its IFO followed by reserved sectors, and three
/// title sets, one without a menu.
fn builder() -> VideoTsBuilder {
    VideoTsBuilder::new()
        .reserved_after_vmg_ifo(u32::try_from(RESERVED).unwrap())
        .title_set(3, 10, 5)
        .title_set(2, 0, 4)
        .title_set(1, 2, 3)
}

/// Runs `program` with `args` if it is installed, returning its standard output.
fn run(program: &str, args: &[&str]) -> Option<String> {
    let Some(path) = find_in_path(program, &search_path()) else {
        eprintln!("skipped: {program} is not installed");
        return None;
    };
    let output = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{program} {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn le16(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

fn le32(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

fn be32(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

/// Checks the UDF descriptor tag at the start of `descriptor` (ECMA-167 3/7.2): its
/// identifier, location, checksum and CRC.
fn check_tag(descriptor: &[u8], id: usize, location: usize) {
    assert_eq!(le16(descriptor, 0), id, "tag identifier at {location}");
    assert_eq!(le32(descriptor, 12), location, "tag location of {id}");
    let checksum = descriptor[..16]
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 4)
        .fold(0_u8, |sum, (_, b)| sum.wrapping_add(*b));
    assert_eq!(descriptor[4], checksum, "checksum of {id} at {location}");
    let length = le16(descriptor, 10);
    let mut crc: u16 = 0;
    for &byte in &descriptor[16..16 + length] {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            };
        }
    }
    assert_eq!(
        le16(descriptor, 8),
        usize::from(crc),
        "CRC of {id} at {location}"
    );
}

/// The data of the file entry at block `entry` of the partition starting at sector
/// `partition` of `image`, and whether it is a directory.
fn file_data(image: &[u8], partition: usize, entry: usize) -> (&[u8], bool) {
    let fe = &image[(partition + entry) * SECTOR..(partition + entry + 1) * SECTOR];
    check_tag(&fe[..176 + le32(fe, 168) + le32(fe, 172)], 261, entry);
    let directory = fe[27] == 4;
    let length = usize::try_from(u64::from_le_bytes(fe[56..64].try_into().unwrap())).unwrap();
    if length == 0 {
        return (&[], directory);
    }
    assert_eq!(le32(fe, 172), 8, "one short allocation descriptor");
    let ad = 176 + le32(fe, 168);
    assert_eq!(le32(fe, ad) & 0x3fff_ffff, length);
    let start = (partition + le32(fe, ad + 4)) * SECTOR;
    (&image[start..start + length], directory)
}

/// Every file of the UDF file system of `image`, by path, read through the anchor, the
/// volume descriptors, the file set and the directories, checking every tag.
fn udf_files(image: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let sector = |n: usize| &image[n * SECTOR..(n + 1) * SECTOR];
    let anchor = sector(256);
    check_tag(anchor, 2, 256);
    let last = image.len() / SECTOR - 1;
    check_tag(sector(last), 2, last);
    let (mut partition, mut file_set) = (None, None);
    let main = le32(anchor, 20);
    for n in main..main + le32(anchor, 16) / SECTOR {
        let d = sector(n);
        match le16(d, 0) {
            5 => partition = Some(le32(d, 188)),
            6 => file_set = Some(le32(d, 252)),
            8 => break,
            _ => {}
        }
    }
    let partition = partition.unwrap();
    let block = |n: usize| sector(partition + n);
    let file_set = file_set.unwrap();
    check_tag(block(file_set), 256, file_set);
    let root = le32(block(file_set), 404);

    let data = |entry: usize| file_data(image, partition, entry);
    let mut files = BTreeMap::new();
    let mut dirs = vec![(String::new(), root)];
    while let Some((path, entry)) = dirs.pop() {
        let (fids, directory) = data(entry);
        assert!(directory, "{path}");
        let start = (partition + le32(block(entry), 176 + 4)) * SECTOR;
        let mut at = 0;
        while at < fids.len() {
            let fid = &fids[at..];
            let length = (38 + le16(fid, 36) + usize::from(fid[19])).next_multiple_of(4);
            check_tag(&fid[..length], 257, (start + at) / SECTOR - partition);
            let characteristics = fid[18];
            let entry = le32(fid, 24);
            if characteristics & 0x08 == 0 {
                let name_at = 38 + le16(fid, 36);
                assert_eq!(fid[name_at], 8, "8-bit compressed Unicode");
                let name =
                    std::str::from_utf8(&fid[name_at + 1..name_at + usize::from(fid[19])]).unwrap();
                let path = if path.is_empty() {
                    name.to_owned()
                } else {
                    format!("{path}/{name}")
                };
                if characteristics & 0x02 != 0 {
                    files.insert(format!("{path}/"), Vec::new());
                    dirs.push((path, entry));
                } else {
                    let (bytes, directory) = data(entry);
                    assert!(!directory, "{path}");
                    files.insert(path, bytes.to_vec());
                }
            }
            at += length;
        }
    }
    files
}

#[test]
fn a_synthetic_video_ts_writes_the_same_image_from_two_directories_that_every_reader_reads() {
    let dir = scratch("image");
    let builder = builder();
    // The same files in two directories, written in opposite orders.
    for (copy, reverse) in [("a", false), ("b", true)] {
        let video_ts = dir.join(copy).join("VIDEO_TS");
        fs::create_dir_all(&video_ts).unwrap();
        let staging = dir.join(format!("{copy}-staging"));
        fs::create_dir(&staging).unwrap();
        builder.write(&staging).unwrap();
        let mut names = builder.file_names();
        if reverse {
            names.reverse();
        }
        for name in names {
            fs::rename(staging.join(&name), video_ts.join(&name)).unwrap();
        }
    }

    let images: Vec<Vec<u8>> = ["a", "b"]
        .iter()
        .map(|copy| {
            let cache = Cache::new(dir.join(copy).join("cache"));
            let writer = NativeWriter::new(cache, EPOCH).unwrap();
            let video_ts = dir.join(copy).join("VIDEO_TS");
            let image = writer.write_image(&video_ts).unwrap();
            // A second write is a cache hit.
            assert_eq!(writer.write_image(&video_ts).unwrap(), image);
            fs::read(&image.path).unwrap()
        })
        .collect();
    assert!(images[0] == images[1], "the two images differ");
    let image = &images[0];
    assert_eq!(image.len() % SECTOR, 0);
    let path = dir.join("disc.iso");
    fs::write(&path, image).unwrap();
    let inputs: BTreeMap<String, Vec<u8>> = builder
        .file_names()
        .into_iter()
        .map(|name| {
            let bytes = fs::read(dir.join("a/VIDEO_TS").join(&name)).unwrap();
            (format!("VIDEO_TS/{name}"), bytes)
        })
        .collect();

    // The volume descriptors are dated at the epoch.
    let pvd = &image[16 * SECTOR..17 * SECTOR];
    assert_eq!(&pvd[1..6], b"CD001");
    assert_eq!(&pvd[813..830], b"2001090901464000\0", "creation date");
    assert_eq!(
        u32::from_le_bytes(pvd[80..84].try_into().unwrap()) as usize,
        image.len() / SECTOR,
        "the volume space is the image"
    );

    // Through UDF: the directories, and every file with the same bytes.
    let udf = udf_files(image);
    let mut expected: BTreeMap<String, Vec<u8>> = inputs.clone();
    expected.insert("AUDIO_TS/".to_owned(), Vec::new());
    expected.insert("VIDEO_TS/".to_owned(), Vec::new());
    assert!(udf == expected, "the UDF files differ: {:?}", udf.keys());

    // Through ISO 9660: VIDEO_TS before AUDIO_TS, the files in DVD-Video order, each
    // with the same bytes.
    let mut iso = SourceIso::open(&path).unwrap();
    let mut dirs: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::Dir)
        .map(|e| (e.extent.lba, e.path.clone()))
        .collect();
    dirs.sort();
    let dirs: Vec<_> = dirs.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(dirs, ["VIDEO_TS", "AUDIO_TS"]);
    let mut files: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .map(|e| (e.extent, e.path.clone()))
        .collect();
    files.sort();
    let names: Vec<_> = files.iter().map(|(_, p)| p.as_str()).collect();
    let in_order: Vec<_> = builder
        .file_names()
        .iter()
        .map(|n| format!("VIDEO_TS/{n}"))
        .collect();
    assert_eq!(names, in_order);
    for (extent, name) in &files {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut iso.open_extent(*extent).unwrap(), &mut bytes).unwrap();
        assert!(bytes == inputs[name], "{name} differs through ISO 9660");
    }

    // Every file starts where the IFOs say, relative to VIDEO_TS.IFO.
    let start: BTreeMap<&str, usize> = files
        .iter()
        .map(|(extent, name)| (&name["VIDEO_TS/".len()..], extent.lba as usize))
        .collect();
    let ifo = start["VIDEO_TS.IFO"];
    let at = |name: &str| start[name] - ifo;
    let vmg = &inputs["VIDEO_TS/VIDEO_TS.IFO"];
    assert_eq!(at("VIDEO_TS.BUP"), be32(vmg, 12) - be32(vmg, 28));
    let table = be32(vmg, 196) * SECTOR;
    for set in 1..=3 {
        let entry = table + 8 + (set - 1) * 12;
        assert_eq!(usize::from(vmg[entry + 6]), set);
        let vts_start = be32(vmg, entry + 8);
        let vts = &inputs[&format!("VIDEO_TS/VTS_{set:02}_0.IFO")];
        assert_eq!(at(&format!("VTS_{set:02}_0.IFO")), vts_start);
        if be32(vts, 192) != 0 {
            assert_eq!(
                at(&format!("VTS_{set:02}_0.VOB")),
                vts_start + be32(vts, 192)
            );
        }
        assert_eq!(
            at(&format!("VTS_{set:02}_1.VOB")),
            vts_start + be32(vts, 196)
        );
        assert_eq!(
            at(&format!("VTS_{set:02}_0.BUP")),
            vts_start + be32(vts, 12) - be32(vts, 28)
        );
    }

    // The reserved sectors after VIDEO_TS.IFO are zeros, and the image ends with the
    // last title set and the anchor after it.
    let padding = ifo + 2;
    assert_eq!(at("VIDEO_TS.BUP"), 2 + RESERVED);
    assert!(
        image[padding * SECTOR..(padding + RESERVED) * SECTOR]
            .iter()
            .all(|b| *b == 0),
        "the padding is not zero"
    );
    let last_set = be32(vmg, table + 8 + 2 * 12 + 8);
    let vts3 = &inputs["VIDEO_TS/VTS_03_0.IFO"];
    assert_eq!(
        image.len() / SECTOR,
        ifo + last_set + be32(vts3, 12) + 1 + 1
    );

    let path_arg = path.to_str().unwrap();
    if let Some(info) = run("isoinfo", &["-d", "-i", path_arg]) {
        for line in [
            "Volume id: LINKING_DISC",
            "Volume set id: LINKING_DISC",
            "Application id: LINKING_DISC",
            "System id: ",
            "Publisher id: ",
            "Data preparer id: ",
            "NO Joliet present",
            "NO Rock Ridge present",
        ] {
            assert!(info.lines().any(|l| l == line), "no {line} in\n{info}");
        }
    }
    if let Some(listing) = run("isoinfo", &["-l", "-i", path_arg]) {
        for name in builder.file_names() {
            assert!(
                listing.contains(&format!("{name};1")),
                "no {name} in\n{listing}"
            );
        }
    }
    if let Some(info) = run("udfinfo", &[path_arg]) {
        for line in [
            "label=LINKING_DISC",
            "vsid=LINKING_DISC",
            "fsid=LINKING_DISC",
            "uuid=3b9aca0000000000",
            "udfrev=1.02",
            "integrity=closed",
            "accesstype=readonly",
            "numfiles=13",
            "numdirs=3",
            "freeblocks=0",
        ] {
            assert!(info.lines().any(|l| l == line), "no {line} in\n{info}");
        }
    }
    for kind in ["iso", "udf"] {
        let out = dir.join(format!("7z-{kind}"));
        let Some(listing) = run("7z", &["l", &format!("-t{kind}"), path_arg]) else {
            break;
        };
        for name in builder.file_names() {
            assert!(listing.contains(&name), "7z ({kind}) does not list {name}");
        }
        run(
            "7z",
            &[
                "x",
                &format!("-t{kind}"),
                &format!("-o{}", out.display()),
                path_arg,
            ],
        );
        for (name, bytes) in &inputs {
            assert!(
                fs::read(out.join(name)).unwrap() == *bytes,
                "{name} differs as 7z extracts it ({kind})"
            );
        }
        assert!(out.join("AUDIO_TS").is_dir());
    }
    if let Some(listing) = run("xorriso", &["-indev", path_arg, "-find", "/", "-type", "f"]) {
        let found = listing.lines().filter(|l| l.contains("/VIDEO_TS/")).count();
        assert_eq!(found, builder.file_names().len(), "{listing}");
    }
}

#[test]
fn the_epoch_must_fit_an_iso_9660_date() {
    let dir = scratch("epoch");
    let cache = Cache::new(dir.to_path_buf());
    for epoch in [0, MAX_EPOCH + 1] {
        let error = NativeWriter::new(cache.clone(), epoch).unwrap_err();
        assert!(matches!(error, Error::EpochOutOfRange(e) if e == epoch));
    }
    NativeWriter::new(cache, MAX_EPOCH).unwrap();
}

#[test]
fn video_ts_must_hold_dvd_video_files_where_the_ifos_say() {
    let dir = scratch("inputs");
    let writer = NativeWriter::new(Cache::new(dir.join("cache")), EPOCH).unwrap();
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    fs::write(video_ts.join("VTS_01_0.IFO"), [0; SECTOR]).unwrap();
    assert!(matches!(
        writer.write_image(&video_ts),
        Err(Error::NoVideoManager(_))
    ));
    fs::remove_file(video_ts.join("VTS_01_0.IFO")).unwrap();

    builder().write(&video_ts).unwrap();
    fs::write(video_ts.join("NOTES.TXT"), b"notes").unwrap();
    let error = writer.write_image(&video_ts).unwrap_err();
    assert!(
        matches!(&error, Error::VideoTs { reason, .. } if reason.contains("NOTES.TXT")),
        "{error}"
    );
    fs::remove_file(video_ts.join("NOTES.TXT")).unwrap();

    // A title VOB too long for the space its IFO gives it.
    let vob = video_ts.join("VTS_02_1.VOB");
    fs::write(&vob, vec![1; 5 * SECTOR]).unwrap();
    let error = writer.write_image(&video_ts).unwrap_err();
    assert!(
        matches!(&error, Error::VideoTs { reason, .. } if reason.contains("runs into VTS_02_0.BUP")),
        "{error}"
    );

    // A file larger than one extent holds (sparse, so it takes no space).
    let file = fs::File::create(&vob).unwrap();
    file.set_len(MAX_FILE_SIZE + 1).unwrap();
    drop(file);
    let error = writer.write_image(&video_ts).unwrap_err();
    assert!(
        matches!(&error, Error::FileTooLarge { size, .. } if *size == MAX_FILE_SIZE + 1),
        "{error}"
    );
}

#[test]
fn a_manager_menu_vob_the_ifo_records_but_no_file_holds_is_padding() {
    // As dvdauthor leaves the video manager of a disc without first-play menus.
    let dir = scratch("absent-menu");
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    let builder = VideoTsBuilder::new().vmg_menu(18).title_set(2, 3, 4);
    builder.write(&video_ts).unwrap();
    fs::remove_file(video_ts.join("VIDEO_TS.VOB")).unwrap();
    let writer = NativeWriter::new(Cache::new(dir.join("cache")), EPOCH).unwrap();
    let image = writer.write_image(&video_ts).unwrap();
    let path = image.path;
    let image = fs::read(&path).unwrap();
    let files = iso_files(&path);
    let names: Vec<_> = files.keys().map(|n| &n["VIDEO_TS/".len()..]).collect();
    assert!(!names.contains(&"VIDEO_TS.VOB"), "{names:?}");
    let vmg = &files["VIDEO_TS/VIDEO_TS.IFO"].1;
    let ifo = SourceIso::open(&path)
        .unwrap()
        .find_file("VIDEO_TS/VIDEO_TS.IFO")
        .unwrap()
        .extent
        .lba as usize;
    let menu = be32(vmg, 192);
    assert_eq!(files["VIDEO_TS/VIDEO_TS.BUP"].0, menu + 18);
    assert!(
        image[(ifo + menu) * SECTOR..(ifo + menu + 18) * SECTOR]
            .iter()
            .all(|b| *b == 0),
        "the menu VOB's space is not zero"
    );
}

#[test]
fn a_manager_menu_and_title_vobs_in_several_parts_are_laid_out_in_order() {
    let dir = scratch("parts");
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    // A manager with a menu VOB, and a title set whose title VOB is split in three:
    // VTS_01_1.VOB keeps the first part's sectors; the other parts follow it.
    let builder = VideoTsBuilder::new().vmg_menu(3).title_set(2, 1, 6);
    builder.write(&video_ts).unwrap();
    let title = fs::read(video_ts.join("VTS_01_1.VOB")).unwrap();
    for (part, range) in [(1, 0..2), (2, 2..5), (3, 5..6)] {
        fs::write(
            video_ts.join(format!("VTS_01_{part}.VOB")),
            &title[range.start * SECTOR..range.end * SECTOR],
        )
        .unwrap();
    }
    let writer = NativeWriter::new(Cache::new(dir.join("cache")), EPOCH).unwrap();
    let image = writer.write_image(&video_ts).unwrap();
    let mut iso = SourceIso::open(&image.path).unwrap();
    let mut files: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .map(|e| (e.extent, e.path.clone()))
        .collect();
    files.sort();
    let ifo = files[0].0.lba;
    let placed: Vec<(u32, &str)> = files
        .iter()
        .map(|(e, p)| (e.lba - ifo, &p["VIDEO_TS/".len()..]))
        .collect();
    assert_eq!(
        placed,
        [
            (0, "VIDEO_TS.IFO"),
            (2, "VIDEO_TS.VOB"),
            (5, "VIDEO_TS.BUP"),
            (7, "VTS_01_0.IFO"),
            (9, "VTS_01_0.VOB"),
            (10, "VTS_01_1.VOB"),
            (12, "VTS_01_2.VOB"),
            (15, "VTS_01_3.VOB"),
            (16, "VTS_01_0.BUP"),
        ]
    );
    for (extent, name) in &files {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut iso.open_extent(*extent).unwrap(), &mut bytes).unwrap();
        assert!(bytes == fs::read(dir.join(name)).unwrap(), "{name} differs");
    }
    let image = fs::read(&image.path).unwrap();
    let udf = udf_files(&image);
    assert_eq!(udf.len(), files.len() + 2);
}

#[test]
fn many_title_sets_take_directories_of_several_sectors() {
    let dir = scratch("many");
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    let builder = (0..60).fold(VideoTsBuilder::new(), |b, _| b.title_set(1, 1, 1));
    builder.write(&video_ts).unwrap();
    let writer = NativeWriter::new(Cache::new(dir.join("cache")), EPOCH).unwrap();
    let image = writer.write_image(&video_ts).unwrap();
    let mut iso = SourceIso::open(&image.path).unwrap();
    let video = iso
        .entries()
        .iter()
        .find(|e| e.path == "VIDEO_TS")
        .unwrap()
        .extent;
    assert!(video.length > 2 * SECTOR as u32, "{video:?}");
    let mut files: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .map(|e| (e.extent, e.path.clone()))
        .collect();
    files.sort();
    let names: Vec<_> = files.iter().map(|(_, p)| &p["VIDEO_TS/".len()..]).collect();
    assert_eq!(names, builder.file_names());
    let mut inputs = BTreeMap::new();
    for (extent, name) in &files {
        let bytes = fs::read(dir.join(name)).unwrap();
        let mut read = Vec::new();
        std::io::Read::read_to_end(&mut iso.open_extent(*extent).unwrap(), &mut read).unwrap();
        assert!(read == bytes, "{name} differs through ISO 9660");
        inputs.insert(name.clone(), bytes);
    }
    let path = image.path.to_str().unwrap();
    if let Some(info) = run("udfinfo", &[path]) {
        let line = format!("numfiles={}", files.len());
        assert!(info.lines().any(|l| l == line), "no {line} in\n{info}");
    }
    if let Some(listing) = run("7z", &["l", "-tudf", path]) {
        let line = format!("{} files, 2 folders", files.len());
        assert!(listing.contains(&line), "no {line} in\n{listing}");
    }
    let image = fs::read(&image.path).unwrap();
    let mut udf = udf_files(&image);
    for name in ["AUDIO_TS/", "VIDEO_TS/"] {
        assert_eq!(udf.remove(name), Some(Vec::new()));
    }
    assert!(udf == inputs, "the UDF files differ");
}

/// The files of the image at `path` through ISO 9660, by path, each with the sector it
/// starts at relative to `VIDEO_TS.IFO`.
fn iso_files(path: &std::path::Path) -> BTreeMap<String, (usize, Vec<u8>)> {
    let mut iso = SourceIso::open(path).unwrap();
    let files: Vec<_> = iso.files().map(|e| (e.path.clone(), e.extent)).collect();
    let ifo = files
        .iter()
        .find(|(name, _)| name == "VIDEO_TS/VIDEO_TS.IFO")
        .unwrap()
        .1
        .lba as usize;
    files
        .into_iter()
        .map(|(name, extent)| {
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut iso.open_extent(extent).unwrap(), &mut bytes).unwrap();
            (name, (extent.lba as usize - ifo, bytes))
        })
        .collect()
}

#[test]
fn both_writers_give_the_same_files_laid_out_alike() {
    let genisoimage =
        match ExternalTool::find(ToolPin::pinned("genisoimage").unwrap(), &search_path()) {
            Ok(tool) => tool,
            Err(ld_cache::Error::ToolNotFound { .. }) => {
                eprintln!("skipped: genisoimage is not installed");
                return;
            }
            Err(e) => panic!("{e}"),
        };
    let dir = scratch("both-writers");
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    builder().write(&video_ts).unwrap();
    let cache = Cache::new(dir.join("cache"));
    let writers: [Box<dyn ImageWriter>; 2] = [
        Box::new(NativeWriter::new(cache.clone(), EPOCH).unwrap()),
        Box::new(GenisoimageWriter::new(cache, genisoimage, EPOCH).unwrap()),
    ];
    let images: Vec<Vec<u8>> = writers
        .iter()
        .map(|writer| fs::read(writer.write_image(&video_ts).unwrap().path).unwrap())
        .collect();
    assert!(images[0] != images[1], "the writers write different bytes");

    // Through UDF, the same directories and files.
    assert!(
        udf_files(&images[0]) == udf_files(&images[1]),
        "the UDF files differ"
    );

    // Through ISO 9660, the same files, each starting at the same sector relative to
    // VIDEO_TS.IFO.
    let [native, genisoimage] = ["native", "genisoimage"].map(|name| {
        let path = dir.join(format!("{name}.iso"));
        fs::write(&path, &images[usize::from(name == "genisoimage")]).unwrap();
        iso_files(&path)
    });
    let layout = |files: &BTreeMap<String, (usize, Vec<u8>)>| -> Vec<(String, usize)> {
        files
            .iter()
            .map(|(name, (at, _))| (name.clone(), *at))
            .collect()
    };
    assert_eq!(layout(&native), layout(&genisoimage));
    assert_eq!(native.len(), builder().file_names().len());
    for (name, (_, bytes)) in &native {
        assert!(*bytes == genisoimage[name].1, "{name} differs");
    }
}
