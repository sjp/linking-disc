//! The movies played as clips: a movie hotspot whose movie is listed here becomes a
//! clip of its card's scene; links play their linking sound and fly-by, and the disc its
//! opening.
//!
//! A movie hotspot that starts its movie when the card is shown (its sixth word 1,
//! `docs/formats/scripts.md`) plays it as the card's motion if it loops (its third word
//! 1), over each of the card's looks; otherwise once, over the card's own look, each
//! time play arrives on the card. The movie goes where the hotspot's first two words
//! put it. The kinds of the game's movies are lowered one at a time, each as its rules
//! are written (`docs/lowering.md`, Clips): so far the linking books' panels, besides
//! the synthetic test disc's own movies, under `qtw/synth/`, which no edition of the
//! game has.

use std::collections::BTreeMap;
use std::io::{Read, Seek};

use ld_cache::Digest;
use ld_ir::{Clip, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId};
use ld_mohawk::{Action, Archive, Opcode, Tag};

use crate::links::LINKS;
use crate::{Age, Lowering, Stack, movie_name};

const MSND: Tag = Tag(*b"MSND");
const MJMP: Tag = Tag(*b"MJMP");

/// A movie that plays as a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipMovie {
    /// The movie, as [`movie_name`] names it.
    pub movie: &'static str,
    /// How long it plays, in milliseconds.
    pub millis: u32,
}

const fn movie(movie: &'static str, millis: u32) -> ClipMovie {
    ClipMovie { movie, millis }
}

