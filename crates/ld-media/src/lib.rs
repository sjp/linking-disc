//! Media handling with the pinned ffmpeg tools.
//!
//! For now this is [`probe`], which describes a QuickTime movie (container, duration and
//! per-stream codec, picture size, frame rate and audio format) by running `ffprobe`,
//! and [`MovieInfo::to_json`], which writes that description as deterministic JSON.
//! [`decode_frames`] decodes a movie's pictures with `ffmpeg`, and
//! [`locate`] finds where a picture sits on a card's still. [`encode_clip`] makes a
//! movie, composited over the look of the card it plays on and brought to the frame
//! rate of a standard by repeating and dropping pictures, an MPEG-2 clip;
//! [`encode_layered`] makes one of several movies played together over a card's look,
//! each at its own place, and [`movie_picture`] gives the picture a movie shows at a
//! time, for a still to draw.
//!
//! [`FrameGeometry`] maps source pictures and rectangles into the output frame of a
//! video standard, the same way for stills and for buttons.
//!
//! [`Yuv420`] converts an RGB picture to BT.601 limited-range Y'CbCr 4:2:0 in exact
//! integer arithmetic, and [`encode_still`] turns a decoded card still into an MPEG-2
//! I-frame with the pinned `ffmpeg`, through the work cache. [`composite`] draws parts
//! of other images over a card image, for the stills of a card's states, and
//! [`draw_lines`] draws straight lines over it.
//!
//! [`Overlay`] draws the button highlights of a menu as indexed PNGs and writes the
//! `spumux` control file that describes its buttons, and [`Overlay::subpicture`]
//! encodes it as a subpicture unit without `spumux`. [`encode_silence`] encodes the
//! one AC-3 frame of silence that a menu carries, and [`encode_sound`] a sound resource
//! or a movie's soundtrack as mono AC-3 at 48 kHz, one encode for both standards.
//!
//! [`TextScreen`] draws the disc's own screens, such as the title and pause menus and
//! the save code's: a heading, perhaps a line in large type, and a column of items;
//! [`KeypadScreen`] draws a keypad for typing a save code, and [`ListScreen`] a page of
//! lines, such as the pages the player has. All use the one bundled font, Terminus Bold
//! (SIL Open Font License 1.1, `fonts/OFL.TXT`).

mod clip;
mod composite;
mod error;
mod font;
mod frames;
mod geometry;
mod json;
mod layered;
mod locate;
mod overlay;
mod probe;
mod screen;
mod silence;
mod sound;
mod spu;
mod still;
mod yuv;

pub use clip::{
    Backdrop, CLIP_FILE, Clip, EncodedClip, FrameTimes, Held, MOVIE_MAX_BITRATE, MOVIE_QUANTISER,
    STAGE as CLIP_STAGE, Span, clip_encoder_args, clip_frame, clip_run, encode_clip, encode_held,
    frame_plan, frame_times, held_run, picture_at, span_plan,
};
pub use composite::{Layer, Line, composite, draw_lines};
pub use error::{Error, ParseError, Result};
pub use frames::decode_frames;
pub use geometry::{EmptySource, FrameGeometry, MIN_BUTTON_SIDE, OutputRect, action_safe};
pub use layered::{LayerPart, LayeredClip, MovieLayer, encode_layered, layered_run, movie_picture};
pub use locate::{Located, Metric, NEAR, Placement, locate, score_at};
pub use overlay::{
    BAND, COMPRESSION, FILTER, GLYPH_HALO, GLYPH_SCALE, GLYPH_SIZE, HIGHLIGHT_PALETTE,
    IMAGE_PALETTE, Ink, OUTLINE, Overlay, OverlayButton, OverlayError, OverlayFiles, OverlayPngs,
    Rgba, SELECT_PALETTE, glyph,
};
pub use probe::{
    AudioInfo, FrameRate, MovieInfo, Rational, StreamInfo, StreamKind, VideoInfo, parse_ffprobe,
    probe,
};
pub use screen::{
    HEADING_SCALE, ITEM_SCALE, KEYPAD_ACTIONS, KEYPAD_COLUMNS, KEYPAD_DOTS, KEYPAD_ROWS,
    KeypadScreen, LARGE_SCALE, LIST_ACTIONS, LIST_LINES, ListScreen, MAX_ITEMS, MAX_LARGE_ITEMS,
    SCREEN_SIZE, Screen, TextScreen,
};
pub use silence::{
    EncodedSilence, SILENCE_BYTES, SILENCE_FILE, STAGE as SILENCE_STAGE, encode_silence,
    silence_args, silence_run,
};
pub use sound::{
    AC3_FRAME_BYTES, AC3_FRAME_SAMPLES, EncodedSound, SAMPLE_RATE, SOUND_BITRATE, SOUND_FILE,
    STAGE as SOUND_STAGE, Sound, encode_mixed, encode_sound, sound_args, sound_run,
};
pub use spu::{
    DecodedSpu, MAX_SPU_SIZE, PALETTE_BLACK, SpuColours, SpuError, Subpicture, decode_spu,
    encode_spu,
};
pub use still::{
    EncodedStill, QUANTISER, SCALE_FILTER, STAGE as STILL_STAGE, STILL_FILE, VBV_BUFFER_BITS,
    encode_still, encoder_args, still_frame, still_run,
};
pub use yuv::{OddSize, Yuv420};
