//! End-to-end checks of the hidden `debug` subcommands on synthetic disc images.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ld_testkit::picture::{bmp24, jpeg_pict, lz_bmp};
use ld_testkit::{CardBuilder, HotspotListBuilder, IsoBuilder, MohawkBuilder};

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

/// A disc whose `myst.dat` has cards 1 → 2 → 1 and an unreachable card 3.
fn nav_disc(dir: &Path) {
    let rect = [0, 0, 10, 10];
    let mut archive = MohawkBuilder::new();
    for (id, to) in [(1, 2), (2, 1), (3, 1)] {
        archive = archive
            .resource(
                *b"VIEW",
                id,
                None,
                &CardBuilder::new().image(id).references(id, 0, 0, 0).build(),
            )
            .resource(
                *b"RLST",
                id,
                None,
                &HotspotListBuilder::new().go_to(4, rect, to).build(),
            );
    }
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", archive.build());
    fs::write(dir.join("disc.iso"), iso.build()).unwrap();
}

#[test]
fn nav_graph_writes_json_and_dot() {
    let dir = work_dir("nav-graph");
    nav_disc(&dir);
    let args = |extra: &[&'static str]| {
        let mut args = vec![
            "--source",
            "disc.iso",
            "--allow-unknown-input",
            "debug",
            "nav-graph",
        ];
        args.extend_from_slice(extra);
        args
    };

    let output = linking_disc(&dir, &args(&["--stack", "myst", "--start", "1"]));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("3 cards, 3 edges, 2 reachable from 1"),
        "{stdout}"
    );
    let out = dir.join("work/debug/nav-graph");
    let json = fs::read_to_string(out.join("myst.json")).unwrap();
    assert!(json.contains("\"unreachable\": [\n    3\n  ]"), "{json}");
    let dot = fs::read_to_string(out.join("myst.dot")).unwrap();
    assert!(dot.contains("  1 -> 2 [label=\"0\"];"), "{dot}");

    // Without --start, the known start card of Myst Island is used, which this disc
    // does not have.
    let output = linking_disc(&dir, &args(&["--stack", "myst"]));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("start card 4134"));

    let output = linking_disc(&dir, &args(&["--stack", "stone"]));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--start"));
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
