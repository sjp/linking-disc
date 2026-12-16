//! The synthetic game disc is the known input registered for it.

use std::io::Cursor;

use ld_source::{ARCHIVES, InputIdentity, SYNTHETIC_INPUT, SourceIso, identify_in};
use ld_testkit::game::{MOVIES, VOLUME_ID, game_iso};

#[test]
fn synthetic_disc_is_identified_as_the_synthetic_input() {
    let iso = game_iso();
    let identity = identify_in(Cursor::new(&iso), iso.len() as u64, &[SYNTHETIC_INPUT]).unwrap();
    assert_eq!(
        identity,
        InputIdentity::Known(&SYNTHETIC_INPUT),
        "the generator changed: update SYNTHETIC_INPUT to {} bytes, SHA-256 {}",
        iso.len(),
        identity.sha256()
    );
    assert_eq!(SYNTHETIC_INPUT.volume_id, VOLUME_ID);
}

#[test]
fn synthetic_disc_has_every_archive_of_the_real_one_and_its_movies() {
    let iso = SourceIso::new(Cursor::new(game_iso())).unwrap();
    let selection = iso.extraction().unwrap();
    assert!(selection.missing_archives.is_empty(), "{selection:?}");
    assert_eq!(selection.files.len(), ARCHIVES.len() + MOVIES.len());
}