/// The movies played as clips.
pub const CLIP_MOVIES: &[ClipMovie] = &[
    // The synthetic test disc's: a 2 s movie played on arriving at a card, and a 1 s
    // loop.
    movie("synth/blink", 2000),
    movie("synth/spin", 1000),
    // The linking books' panels, looping while the book is open: Myst Island's library
    // books and each age's book back to Myst Island.
    movie("myst/flystone", 104_375),
    movie("myst/flygear", 38_000),
    movie("myst/flychan", 16_800),
    movie("channel/mystlib", 4000),
    movie("mech/mystlib", 4000),
    movie("selen/mystlib", 4000),
    movie("stone/mystlib", 4000),
    movie("dunny/mystlib", 4000),
    // The opening ([`OPENING`]).
    movie("intro/cyanlogo", 26_830),
    movie("intro/broder", 14_100),
    movie("intro/intro", 51_167),
    movie("intro/intro2", 28_958),
    // The fly-bys ([`FLY_BYS`]).
    movie("myst flyby", 19_067),
    movie("channelwood flyby", 21_000),
    movie("selenitic flyby", 19_932),
    movie("stoneship flyby", 21_000),
    movie("mech age flyby", 19_067),
    // The movies played once as a hotspot is used ([`ONE_SHOTS`](crate::one_shots)).
    movie("myst/libup", 13_967),
    movie("myst/libdown", 15_567),
    movie("myst/fpin", 5000),
    movie("myst/fpout", 4800),
    movie("myst/gears", 2250),
    movie("myst/cl1wg1", 1583),
    movie("myst/cl1wg2", 1583),
    movie("myst/cl1wg3", 1583),
    movie("myst/cl1wggat", 2167),
    movie("myst/cl1wlfch", 3083),
    movie("myst/vltblnk", 4407),
    movie("myst/vltwater", 10_200),
    movie("myst/vltmrkr", 14_067),
    movie("myst/vltmntn", 28_000),
    movie("myst/libtwist", 2000),
    movie("myst/libtwirl", 2000),
    movie("myst/lstrsdwn", 4400),
    movie("myst/lstrsup", 4600),
    movie("channel/bridge", 10_250),
    movie("channel/pipebrid", 10_167),
    movie("channel/welev1dn", 7667),
    movie("channel/welev1up", 7958),
    movie("channel/welev2dn", 6833),
    movie("channel/welev2up", 7167),
    movie("channel/welev3dn", 8292),
    movie("channel/welev3up", 7917),
    movie("channel/templalt", 2167),
    movie("channel/v19ndoor", 2000),
    movie("stone/key", 750),
    movie("stone/keydry", 750),
    movie("stone/keychest", 2500),
    movie("stone/sirsdsk", 4000),
    movie("stone/bkroom", 11_333),
    movie("stone/ligspig", 1600),
    movie("stone/openloc", 2417),
    movie("stone/tunadown", 3000),
    movie("stone/tunaup", 2933),
    movie("stone/tuncdown", 2500),
    movie("stone/tuncup", 2933),
    movie("mech/a_snake", 6667),
    movie("mech/ewindow", 11_800),
    movie("mech/hcelev", 3200),
    movie("mech/hhstairs", 2800),
    movie("mech/sstairs", 2500),
    // Myst Island's butterflies, played as their card is shown ([`ARRIVALS`](crate::one_shots::ARRIVALS)).
    movie("myst/gar4wbf2", 9167),
    // The movies the engine loops by itself ([`loops`](crate::loops)): the gulls, the
    // boiler's fire and gauge.
    movie("myst/birds1", 17_533),
    movie("myst/birds2", 22_400),
    movie("myst/birds3", 22_400),
    movie("myst/cabfire", 3247),
    movie("myst/cabfirfr", 2917),
    movie("myst/cabingau", 2083),
    movie("myst/cabcgfar", 2083),
    // The movies the engine scrubs or simulates, as a clip per step of their redesign:
    // Mechanical's fortress gears, simulator, elevator cog and bird; Stoneship's
    // hologram, generator handle and orbs.
    movie("mech/hcgears", 6133),
    movie("mech/holoon", 10_567),
    movie("mech/lwrgear2", 6200),
    movie("mech/birdcrnk", 2400),
    movie("mech/s_bird", 1917),
    movie("stone/achholo", 3333),
    movie("stone/generatr", 3300),
    movie("stone/sirsphee", 3600),
    movie("stone/sirsphww", 8000),
    // The fires on Selenitic's two cards (movie hotspots that loop by themselves).
    movie("selen/calnorth", 3333),
    movie("selen/calsouth", 3333),
    // The loops that play by themselves ([`loops`](crate::loops)): Selenitic's fountain,
    movie("selen/fountn", 4000),
    // Channelwood's windmills and the water in its pipes,
    movie("channel/ph1naxl", 2500),
    movie("channel/ph1nup", 1750),
    movie("channel/ph1nupax", 2500),
    movie("channel/ph2naxl", 2500),
    movie("channel/v43ewmil", 1000),
    movie("channel/v44ewmil", 1000),
    movie("channel/v45ewmil", 1000),
    movie("channel/v8nwmil", 1000),
    movie("channel/vh12nwm", 1000),
    movie("channel/vh8ewmil", 1000),
    movie("channel/vs1dwmil", 1000),
    movie("channel/ph4nwmil", 1000),
    movie("channel/ph5nup", 1000),
    movie("channel/sirdskwm", 1000),
    movie("channel/sirwmill", 1000),
    movie("channel2/wmill10n", 1000),
    movie("channel2/wmill11n", 1000),
    movie("channel2/wmill14n", 1000),
    movie("channel2/wmill17n", 1000),
    movie("channel2/wmill19n", 1000),
    movie("channel2/wmill20n", 1000),
    movie("channel2/wmill22n", 1000),
    movie("channel2/wmill24n", 1000),
    movie("channel2/wmill28n", 1000),
    movie("channel2/wmill29n", 1000),
    movie("channel2/wmill30n", 1000),
    movie("channel2/wmill31n", 1000),
    movie("channel2/wmill32n", 1000),
    movie("channel2/wmill34n", 1000),
    movie("channel2/wmill35n", 1000),
    movie("channel2/wmill36n", 1000),
    movie("channel2/wmill38n", 1000),
    movie("channel2/wmill39n", 1000),
    movie("channel2/wmill40n", 1000),
    movie("channel2/wmill45n", 1000),
    movie("channel2/wmill47n", 1000),
    movie("channel2/wmill8n", 1083),
    // the water the imager shows, seen on the way to it, on Myst Island,
    movie("myst/vlt1watr", 2000),
    movie("myst/vlt2watr", 2500),
    movie("myst/vlt3watr", 5000),
    movie("myst/vlt4watr", 5000),
    movie("myst/vlt5watr", 5000),
    // and Atrus at his desk, seen from elsewhere in D'ni.
    movie("dunny/atrleft", 23_067),
    movie("dunny/atrmid", 31_200),
    movie("dunny/atrmidc", 31_200),
    movie("dunny/atrmidc2", 38_933),
    movie("dunny/atrmidfa", 31_200),
    movie("dunny/atrrocks", 25_533),
    // The maze runner's moves ([`MAZE`](crate::maze::MAZE)), in the cockpit's window.
    movie("selen/forwa1", 24_300),
    movie("selen/forwe0", 24_767),
    movie("selen/forwf0", 12_033),
    movie("selen/forwf1", 14_033),
    movie("selen/forwo0", 19_033),
    movie("selen/forwo1", 19_033),
    movie("selen/forwp0", 19_033),
    movie("selen/forwp1", 19_033),
    movie("selen/forws0", 20_567),
    movie("selen/forws1", 20_567),
    movie("selen/forwr0", 26_433),
    movie("selen/forwr1", 26_433),
    movie("selen/forwl0", 26_433),
    movie("selen/forwl1", 26_433),
    movie("selen/backa1", 24_300),
    movie("selen/backe1", 24_067),
    movie("selen/backf0", 11_733),
    movie("selen/backf1", 14_033),
    movie("selen/backo0", 19_033),
    movie("selen/backo1", 18_967),
    movie("selen/backp0", 19_033),
    movie("selen/backp1", 18_833),
    movie("selen/backs0", 20_567),
    movie("selen/backs1", 20_567),
    movie("selen/backr0", 26_367),
    movie("selen/backr1", 26_367),
    movie("selen/backl0", 26_367),
    movie("selen/backl1", 26_367),
    movie("selen/left00", 2600),
    movie("selen/left01", 2600),
    movie("selen/left10", 2600),
    movie("selen/left11", 2600),
    movie("selen/right00", 2600),
    movie("selen/right01", 2600),
    movie("selen/right10", 2600),
    movie("selen/right11", 2600),
    // The story ([`story`](crate::story)): the brothers' messages by the pages in their
    // books and their endings, Atrus's green book, the imager's recording of him,
    // Channelwood's monitor and hologram, and Atrus in D'ni.
    movie("myst/spage0", 11_100),
    movie("myst/spage1", 60_667),
    movie("myst/spage2", 99_100),
    movie("myst/spage3", 115_400),
    movie("myst/spage4", 125_067),
    movie("myst/spage5", 260_167),
    movie("myst/sextra", 32_067),
    movie("myst/slose", 116_067),
    movie("myst/apage0", 18_067),
    movie("myst/apage1", 57_733),
    movie("myst/apage2", 76_667),
    movie("myst/apage3", 101_600),
    movie("myst/apage4", 99_667),
    movie("myst/apage5", 212_067),
    movie("myst/aextra", 25_133),
    movie("myst/alose", 120_667),
    movie("myst/atrusbk1", 194_167),
    movie("myst/atrusbk2", 16_233),
    movie("myst/vltatrus", 65_133),
    movie("channel/monalgh", 16_433),
    movie("channel/monamth", 22_583),
    movie("channel/monasirs", 15_208),
    movie("channel/monsmsg", 35_817),
    movie("channel/holoalgh", 15_533),
    movie("channel/holoamth", 21_733),
    movie("channel/holoasir", 12_667),
    movie("channel/holosmsg", 34_667),
    movie("dunny/atr1page", 76_125),
    movie("dunny/atr1nopg", 76_958),
    movie("dunny/atrus2", 165_125),
    movie("dunny/atrwrite", 49_458),
];

