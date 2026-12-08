//! [`MovieInfo`] as deterministic JSON.
//!
//! Exact values that are not integers are written as strings, since [`Json`] has no
//! floating-point numbers: durations as decimal seconds (`"19.931667"`), rationals as
//! `"num/den"` (`"15/1"`). Unknown values are `null`.

use std::time::Duration;

use ld_cache::Json;

use crate::{AudioInfo, FrameRate, MovieInfo, Rational, StreamInfo, StreamKind, VideoInfo};

impl MovieInfo {
    /// The movie's details as a JSON object.
    pub fn to_json(&self) -> Json {
        Json::object()
            .with("container", self.container.as_str())
            .with("duration", self.duration.map(seconds))
            .with(
                "streams",
                self.streams
                    .iter()
                    .map(StreamInfo::to_json)
                    .collect::<Vec<_>>(),
            )
    }
}

impl StreamInfo {
    /// The stream's details as a JSON object, with a `kind` of `video`, `audio` or
    /// `other` and the fields of that kind.
    pub fn to_json(&self) -> Json {
        let common = Json::object()
            .with("index", self.index)
            .with("codec", self.codec.clone())
            .with("codec_tag", self.codec_tag.clone())
            .with("time_base", self.time_base.map(rational))
            .with("duration", self.duration.map(seconds))
            .with("frame_count", self.frame_count);
        match &self.kind {
            StreamKind::Video(video) => video_fields(common.with("kind", "video"), video),
            StreamKind::Audio(audio) => audio_fields(common.with("kind", "audio"), audio),
            StreamKind::Other(kind) => common
                .with("kind", "other")
                .with("other_kind", kind.as_str()),
        }
    }
}

fn video_fields(json: Json, video: &VideoInfo) -> Json {
    json.with("width", video.width)
        .with("height", video.height)
        .with("pixel_format", video.pixel_format.clone())
        .with("frame_rate", frame_rate(&video.frame_rate))
}

fn audio_fields(json: Json, audio: &AudioInfo) -> Json {
    json.with("sample_rate", audio.sample_rate)
        .with("channels", audio.channels)
        .with("sample_format", audio.sample_format.clone())
}

/// `{"kind": "constant", "rate": …}`, `{"kind": "variable", "base": …, "average": …}`
/// or `{"kind": "unknown", "base": … or null, "average": … or null}`.
fn frame_rate(rate: &FrameRate) -> Json {
    match *rate {
        FrameRate::Constant(r) => Json::object()
            .with("kind", "constant")
            .with("rate", rational(r)),
        FrameRate::Variable { base, average } => Json::object()
            .with("kind", "variable")
            .with("base", rational(base))
            .with("average", rational(average)),
        FrameRate::Unknown { base, average } => Json::object()
            .with("kind", "unknown")
            .with("base", base.map(rational))
            .with("average", average.map(rational)),
    }
}

fn rational(r: Rational) -> String {
    r.to_string()
}

/// Exact decimal seconds without trailing zeros: `2`, `0.5`, `19.931667`.
fn seconds(d: Duration) -> String {
    let nanos = d.subsec_nanos();
    if nanos == 0 {
        return d.as_secs().to_string();
    }
    let fraction = format!("{nanos:09}");
    format!("{}.{}", d.as_secs(), fraction.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_are_exact_and_trimmed() {
        assert_eq!(seconds(Duration::from_secs(2)), "2");
        assert_eq!(seconds(Duration::from_millis(500)), "0.5");
        assert_eq!(seconds(Duration::new(19, 931_667_000)), "19.931667");
        assert_eq!(seconds(Duration::from_nanos(1)), "0.000000001");
        assert_eq!(seconds(Duration::ZERO), "0");
    }
}
