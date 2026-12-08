//! Reading hand-written `ffprobe` output: variable frame rates, missing fields and
//! malformed values.

use std::time::Duration;

use ld_media::{FrameRate, ParseError, Rational, StreamKind, parse_ffprobe};

fn r(num: u64, den: u64) -> Rational {
    Rational { num, den }
}

fn video(stream: &str) -> ld_media::VideoInfo {
    let json = format!(r#"{{"streams": [{stream}], "format": {{"format_name": "mov"}}}}"#);
    let info = parse_ffprobe(json.as_bytes()).unwrap();
    match &info.streams[0].kind {
        StreamKind::Video(v) => v.clone(),
        other => panic!("not video: {other:?}"),
    }
}

#[test]
fn differing_base_and_average_rates_are_variable() {
    let v = video(
        r#"{"index": 0, "codec_type": "video", "r_frame_rate": "15/1",
            "avg_frame_rate": "179400/11959"}"#,
    );
    assert_eq!(
        v.frame_rate,
        FrameRate::Variable {
            base: r(15, 1),
            average: r(179_400, 11_959)
        }
    );
}

#[test]
fn equal_rates_are_constant() {
    let v = video(
        r#"{"index": 0, "codec_type": "video", "r_frame_rate": "30000/1001",
            "avg_frame_rate": "30000/1001"}"#,
    );
    assert_eq!(v.frame_rate, FrameRate::Constant(r(30_000, 1001)));
}

#[test]
fn a_missing_or_zero_rate_is_unknown() {
    let v = video(
        r#"{"index": 0, "codec_type": "video", "r_frame_rate": "12/1", "avg_frame_rate": "0/0"}"#,
    );
    assert_eq!(
        v.frame_rate,
        FrameRate::Unknown {
            base: Some(r(12, 1)),
            average: None
        }
    );
    let v = video(r#"{"index": 0, "codec_type": "video"}"#);
    assert_eq!(
        v.frame_rate,
        FrameRate::Unknown {
            base: None,
            average: None
        }
    );
    assert_eq!((v.width, v.height, v.pixel_format), (None, None, None));
}

#[test]
fn missing_fields_are_none() {
    let json = br#"{
        "streams": [
            {"index": 0, "codec_type": "audio", "sample_rate": "0"},
            {"index": 1, "codec_type": "data", "codec_tag_string": "tmcd"},
            {"index": 2}
        ],
        "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2"}
    }"#;
    let info = parse_ffprobe(json).unwrap();
    assert_eq!(info.duration, None);
    let audio = &info.streams[0];
    assert_eq!(
        (
            audio.codec.as_deref(),
            audio.duration,
            audio.frame_count,
            audio.time_base
        ),
        (None, None, None, None)
    );
    assert_eq!(
        audio.kind,
        StreamKind::Audio(ld_media::AudioInfo {
            sample_rate: None,
            channels: None,
            sample_format: None,
        })
    );
    assert_eq!(info.streams[1].kind, StreamKind::Other("data".into()));
    assert_eq!(info.streams[1].codec_tag.as_deref(), Some("tmcd"));
    assert_eq!(info.streams[2].kind, StreamKind::Other("unknown".into()));
}

#[test]
fn durations_and_counts_are_read() {
    let json = br#"{
        "streams": [{"index": 0, "codec_type": "audio", "duration": "26.383333",
                     "nb_frames": "1163264", "time_base": "1/44100",
                     "sample_rate": "44100", "channels": 1, "sample_fmt": "s16"}],
        "format": {"format_name": "mov", "duration": "26.400000"}
    }"#;
    let info = parse_ffprobe(json).unwrap();
    assert_eq!(info.duration, Some(Duration::from_millis(26_400)));
    let s = &info.streams[0];
    assert_eq!(s.duration, Some(Duration::from_micros(26_383_333)));
    assert_eq!(s.frame_count, Some(1_163_264));
    assert_eq!(s.time_base, Some(r(1, 44_100)));
}

#[test]
fn a_movie_without_streams_has_none() {
    let info = parse_ffprobe(br#"{"format": {"format_name": "mov"}}"#).unwrap();
    assert!(info.streams.is_empty());
}

#[test]
fn malformed_output_is_an_error() {
    assert!(matches!(
        parse_ffprobe(br#"{"streams": []}"#),
        Err(ParseError::Missing("format"))
    ));
    assert!(matches!(
        parse_ffprobe(br#"{"format": {}}"#),
        Err(ParseError::Missing("format.format_name"))
    ));
    assert!(matches!(
        parse_ffprobe(b"not json"),
        Err(ParseError::Json(_))
    ));
    let err = parse_ffprobe(
        br#"{"streams": [{"index": 0, "nb_frames": "many"}], "format": {"format_name": "mov"}}"#,
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        r#"streams[0].nb_frames "many": expected an unsigned integer"#
    );
    let err = parse_ffprobe(
        br#"{"streams": [{"index": 0, "codec_type": "video", "r_frame_rate": "15"}],
            "format": {"format_name": "mov"}}"#,
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        r#"streams[0].r_frame_rate "15": expected num/den"#
    );
}