/// The movie's length in milliseconds, if [`CLIP_MOVIES`] lists it.
pub(crate) fn millis(movie: &str) -> Option<u32> {
    CLIP_MOVIES
        .iter()
        .find(|m| m.movie == movie)
        .map(|m| m.millis)
}

/// The opening, played on first play before the disc's entry scene: the publisher's and
/// the developer's logos and the intro, each in the middle of a black card, then the
/// book's panel over the intro's card of the open book (image 3), at the place its movie
/// hotspot gives (312, 70, and the top less one as for every movie hotspot).
pub const OPENING: [(&str, OpeningPlace); 4] = [
    ("intro/cyanlogo", OpeningPlace::Centred),
    ("intro/broder", OpeningPlace::Centred),
    ("intro/intro", OpeningPlace::Centred),
    (
        "intro/intro2",
        OpeningPlace::OnCard {
            image: 3,
            left: 312,
            top: 71,
        },
    ),
];

/// Where a movie of the opening plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningPlace {
    /// In the middle of a black card.
    Centred,
    /// Over an image of the intro's archive, at a place.
    OnCard {
        /// The image.
        image: u16,
        /// The movie's left edge.
        left: i32,
        /// The movie's top edge.
        top: i32,
    },
}

/// The fly-bys: the movie each age's links play once its linking sound has played, by
/// the age's archive. Each plays in the middle of a black card. The game's own trigger
/// for them is not in the archives; the disc plays them on linking into the age.
pub const FLY_BYS: [(&str, &str); 5] = [
    ("myst", "myst flyby"),
    ("channel", "channelwood flyby"),
    ("selen", "selenitic flyby"),
    ("stone", "stoneship flyby"),
    ("mechan", "mech age flyby"),
];

