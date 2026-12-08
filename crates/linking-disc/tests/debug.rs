//! End-to-end checks of the hidden `debug` subcommands on synthetic disc images.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_testkit::picture::{bmp24, jpeg_pict, lz_bmp};
use ld_testkit::{IsoBuilder, MohawkBuilder};

fn linking_disc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to run linking-disc")
}

/// A fresh, empty working directory for one test.
fn work_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linking-disc-debug-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

/// Width and height from a PNG's header.
fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[1..4], b"PNG", "{}", path.display());
    let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (be(16), be(20))
}

#[test]
fn dump_images_writes_a_png_per_decodable_image() {
    let dir = work_dir("dump-images");
    let grey = vec![0x80; 3 * 20 * 10];
    let archive = MohawkBuilder::new()
        .resource(*b"PICT", 4001, None, &jpeg_pict(20, 10, &grey, 90))
        .resource(*b"PICT", 4002, None, &[0; 600])
        .resource(*b"WDIB", 7, None, &lz_bmp(&bmp24(3, 5, &[0x40; 3 * 3 * 5])))
        .build();
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", archive);
    fs::write(dir.join("disc.iso"), iso.build()).unwrap();

    let output = linking_disc(
        &dir,
        &[
            "--source",
            "disc.iso",
            "--allow-unknown-input",
            "debug",
            "dump-images",
            "--stack",
            "myst",
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("PICT 4002: "), "{stderr}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("2 images written"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );

    let out = dir.join("work/debug/images/myst");
    let names: Vec<String> = ld_cache::fs::sorted_dir_entries(&out)
        .unwrap()
        .iter()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["PICT-4001.png", "WDIB-7.png"]);
    assert_eq!(png_size(&out.join("PICT-4001.png")), (20, 10));
    assert_eq!(png_size(&out.join("WDIB-7.png")), (3, 5));

    let output = linking_disc(
        &dir,
        &[
            "--source",
            "disc.iso",
            "--allow-unknown-input",
            "debug",
            "dump-images",
            "--stack",
            "stone",
        ],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no archive stone.dat"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn debug_is_hidden_from_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_linking-disc"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("debug"));
}
