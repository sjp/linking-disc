//! `MovieInfo` as JSON: every field, for each kind of stream and frame rate.

use ld_media::parse_ffprobe;

#[test]
fn movie_info_is_written_with_exact_values() {
    let json = br#"{
        "streams": [
            {"index": 0, "codec_type": "video", "codec_name": "cinepak",
             "codec_tag_string": "cvid", "time_base": "1/600", "duration": "19.5",
             "nb_frames": "293", "width": 544, "height": 332, "pix_fmt": "rgb24",
             "r_frame_rate": "15/1", "avg_frame_rate": "17580/1171"},
            {"index": 1, "codec_type": "audio", "codec_name": "qdm2",
             "time_base": "1/22050", "sample_rate": "22050", "channels": 2,
             "sample_fmt": "fltp"},
            {"index": 2, "codec_type": "video", "r_frame_rate": "12/1"},
            {"index": 3, "codec_type": "data", "codec_tag_string": "tmcd"}
        ],
        "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "19.931667"}
    }"#;
    let info = parse_ffprobe(json).unwrap();
    assert_eq!(
        info.to_json().to_pretty_string(),
        r#"{
  "container": "mov,mp4,m4a,3gp,3g2,mj2",
  "duration": "19.931667",
  "streams": [
    {
      "codec": "cinepak",
      "codec_tag": "cvid",
      "duration": "19.5",
      "frame_count": 293,
      "frame_rate": {
        "average": "17580/1171",
        "base": "15/1",
        "kind": "variable"
      },
      "height": 332,
      "index": 0,
      "kind": "video",
      "pixel_format": "rgb24",
      "time_base": "1/600",
      "width": 544
    },
    {
      "channels": 2,
      "codec": "qdm2",
      "codec_tag": null,
      "duration": null,
      "frame_count": null,
      "index": 1,
      "kind": "audio",
      "sample_format": "fltp",
      "sample_rate": 22050,
      "time_base": "1/22050"
    },
    {
      "codec": null,
      "codec_tag": null,
      "duration": null,
      "frame_count": null,
      "frame_rate": {
        "average": null,
        "base": "12/1",
        "kind": "unknown"
      },
      "height": null,
      "index": 2,
      "kind": "video",
      "pixel_format": null,
      "time_base": null,
      "width": null
    },
    {
      "codec": null,
      "codec_tag": "tmcd",
      "duration": null,
      "frame_count": null,
      "index": 3,
      "kind": "other",
      "other_kind": "data",
      "time_base": null
    }
  ]
}
"#
    );
}

#[test]
fn a_constant_frame_rate_has_one_rate() {
    let json = br#"{
        "streams": [{"index": 0, "codec_type": "video", "r_frame_rate": "10/1",
                     "avg_frame_rate": "10/1"}],
        "format": {"format_name": "mov"}
    }"#;
    let text = parse_ffprobe(json).unwrap().to_json().to_pretty_string();
    assert!(
        text.contains("\"frame_rate\": {\n        \"kind\": \"constant\",\n        \"rate\": \"10/1\"\n      }"),
        "{text}"
    );
}