/// How the media stage makes a clip: a movie over a backdrop at a place, or a backdrop
/// held still while a sound plays, with the movie's own sound or a sound resource.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClipSource {
    /// The movie, as [`movie_name`] names it: `qtw/<movie>.mov` in any case; none for a
    /// backdrop held still for as long as `sound` plays.
    pub movie: Option<String>,
    /// What it plays over.
    pub backdrop: ClipBackdrop,
    /// Where the movie goes on the backdrop.
    pub place: ClipPlace,
    /// A sound resource played with it, in place of the movie's own sound.
    pub sound: Option<ClipSound>,
    /// The part of the movie it plays, and which way.
    pub span: ClipSpan,
    /// Movies played together over the backdrop, each at its own place, in place of
    /// `movie` (which is then none, `place` and `span` unused): a clip of a machine
    /// whose parts the game draws with a movie each.
    pub layers: Vec<ClipLayer>,
    /// Sound resources played over the clip from its start, mixed with its own sound:
    /// the sounds of the click that starts a movie, which play on while it does.
    pub mixed: Vec<ClipSound>,
    /// How many milliseconds of `sound` play, fading out over their last
    /// [`CUE_FADE_MILLIS`]: the start of a piece of music; the whole sound if none.
    pub cut: Option<u32>,
}

/// How long a cut sound fades out at its end, in milliseconds.
pub const CUE_FADE_MILLIS: u32 = 2000;

/// A movie of a clip of several, at its own place on the backdrop, playing parts of
/// itself at given times and holding its picture between them (`ld_media::MovieLayer`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClipLayer {
    /// The movie, as [`movie_name`] names it.
    pub movie: String,
    /// Its left edge on the backdrop.
    pub left: i32,
    /// Its top edge.
    pub top: i32,
    /// Its parts, in the order they start.
    pub parts: Vec<ClipPart>,
}

/// A part of a layer's movie and when it starts; one of no length (its end at its start)
/// holds the picture at its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClipPart {
    /// When it starts, in milliseconds from the clip's start.
    pub start_millis: u32,
    /// The part of the movie, and which way.
    pub span: ClipSpan,
}

/// The part of a movie a clip plays, and which way: the whole movie forwards, or a part
/// of a movie that holds two moves, or a movie the game plays backwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClipSpan {
    /// Where the part starts, in milliseconds from the movie's start.
    pub from_millis: u32,
    /// Where it ends; the movie's end if none.
    pub to_millis: Option<u32>,
    /// Whether it plays backwards.
    pub backwards: bool,
}

impl ClipSpan {
    /// The whole movie, forwards.
    pub const WHOLE: ClipSpan = ClipSpan {
        from_millis: 0,
        to_millis: None,
        backwards: false,
    };
}

