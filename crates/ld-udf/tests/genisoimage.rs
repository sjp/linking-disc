//! Writes a synthetic `VIDEO_TS` as a disc image with the pinned genisoimage, checks
//! that two writes in separate work caches give the same bytes, and reads the image
//! back with `isoinfo`, `udfinfo` and the ISO 9660 reader. Skipped, with a message,
//! where genisoimage is not installed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ld_cache::tools::find_in_path;
use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_source::{EntryKind, SourceIso};
use ld_testkit::VideoTsBuilder;
use ld_udf::{Error, GenisoimageWriter, ImageWriter, MAX_EPOCH};

/// The epoch the tests write with: 2001-09-09 01:46:40 UTC.
const EPOCH: u64 = 1_000_000_000;

const SECTOR: usize = 2048;

/// The sectors reserved after the video manager's IFO, which genisoimage pads.
const RESERVED: usize = 20;

fn search_path() -> std::ffi::OsString {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    path
}

/// The pinned genisoimage, or `None` (with a message) if it is not installed.
fn genisoimage() -> Option<ExternalTool> {
    match ExternalTool::find(ToolPin::pinned("genisoimage").unwrap(), &search_path()) {
        Ok(tool) => {
            if !tool.matches() {
                eprintln!(
                    "warning: genisoimage is not the pinned version: {}",
                    tool.version()
                );
            }
            Some(tool)
        }
        Err(CacheError::ToolNotFound { .. }) => {
            eprintln!("skipped: genisoimage is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

/// A fresh, empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ld-udf-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A video manager without a menu VOB, its IFO followed by reserved sectors, and two
/// title sets, one without a menu.
fn builder() -> VideoTsBuilder {
    VideoTsBuilder::new()
        .reserved_after_vmg_ifo(u32::try_from(RESERVED).unwrap())
        .title_set(3, 10, 5)
        .title_set(2, 0, 4)
}

/// Runs `program` with `args` if it is installed, returning its standard output.
fn run(program: &str, args: &[&Path]) -> Option<String> {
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
        "{program} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8(output.stdout).unwrap())
}

/// Whether the UDF descriptor tag at the start of `descriptor` has the right checksum
/// and CRC (ECMA-167 3/7.2).
fn tag_is_valid(descriptor: &[u8]) -> bool {
    let checksum = descriptor[..16]
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 4)
        .fold(0_u8, |sum, (_, b)| sum.wrapping_add(*b));
    let length = usize::from(u16::from_le_bytes([descriptor[10], descriptor[11]]));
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
    descriptor[4] == checksum && u16::from_le_bytes([descriptor[8], descriptor[9]]) == crc
}

#[test]
fn a_synthetic_video_ts_writes_the_same_image_twice_that_isoinfo_and_udfinfo_read() {
    let Some(tool) = genisoimage() else {
        return;
    };
    let dir = scratch("image");
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    builder().write(&video_ts).unwrap();

    let images: Vec<Vec<u8>> = ["a", "b"]
        .iter()
        .map(|cache| {
            let cache = Cache::new(dir.join(cache));
            let writer = GenisoimageWriter::new(cache, tool.clone(), EPOCH).unwrap();
            let image = writer.write_image(&video_ts).unwrap();
            // A second write is a cache hit.
            assert_eq!(writer.write_image(&video_ts).unwrap(), image);
            fs::read(&image.path).unwrap()
        })
        .collect();
    assert!(images[0] == images[1], "the two images differ");
    let image = &images[0];
    let path = dir.join("disc.iso");
    fs::write(&path, image).unwrap();

    // The volume descriptors are dated at the epoch.
    let pvd = &image[16 * SECTOR..17 * SECTOR];
    assert_eq!(&pvd[1..6], b"CD001");
    assert_eq!(&pvd[813..830], b"2001090901464000\0", "creation date");
    let udf_pvd = &image[32 * SECTOR..33 * SECTOR];
    assert_eq!(udf_pvd[0], 1, "the UDF primary volume descriptor");
    assert_eq!(
        &udf_pvd[376..388],
        &[0x00, 0x10, 0xd1, 0x07, 9, 9, 1, 46, 40, 0, 0, 0],
        "UDF recording time"
    );

    // The rewritten UDF descriptors (the primary volume descriptor in the main and the
    // reserve sequence, the integrity descriptor and the file set descriptor) still
    // have valid tags.
    for (sector, tag) in [(32, 1), (48, 1), (64, 9), (257, 256)] {
        let descriptor = &image[sector * SECTOR..(sector + 1) * SECTOR];
        assert_eq!(u16::from_le_bytes([descriptor[0], descriptor[1]]), tag);
        assert!(tag_is_valid(descriptor), "the tag at sector {sector}");
    }

    // The files are in DVD-Video order, VIDEO_TS.IFO first, with the same content.
    let mut iso = SourceIso::open(&path).unwrap();
    // The directories are VIDEO_TS then AUDIO_TS, whatever order the file system lists
    // them in.
    let mut dirs: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::Dir)
        .map(|e| (e.extent.lba, e.path.as_str()))
        .collect();
    dirs.sort();
    let dirs: Vec<_> = dirs.iter().map(|(_, p)| *p).collect();
    assert_eq!(dirs, ["VIDEO_TS", "AUDIO_TS"]);
    let mut files: Vec<_> = iso
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .map(|e| (e.extent, e.path.clone()))
        .collect();
    files.sort();
    let names: Vec<_> = files.iter().map(|(_, p)| p.as_str()).collect();
    let expected: Vec<_> = builder()
        .file_names()
        .iter()
        .map(|n| format!("VIDEO_TS/{n}"))
        .collect();
    assert_eq!(names, expected);
    for (extent, name) in &files {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut iso.open_extent(*extent).unwrap(), &mut bytes).unwrap();
        assert!(bytes == fs::read(dir.join(name)).unwrap(), "{name} differs");
    }

    // The reserved sectors after VIDEO_TS.IFO are padding, which is zero.
    let (ifo, _) = &files[0];
    let (bup, _) = &files[1];
    let padding = usize::try_from(ifo.lba).unwrap() + 2;
    assert_eq!(usize::try_from(bup.lba).unwrap(), padding + RESERVED);
    assert!(
        image[padding * SECTOR..(padding + RESERVED) * SECTOR]
            .iter()
            .all(|b| *b == 0),
        "the padding is not zero"
    );

    if let Some(info) = run("isoinfo", &[Path::new("-d"), Path::new("-i"), &path]) {
        assert!(info.contains("Volume id: LINKING_DISC\n"), "{info}");
        assert!(info.contains("Volume set id: LINKING_DISC\n"), "{info}");
        assert!(info.contains("Application id: LINKING_DISC\n"), "{info}");
        assert!(info.contains("System id: \n"), "{info}");
        assert!(info.contains("Publisher id: \n"), "{info}");
        assert!(info.contains("Data preparer id: \n"), "{info}");
    }
    if let Some(info) = run("udfinfo", &[&path]) {
        for line in [
            "label=LINKING_DISC",
            // The epoch and zero processor time.
            "uuid=3b9aca0000000000",
            "udfrev=1.02",
            "integrity=closed",
            "numfiles=9",
            "numdirs=3",
        ] {
            assert!(info.lines().any(|l| l == line), "no {line} in\n{info}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_epoch_must_fit_an_iso_9660_date() {
    let Some(tool) = genisoimage() else {
        return;
    };
    let cache = Cache::new(scratch("epoch"));
    for epoch in [0, MAX_EPOCH + 1] {
        let error = GenisoimageWriter::new(cache.clone(), tool.clone(), epoch).unwrap_err();
        assert!(matches!(error, Error::EpochOutOfRange(e) if e == epoch));
    }
    GenisoimageWriter::new(cache.clone(), tool, MAX_EPOCH).unwrap();
    fs::remove_dir_all(cache.root()).unwrap();
}

#[test]
fn video_ts_must_hold_only_files_and_a_video_manager() {
    let Some(tool) = genisoimage() else {
        return;
    };
    let dir = scratch("inputs");
    let writer = GenisoimageWriter::new(Cache::new(dir.join("cache")), tool, EPOCH).unwrap();
    let video_ts = dir.join("VIDEO_TS");
    fs::create_dir(&video_ts).unwrap();
    fs::write(video_ts.join("VTS_01_0.IFO"), [0; SECTOR]).unwrap();
    assert!(matches!(
        writer.write_image(&video_ts),
        Err(Error::NoVideoManager(_))
    ));
    fs::create_dir(video_ts.join("SUB")).unwrap();
    assert!(matches!(
        writer.write_image(&video_ts),
        Err(Error::NotAFile(_))
    ));
    fs::remove_dir_all(&dir).unwrap();
}
