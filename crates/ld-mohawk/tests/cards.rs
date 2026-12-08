//! Synthetic card resources through `Card::parse`.

use ld_mohawk::{Card, CardError, CardImage, CardResource, CardSound, SoundAction};
use ld_testkit::CardBuilder;
use ld_testkit::card::Sound;

/// The card that `CardBuilder::new` writes, with the given references.
fn plain(hotspots: Option<u16>) -> Card {
    Card {
        unknown_0x00: 0,
        image: CardImage::Single(0),
        sound: CardSound::Action(SoundAction::NoChange),
        resources: Vec::new(),
        hotspots,
        cursors: None,
        open_script: None,
        close_script: None,
        padding_words: 0,
    }
}

#[test]
fn smallest_card() {
    let data = CardBuilder::new()
        .image(3001)
        .references(3001, 0, 0, 0)
        .build();
    assert_eq!(data.len(), 18);
    let card = Card::parse(&data).unwrap();
    assert_eq!(
        card,
        Card {
            image: CardImage::Single(3001),
            ..plain(Some(3001))
        }
    );
}

#[test]
fn conditional_image() {
    let data = CardBuilder::new()
        .unknown_0x00(1)
        .conditional_image(5, &[3030, 3031, 0xFFFF])
        .references(3031, 3031, 0, 0)
        .build();
    let card = Card::parse(&data).unwrap();
    assert_eq!(card.unknown_0x00, 1);
    assert_eq!(
        card.image,
        CardImage::Conditional {
            variable: 5,
            images: vec![3030, 3031, 0xFFFF],
        }
    );
    assert_eq!(card.cursors, Some(3031));
}

#[test]
fn empty_conditional_image() {
    let data = CardBuilder::new().conditional_image(9, &[]).build();
    let card = Card::parse(&data).unwrap();
    assert_eq!(
        card.image,
        CardImage::Conditional {
            variable: 9,
            images: Vec::new(),
        }
    );
}

#[test]
fn every_sound_action() {
    for (sound, action) in [
        (Sound::NoChange, SoundAction::NoChange),
        (Sound::SetVolume(0x9000), SoundAction::SetVolume(0x9000)),
        (Sound::Stop, SoundAction::Stop),
        (
            Sound::Play {
                id: 3005,
                volume: 0xA000,
            },
            SoundAction::Play {
                id: 3005,
                volume: 0xA000,
            },
        ),
    ] {
        let data = CardBuilder::new()
            .sound(sound)
            .resource(1, 7)
            .references(1, 2, 3, 4)
            .build();
        let card = Card::parse(&data).unwrap();
        assert_eq!(card.sound, CardSound::Action(action), "{sound:?}");
        assert_eq!(card.resources, vec![CardResource::Image(7)]);
        assert_eq!(
            [
                card.hotspots,
                card.cursors,
                card.open_script,
                card.close_script
            ],
            [Some(1), Some(2), Some(3), Some(4)]
        );
    }
}

#[test]
fn conditional_sound() {
    let data = CardBuilder::new()
        .conditional_sound(
            0x132,
            &[
                Sound::Stop,
                Sound::Play {
                    id: 4097,
                    volume: 0x200,
                },
                Sound::NoChange,
                Sound::SetVolume(0xA000),
            ],
        )
        .resource(2, 4030)
        .build();
    let card = Card::parse(&data).unwrap();
    assert_eq!(
        card.sound,
        CardSound::Conditional {
            variable: 0x132,
            actions: vec![
                SoundAction::Stop,
                SoundAction::Play {
                    id: 4097,
                    volume: 0x200
                },
                SoundAction::NoChange,
                SoundAction::SetVolume(0xA000),
            ],
        }
    );
    assert_eq!(card.resources, vec![CardResource::Sound(4030)]);
}

#[test]
fn every_resource_kind() {
    let data = CardBuilder::new()
        .resource(1, 10)
        .resource(2, 20)
        .conditional_resource(0x2B, 1, &[30, 31, 0xFFFF])
        .conditional_resource(0x10, 2, &[])
        .resource(4, 40)
        .resource(5, 50)
        .references(9, 0, 9, 0)
        .build();
    let card = Card::parse(&data).unwrap();
    assert_eq!(
        card.resources,
        vec![
            CardResource::Image(10),
            CardResource::Sound(20),
            CardResource::Conditional {
                variable: 0x2B,
                kind: 1,
                ids: vec![30, 31, 0xFFFF],
            },
            CardResource::Conditional {
                variable: 0x10,
                kind: 2,
                ids: Vec::new(),
            },
            CardResource::Other { kind: 4, id: 40 },
            CardResource::Other { kind: 5, id: 50 },
        ]
    );
    assert_eq!(
        [
            card.hotspots,
            card.cursors,
            card.open_script,
            card.close_script
        ],
        [Some(9), None, Some(9), None]
    );
}

#[test]
fn zero_padding_is_counted() {
    let data = CardBuilder::new()
        .references(6025, 6025, 0, 0)
        .padding(2)
        .build();
    let card = Card::parse(&data).unwrap();
    assert_eq!(card.padding_words, 2);
    assert_eq!(card.cursors, Some(6025));
}

#[test]
fn every_truncation_is_an_error() {
    let data = CardBuilder::new()
        .conditional_image(1, &[2, 3])
        .conditional_sound(4, &[Sound::SetVolume(5), Sound::Play { id: 6, volume: 7 }])
        .resource(1, 8)
        .conditional_resource(9, 1, &[10, 11])
        .references(12, 13, 14, 15)
        .build();
    Card::parse(&data).unwrap();
    for len in (0..data.len()).step_by(2) {
        let err = Card::parse(&data[..len]).unwrap_err();
        assert!(
            matches!(err, CardError::Truncated { offset, .. } if offset == len),
            "{len}: {err}"
        );
    }
}

#[test]
fn odd_length() {
    let mut data = CardBuilder::new().build();
    data.push(0);
    assert_eq!(Card::parse(&data), Err(CardError::OddLength(19)));
}

#[test]
fn trailing_data() {
    let mut data = CardBuilder::new().build();
    data.extend_from_slice(&[0, 0, 1, 0]);
    assert_eq!(
        Card::parse(&data),
        Err(CardError::TrailingData {
            offset: 18,
            count: 4,
        })
    );
}

#[test]
fn unknown_image_mode() {
    let data = CardBuilder::new().raw_image(&[2, 0]).build();
    assert_eq!(Card::parse(&data), Err(CardError::ImageMode { mode: 2 }));
}

#[test]
fn nested_conditional_sound() {
    let data = CardBuilder::new()
        .raw_sound(&[0xFFFC, 1, 1, 0xFFFC, 1, 0])
        .build();
    assert_eq!(
        Card::parse(&data),
        Err(CardError::NestedConditionalSound { offset: 12 })
    );
}

#[test]
fn unknown_resource_kind() {
    let data = CardBuilder::new()
        .resource(1, 2)
        .raw_resource(&[6, 0])
        .build();
    assert_eq!(
        Card::parse(&data),
        Err(CardError::ResourceKind {
            kind: 6,
            offset: 14
        })
    );
}