/// What a clip plays over.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ClipBackdrop {
    /// A still, as the stills of the lowering that lists the clip name it.
    Still(ContentHash),
    /// A card's picture, whole: image `image` of archive `stack` (its `PICT`, or its
    /// `WDIB` if it has none), for a card no scene shows.
    Image {
        /// The archive, by file name without `.dat`.
        stack: String,
        /// The image's ID.
        image: u16,
    },
    /// Black, the size of a card's picture ([`CARD_SIZE`]).
    Black,
}

/// Where a clip's movie goes on its backdrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipPlace {
    /// Its top left corner at `left`, `top`, in the backdrop's pixels.
    At {
        /// The movie's left edge.
        left: i32,
        /// The movie's top edge.
        top: i32,
    },
    /// In the middle of the backdrop, rounded up and left.
    Centred,
}

/// A sound resource a clip plays.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClipSound {
    /// The archive, by file name without `.dat`.
    pub stack: String,
    /// The `MSND` resource's ID.
    pub id: u16,
}

/// The size of a card's picture, in pixels: the backdrop of the opening and the fly-bys.
pub const CARD_SIZE: (u32, u32) = (544, 333);

impl ClipSource {
    /// A movie over a still of the lowering, at a place.
    pub fn over_still(movie: &str, still: ContentHash, left: i32, top: i32) -> Self {
        ClipSource {
            movie: Some(movie.to_owned()),
            backdrop: ClipBackdrop::Still(still),
            place: ClipPlace::At { left, top },
            sound: None,
            span: ClipSpan::WHOLE,
            layers: Vec::new(),
            mixed: Vec::new(),
            cut: None,
        }
    }

    /// The movies it plays: its movie, or its layers'.
    pub fn movies(&self) -> impl Iterator<Item = &str> {
        self.movie
            .as_deref()
            .into_iter()
            .chain(self.layers.iter().map(|l| l.movie.as_str()))
    }

    /// How long its layers play, in milliseconds, with each movie's length as `length`
    /// gives it: until the last part has played.
    pub fn layers_millis(&self, length: impl Fn(&str) -> Option<u32>) -> Option<u32> {
        let mut end = 0;
        for layer in &self.layers {
            let whole = length(&layer.movie)?;
            for part in &layer.parts {
                let to = part.span.to_millis.unwrap_or(whole).min(whole);
                let from = part.span.from_millis.min(to);
                end = end.max(part.start_millis + (to - from));
            }
        }
        Some(end)
    }

    /// The clip's name: the SHA-256 of a text listing what it is made from.
    pub fn hash(&self) -> ContentHash {
        let text = match self {
            // A movie over a still, as the first clips were named.
            ClipSource {
                movie: Some(movie),
                backdrop: ClipBackdrop::Still(still),
                place: ClipPlace::At { left, top },
                sound: None,
                span: ClipSpan::WHOLE,
                layers,
                mixed,
                cut: None,
            } if layers.is_empty() && mixed.is_empty() => {
                format!("clip\nmovie {movie}\nstill {still}\nat {left} {top}\n")
            }
            _ => {
                let mut text = String::from("clip\n");
                match &self.movie {
                    Some(movie) => text += &format!("movie {movie}\n"),
                    None => text += "held\n",
                }
                match &self.backdrop {
                    ClipBackdrop::Still(still) => text += &format!("still {still}\n"),
                    ClipBackdrop::Image { stack, image } => {
                        text += &format!("image {stack} {image}\n");
                    }
                    ClipBackdrop::Black => text += "black\n",
                }
                match self.place {
                    ClipPlace::At { left, top } => text += &format!("at {left} {top}\n"),
                    ClipPlace::Centred => text += "centred\n",
                }
                if let Some(sound) = &self.sound {
                    text += &format!("sound {} {}\n", sound.stack, sound.id);
                }
                if self.span != ClipSpan::WHOLE {
                    text += &format!("span {}\n", span_text(self.span));
                }
                for layer in &self.layers {
                    text += &format!("layer {} {} {}\n", layer.movie, layer.left, layer.top);
                    for part in &layer.parts {
                        text += &format!("part {} {}\n", part.start_millis, span_text(part.span));
                    }
                }
                for sound in &self.mixed {
                    text += &format!("mixed {} {}\n", sound.stack, sound.id);
                }
                if let Some(cut) = self.cut {
                    text += &format!("cut {cut}\n");
                }
                text
            }
        };
        ContentHash(Digest::of_bytes(text.as_bytes()).0)
    }

