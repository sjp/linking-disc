//! Parses every card (`VIEW`) resource of the archives extracted from the real source
//! disc. The archives are not in the repository, so these tests are ignored by
//! default; run them with
//! `cargo test -p ld-mohawk --test real_cards -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Archive, Card, CardImage, CardResource, CardSound, SoundAction, Tag};
use ld_testkit::CardBuilder;
use ld_testkit::card::Sound;

const VIEW: Tag = Tag(*b"VIEW");

/// Cards whose image is picked by a variable, on the known disc.
const CONDITIONAL_IMAGE_CARDS: usize = 153;

/// The `.dat` files of the extract stage outputs under `work/`, one per file name.
fn archives() -> Vec<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    let Ok(keys) = sorted_dir_entries(&extract) else {
        eprintln!("skipped: {} not found", extract.display());
        return Vec::new();
    };
    let mut paths = Vec::new();
    for key in keys {
        let Ok(files) = sorted_dir_entries(&key.path().join("files")) else {
            continue;
        };
        paths.extend(
            files
                .iter()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "dat")),
        );
    }
    let mut seen = BTreeSet::new();
    paths.retain(|p| seen.insert(p.file_name().map(ToOwned::to_owned)));
    if paths.is_empty() {
        eprintln!("skipped: no extracted archives in {}", extract.display());
    }
    paths
}

fn sound(action: SoundAction) -> Sound {
    match action {
        SoundAction::NoChange => Sound::NoChange,
        SoundAction::SetVolume(volume) => Sound::SetVolume(volume),
        SoundAction::Stop => Sound::Stop,
        SoundAction::Play { id, volume } => Sound::Play { id, volume },
    }
}

/// Writes a parsed card back with the test-kit writer.
fn rebuild(card: &Card) -> Vec<u8> {
    let mut b = CardBuilder::new().unknown_0x00(card.unknown_0x00);
    b = match &card.image {
        CardImage::Single(id) => b.image(*id),
        CardImage::Conditional { variable, images } => b.conditional_image(*variable, images),
    };
    b = match &card.sound {
        CardSound::Action(action) => b.sound(sound(*action)),
        CardSound::Conditional { variable, actions } => {
            let sounds: Vec<Sound> = actions.iter().map(|&a| sound(a)).collect();
            b.conditional_sound(*variable, &sounds)
        }
    };
    for resource in &card.resources {
        b = match resource {
            CardResource::Image(id) => b.resource(1, *id),
            CardResource::Sound(id) => b.resource(2, *id),
            CardResource::Conditional {
                variable,
                kind,
                ids,
            } => b.conditional_resource(*variable, *kind, ids),
            CardResource::Other { kind, id } => b.resource(*kind, *id),
        };
    }
    let id = |r: Option<u16>| r.unwrap_or(0);
    b.references(
        id(card.hotspots),
        id(card.cursors),
        id(card.open_script),
        id(card.close_script),
    )
    .padding(card.padding_words)
    .build()
}

/// The types among `tags` that have a resource with the ID, joined with `/`.
fn types_of<R>(archive: &Archive<R>, tags: &[Tag], id: u16) -> String {
    let found: Vec<String> = tags
        .iter()
        .filter(|&&t| archive.resource(t, id).is_some())
        .map(ToString::to_string)
        .collect();
    if found.is_empty() {
        "none".to_owned()
    } else {
        found.join("/")
    }
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn parses_every_card() {
    let images = [Tag(*b"PICT"), Tag(*b"WDIB")];
    let sounds = [Tag(*b"MSND"), Tag(*b"MJMP")];
    let mut failures = Vec::new();
    let mut total = 0usize;
    let mut conditional_images = 0usize;
    let mut stats: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |key: String| *stats.entry(key).or_default() += 1;

    for path in archives() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let views = archive.resources(VIEW).to_vec();
        let mut cards = 0usize;
        let mut with_sound = 0usize;
        let mut conditional = 0usize;
        for view in &views {
            let name = format!("{file} {VIEW} {}", view.id());
            let data = archive.read(VIEW, view.id()).unwrap();
            let card = match Card::parse(&data) {
                Ok(card) => card,
                Err(e) => {
                    failures.push(format!("{name}: {e}"));
                    continue;
                }
            };
            cards += 1;
            if rebuild(&card) != data {
                failures.push(format!("{name}: does not rebuild to the same bytes"));
            }

            match &card.image {
                CardImage::Single(id) => {
                    count(format!(
                        "image: single, in {}",
                        types_of(&archive, &images, *id)
                    ));
                }
                CardImage::Conditional { images: ids, .. } => {
                    conditional += 1;
                    count(format!("image: conditional, {} images", ids.len()));
                }
            }
            match &card.sound {
                CardSound::Action(SoundAction::NoChange) => count("sound: no change".into()),
                CardSound::Action(SoundAction::SetVolume(_)) => count("sound: set volume".into()),
                CardSound::Action(SoundAction::Stop) => count("sound: stop".into()),
                CardSound::Action(SoundAction::Play { id, .. }) => {
                    with_sound += 1;
                    count(format!(
                        "sound: play, in {}",
                        types_of(&archive, &sounds, *id)
                    ));
                }
                CardSound::Conditional { .. } => {
                    with_sound += 1;
                    count("sound: conditional".into());
                }
            }
            for resource in &card.resources {
                count(match resource {
                    CardResource::Image(id) => {
                        format!("resource kind 1, in {}", types_of(&archive, &images, *id))
                    }
                    CardResource::Sound(id) => {
                        format!("resource kind 2, in {}", types_of(&archive, &sounds, *id))
                    }
                    CardResource::Conditional { kind, .. } => {
                        format!("resource kind 3 of kind {kind}")
                    }
                    CardResource::Other { kind, id } => {
                        let tags = if *kind == 4 { &images } else { &sounds };
                        format!("resource kind {kind}, in {}", types_of(&archive, tags, *id))
                    }
                });
            }
            if card.padding_words > 0 {
                count(format!("padding: {} words", card.padding_words));
            }

            for (tag, reference) in [
                (*b"RLST", card.hotspots),
                (*b"HINT", card.cursors),
                (*b"INIT", card.open_script),
                (*b"EXIT", card.close_script),
            ] {
                let tag = Tag(tag);
                match reference {
                    Some(id) if archive.resource(tag, id).is_none() => {
                        failures.push(format!("{name}: no {tag} {id}"));
                    }
                    Some(id) if id != view.id() => count(format!("{tag} not the card's ID")),
                    Some(_) => {}
                    None if archive.resource(tag, view.id()).is_some() => {
                        count(format!("{tag} with the card's ID but not named"));
                    }
                    None => {}
                }
            }
        }
        eprintln!(
            "{file}: {cards} cards, {conditional} with conditional images, {with_sound} that play or pick a sound"
        );
        total += cards;
        conditional_images += conditional;
    }

    eprintln!("{total} cards, {conditional_images} with conditional images");
    for (key, n) in &stats {
        eprintln!("  {key}: {n}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    if total > 0 {
        assert_eq!(conditional_images, CONDITIONAL_IMAGE_CARDS);
    }
}
