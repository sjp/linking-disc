//! Writes the synthetic game disc image to the path given, for building and verifying
//! the pipeline end to end without game data:
//!
//!     cargo run -p ld-testkit --bin synthetic-disc -- source/synthetic.iso

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: synthetic-disc <output path>");
        return ExitCode::FAILURE;
    };
    if let Err(e) = std::fs::write(&path, ld_testkit::game::game_iso()) {
        eprintln!("cannot write {}: {e}", path.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