    /// The clip of the IR that plays it, lasting `millis`.
    pub fn clip(&self, millis: u32) -> Clip {
        Clip {
            media: MediaRef {
                hash: self.hash(),
                kind: MediaKind::Clip,
            },
            millis,
        }
    }
}

/// A span's start, end and way, as a clip's name lists them.
fn span_text(span: ClipSpan) -> String {
    let to = span.to_millis.map_or("end".to_owned(), |t| t.to_string());
    let way = if span.backwards {
        "backwards"
    } else {
        "forwards"
    };
    format!("{} {to} {way}", span.from_millis)
}

/// A movie hotspot's word for an edge: signed, with 10,000 added on some records.
pub(crate) fn edge(word: u16) -> i32 {
    let value = i32::from(word as i16);
    if value >= 10_000 {
        value - 10_000
    } else {
        value
    }
}

/// Gives the scenes of `disc`, lowered from `stack`, the clips of their cards' movie
/// hotspots that play once as the card is shown, and returns how to make each. Movies
/// that loop are the motion of the looks they loop on ([`loops`](crate::loops)).
pub(crate) fn lower_clips(stack: &Stack, disc: &mut Disc) -> BTreeMap<ContentHash, ClipSource> {
    let mut sources = BTreeMap::new();
    for scene in &mut disc.scenes {
        let card = (scene.id.0 & 0xffff) as u16;
        let Some(card) = stack.cards.get(&card) else {
            continue;
        };
        for hotspot in &card.hotspots {
            let Ok(Action::Movie { path, words, .. }) = &hotspot.action else {
                continue;
            };
            let movie = movie_name(path);
            let Some(listed) = CLIP_MOVIES.iter().find(|m| m.movie == movie) else {
                continue;
            };
            if words.len() < 6
                || words[5] != 1
                || words[2] == 1
                || crate::one_shots::played_by_buttons(&movie)
            {
                continue;
            }
            let (left, top) = (edge(words[0]), edge(words[1]) + 1);
            let source = ClipSource::over_still(&movie, scene.still.hash, left, top);
            let clip = source.clip(listed.millis);
            sources.insert(clip.media.hash, source);
            scene.clips.push(clip);
        }
    }
    sources
}

/// The milliseconds a sound resource (RIFF WAVE, PCM) plays, if it is one.
pub fn wave_millis(bytes: &[u8]) -> Option<u32> {
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut per_second, mut data) = (12, None, None);
    while at + 8 <= bytes.len() {
        let size = usize::try_from(word(at + 4)?).ok()?;
        match bytes.get(at..at + 4)? {
            // Bytes per second, from the format chunk.
            b"fmt " => per_second = word(at + 16),
            b"data" => data = Some(u64::try_from(size.min(bytes.len() - at - 8)).ok()?),
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    let per_second = u64::from(per_second.filter(|&b| b > 0)?);
    u32::try_from(data? * 1000 / per_second).ok()
}

/// The `MSND` an `MJMP` resource names: its first word, little-endian as the cards'
/// words are.
fn jump_target(jump: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(jump.get(..2)?.try_into().ok()?))
}

/// The sound resource `id` of `archive`: its `MSND`, or the `MSND` its `MJMP` names.
pub(crate) fn sound_resource<R: Read + Seek>(
    archive: &mut Archive<R>,
    id: u16,
) -> Option<(u16, Vec<u8>)> {
    let has =
        |archive: &Archive<R>, tag: Tag, id| archive.resources(tag).iter().any(|r| r.id() == id);
    let id = if has(archive, MSND, id) {
        id
    } else if has(archive, MJMP, id) {
        jump_target(&archive.read(MJMP, id).ok()?)?
    } else {
        return None;
    };
    Some((id, archive.read(MSND, id).ok()?))
}

/// Gives the links between `ages` (buttons that go to a scene of another age) their
/// clips, the linking sound of the age they go to, held over black, then its fly-by if
/// `has_movie` says the source has it, and `disc` its opening if the source has its
/// movies; adds how to make each clip to the lowering of the age the clip goes with
/// (the first age for the opening). Each age's linking sound is the sound its links
/// (opcode 40) name, in its own archive; an age with none has no linking sound.
pub(crate) fn lower_links_and_opening<R: Read + Seek>(
    ages: &mut [Age<'_, R>],
    lowered: &mut [Lowering],
    scenes: &mut [Scene],
    disc_opening: &mut Vec<Clip>,
    has_movie: &dyn Fn(&str) -> bool,
) {
    // The sound each age's links name, by the archive they go to.
    let mut named: BTreeMap<&str, u16> = BTreeMap::new();
    for age in ages.iter() {
        for card in age.stack.cards.values() {
            let scripts = card
                .hotspots
                .iter()
                .filter_map(|h| h.action.as_ref().ok())
                .flat_map(|a| a.scripts())
                .chain(card.init.iter())
                .chain(card.exit.iter());
            for script in scripts {
                for entry in &script.entries {
                    if entry.opcode != Opcode::ChangeStack {
                        continue;
                    }
                    let (Some(&to), Some(&sound)) = (entry.args.first(), entry.args.get(2)) else {
                        continue;
                    };
                    if let Some(&(_, stack, _, _)) = LINKS.iter().find(|l| l.0 == to) {
                        named.entry(stack).or_insert(sound);
                    }
                }
            }
        }
    }
    // Each age's clips on linking into it.
    let mut arriving: Vec<Vec<Clip>> = Vec::new();
    for (index, age) in ages.iter_mut().enumerate() {
        let name = age.stack.name.as_str();
        let mut clips = Vec::new();
        let sound = named
            .get(name)
            .and_then(|&id| sound_resource(age.archive, id));
        if let Some((id, bytes)) = sound
            && let Some(millis) = wave_millis(&bytes).filter(|&m| m > 0)
        {
            let source = ClipSource {
                movie: None,
                backdrop: ClipBackdrop::Black,
                place: ClipPlace::Centred,
                sound: Some(ClipSound {
                    stack: name.to_owned(),
                    id,
                }),
                span: ClipSpan::WHOLE,
                layers: Vec::new(),
                mixed: Vec::new(),
                cut: None,
            };
            clips.push(source.clip(millis));
            lowered[index].clips.insert(source.hash(), source);
        }
        let fly_by = FLY_BYS.iter().find(|(stack, _)| *stack == name);
        if let Some(&(_, movie)) = fly_by
            && has_movie(movie)
            && let Some(millis) = millis(movie)
        {
            let source = ClipSource {
                movie: Some(movie.to_owned()),
                backdrop: ClipBackdrop::Black,
                place: ClipPlace::Centred,
                sound: None,
                span: ClipSpan::WHOLE,
                layers: Vec::new(),
                mixed: Vec::new(),
                cut: None,
            };
            clips.push(source.clip(millis));
            lowered[index].clips.insert(source.hash(), source);
        }
        arriving.push(clips);
    }
    let age_of: BTreeMap<SceneId, usize> = lowered
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.disc.scenes.iter().map(move |s| (s.id, i)))
        .collect();
    for scene in scenes.iter_mut() {
        let here = age_of.get(&scene.id).copied();
        for button in &mut scene.buttons {
            let to = button.action.go_to.and_then(|to| age_of.get(&to).copied());
            if let Some(to) = to
                && Some(to) != here
            {
                button.action.clips = arriving[to].clone();
            }
        }
    }
    // The opening, if the source has all of it.
    if lowered.is_empty() || !OPENING.iter().all(|(movie, _)| has_movie(movie)) {
        return;
    }
    for (movie, place) in OPENING {
        let (backdrop, place) = match place {
            OpeningPlace::Centred => (ClipBackdrop::Black, ClipPlace::Centred),
            OpeningPlace::OnCard { image, left, top } => (
                ClipBackdrop::Image {
                    stack: "intro".to_owned(),
                    image,
                },
                ClipPlace::At { left, top },
            ),
        };
        let source = ClipSource {
            movie: Some(movie.to_owned()),
            backdrop,
            place,
            sound: None,
            span: ClipSpan::WHOLE,
            layers: Vec::new(),
            mixed: Vec::new(),
            cut: None,
        };
        disc_opening.push(source.clip(millis(movie).expect("the opening's movies are listed")));
        lowered[0].clips.insert(source.hash(), source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_signed_and_lose_the_ten_thousand() {
        assert_eq!(edge(12), 12);
        assert_eq!(edge(65_535), -1);
        assert_eq!(edge(10_216), 216);
    }

    #[test]
    fn a_movie_over_a_still_keeps_the_name_it_had() {
        let still = ContentHash([7; 32]);
        let text = format!("clip\nmovie synth/blink\nstill {still}\nat 12 34\n");
        assert_eq!(
            ClipSource::over_still("synth/blink", still, 12, 34).hash(),
            ContentHash(Digest::of_bytes(text.as_bytes()).0)
        );
        // Every other kind is named by all it is made from.
        let held = ClipSource {
            movie: None,
            backdrop: ClipBackdrop::Black,
            place: ClipPlace::Centred,
            sound: Some(ClipSound {
                stack: "stone".to_owned(),
                id: 3029,
            }),
            span: ClipSpan::WHOLE,
            layers: Vec::new(),
            mixed: Vec::new(),
            cut: None,
        };
        let other_sound = ClipSource {
            sound: Some(ClipSound {
                stack: "stone".to_owned(),
                id: 3030,
            }),
            ..held.clone()
        };
        assert_ne!(held.hash(), other_sound.hash());
        let image = ClipSource {
            movie: Some("intro/intro2".to_owned()),
            backdrop: ClipBackdrop::Image {
                stack: "intro".to_owned(),
                image: 3,
            },
            place: ClipPlace::At { left: 312, top: 71 },
            sound: None,
            span: ClipSpan::WHOLE,
            layers: Vec::new(),
            mixed: Vec::new(),
            cut: None,
        };
        assert_ne!(image.hash(), held.hash());
        // A part of a movie, or the movie backwards, is a clip of its own.
        let still = ClipSource::over_still("synth/blink", still, 12, 34);
        let part = ClipSource {
            span: ClipSpan {
                from_millis: 500,
                to_millis: Some(1000),
                backwards: false,
            },
            ..still.clone()
        };
        let backwards = ClipSource {
            span: ClipSpan {
                backwards: true,
                ..ClipSpan::WHOLE
            },
            ..still.clone()
        };
        assert_ne!(part.hash(), still.hash());
        assert_ne!(backwards.hash(), still.hash());
        assert_ne!(backwards.hash(), part.hash());
        // So is a movie with sounds mixed over it, by the sounds and their order.
        let sound = |id| ClipSound {
            stack: "synth".to_owned(),
            id,
        };
        let mixed = ClipSource {
            mixed: vec![sound(1), sound(2)],
            ..still.clone()
        };
        let swapped = ClipSource {
            mixed: vec![sound(2), sound(1)],
            ..still.clone()
        };
        assert_ne!(mixed.hash(), still.hash());
        assert_ne!(mixed.hash(), swapped.hash());
    }

    #[test]
    fn a_wave_lasts_its_data_at_its_byte_rate() {
        // 22,050 samples a second, 16-bit mono: 44,100 bytes a second.
        let mut wave = Vec::new();
        wave.extend(b"RIFF");
        wave.extend(0u32.to_le_bytes());
        wave.extend(b"WAVEfmt ");
        wave.extend(16u32.to_le_bytes());
        wave.extend([1, 0, 1, 0]);
        wave.extend(22_050u32.to_le_bytes());
        wave.extend(44_100u32.to_le_bytes());
        wave.extend([2, 0, 16, 0]);
        wave.extend(b"data");
        wave.extend(66_150u32.to_le_bytes());
        wave.extend(vec![0; 66_150]);
        assert_eq!(wave_millis(&wave), Some(1500));
        assert_eq!(wave_millis(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(wave_millis(b"not a wave"), None);
    }

    #[test]
    fn a_jump_names_its_sound_by_a_little_endian_word() {
        assert_eq!(jump_target(&[0x01, 0x10]), Some(4097));
        assert_eq!(jump_target(&[0x01]), None);
    }
}
