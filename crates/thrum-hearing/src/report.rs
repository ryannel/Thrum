//! What was heard in a stretch of a mix, and what was not.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    RATE, SILENCE, decibels, meter,
    recorder::{Kind, Stretch, Told, Track, is_nothing},
    recording::{Join, Recording},
    spectrum::{BANDS, HOP, middle},
};

/// Seconds from one look to the next.
pub(crate) const LOOK: f64 = HOP as f64 / RATE as f64;
/// Looks in the standard's momentary reading.
const MOMENTARY: usize = 37;
/// A look this quiet is silence to a listener in an ordinary room, in LUFS.
const QUIET: f32 = -60.0;
/// The limiter bends a mix from here on, which is half a decibel under -2.
const KNEE: f32 = 0.75;

/// A place as the listener has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Where {
    /// Its place in the world.
    pub place: [f32; 3],
    /// Metres or units to the right of the listener, above and ahead of it.
    pub right: f32,
    /// How far up, which in a flat scene is up the screen.
    pub up: f32,
    /// How far ahead. A flat scene has none.
    pub ahead: Option<f32>,
    /// How far it carries. None carries everywhere.
    pub radius: Option<f32>,
}

impl Where {
    /// How far off it is.
    #[must_use]
    pub fn away(&self) -> f32 {
        self.right.hypot(self.up).hypot(self.ahead.unwrap_or(0.0))
    }

    /// Whether it is too far off to be heard at all.
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        self.radius.is_some_and(|radius| self.away() >= radius)
    }
}

/// From one second of the run to another.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    /// The second it begins at.
    pub from: f32,
    /// The second it ends at.
    pub to: f32,
    /// How much of the sound came through then, from 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<f32>,
}

/// The loudest moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loudest {
    /// The second it ends at.
    pub at: f32,
    /// Its momentary loudness in LUFS.
    pub loudness: f32,
}

/// Where the mix was louder than it can be played.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Limited {
    /// Seconds in which the mix went over full scale, or in which the limiter bent it when it never
    /// did.
    pub seconds: f32,
    /// When.
    pub spans: Vec<Span>,
    /// How far over full scale the mix would have gone at most, in decibels. Under zero it was
    /// bent a little and would not have clipped.
    pub over: f32,
    /// The sounds that were loudest in it, loudest first.
    pub by: Vec<String>,
}

/// One time that a sound was heard, or one thing that makes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// The second of the run it was first heard in.
    pub from: f32,
    /// The second it was last heard in.
    pub to: f32,
    /// The world's tick when it was played.
    pub tick: Option<u64>,
    /// The line of code that played it.
    pub line: Option<String>,
    /// The thing that makes it, or the nearest to where it was played.
    pub on: Option<String>,
    /// Where it was when it was played, or is now.
    pub at: Option<Where>,
    /// Its volume as the game said it.
    pub volume: f32,
    /// How much of it a wall takes, from 0 to 1.
    pub muffle: f32,
    /// The loudest 400 ms of it in the mix, in LUFS.
    pub loudness: f32,
    /// Where it was heard between the ears: -1 for the left alone, 1 for the right.
    pub side: f32,
    /// How much of it came through, from 0 to 1.
    pub through: f32,
    /// How many decibels it stands over what else sounded in its bands, or under.
    pub over: f32,
    /// What hid the most of it.
    pub hidden_by: Option<String>,
}

/// All that was heard of one sound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    /// Its name in the game's catalog.
    pub name: String,
    /// What kind of sound it is.
    pub kind: Kind,
    /// Seconds of the stretch in which it was heard at all.
    pub seconds: f32,
    /// The loudest 400 ms of it, meaned over its plays, in LUFS.
    pub loudness: f32,
    /// Where it was heard between the ears: -1 for the left alone, 1 for the right.
    pub side: f32,
    /// How much of it came through, from 0 to 1.
    pub through: f32,
    /// How many decibels it stands over what else sounded in its bands, or under.
    pub over: f32,
    /// What hid the most of it, and what share of the hidden part that was.
    pub hidden_by: Option<(String, f32)>,
    /// What its recording is like by itself.
    pub recording: Option<Recording>,
    /// How its end leads on, for what goes round.
    #[serde(default)]
    pub join: Option<Join>,
    /// Each play, in order.
    pub plays: Vec<Played>,
    /// When it sounded, and how much came through then.
    pub when: Vec<Span>,
}

/// A sound that was played and not heard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Missed {
    /// The sound's name.
    pub name: String,
    /// Why it was not heard.
    pub why: String,
    /// The line of code that played it.
    pub line: Option<String>,
    /// Where it was. Of several, the nearest.
    pub at: Option<Where>,
    /// The second it was last played at.
    #[serde(default)]
    pub last: f32,
    /// How often.
    pub times: u32,
}

/// What a listener would say of a stretch of a mix. Every second in it is counted from the beginning
/// of the run that the stretch is of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// The second of the run that the stretch begins at.
    #[serde(default)]
    pub from: f32,
    /// Seconds before it that were asked for and are no longer kept.
    #[serde(default)]
    pub left_out: f32,
    /// How long the stretch is.
    pub seconds: f32,
    /// Its integrated loudness in LUFS.
    pub loudness: f32,
    /// Its loudest moment.
    pub loudest: Loudest,
    /// The momentary loudness every tenth of a second, in LUFS.
    pub momentary: Vec<f32>,
    /// Its true peak in dBTP.
    pub peak: f32,
    /// Where it was limited, if it was.
    pub limited: Option<Limited>,
    /// Where nothing was heard for half a second or longer.
    pub silent: Vec<Span>,
    /// How many decibels louder the right was than the left.
    pub right: f32,
    /// What was heard, the loudest first and the echo last. A file that no game made has none.
    pub sounds: Vec<Sound>,
    /// What was played and not heard.
    pub missed: Vec<Missed>,
    /// The sounds of the game that nothing has asked for since it started.
    pub never: Vec<String>,
    /// The player's volumes: the master, the music's and the effects'.
    #[serde(default)]
    pub volumes: Option<[f32; 3]>,
    /// The one sound that the stretch is of, taken out of the mix. How it came through is told as the
    /// whole mix had it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alone: Option<String>,
    /// The events of the game that were sent and that no frame function ever played a sound for, with
    /// how often, since it started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsounded: Vec<(String, u32)>,
}

/// How far what is loud in one band is heard into the others: 25 decibels less for each band under
/// it and 10 for each over it.
fn spread(bands: &[f32; BANDS]) -> [f32; BANDS] {
    const DOWN: f32 = 0.003_162_278;
    const UP: f32 = 0.1;
    let mut out = *bands;
    let mut carried = 0.0;
    for band in 0..BANDS {
        carried *= UP;
        out[band] += carried;
        carried += bands[band];
    }
    carried = 0.0;
    for band in (0..BANDS).rev() {
        carried *= DOWN;
        out[band] += carried;
        carried += bands[band];
    }
    out
}

/// What a room and an ear leave of each band when nothing else sounds, as a mean square: at the
/// level people play at, some 25 decibels over the quietest that an ear hears, so that the bass has
/// to be much louder than the middle.
fn quiet() -> [f32; BANDS] {
    std::array::from_fn(|band| {
        let khz = middle(band) / 1000.0;
        // Terhardt's curve of the quietest sound heard, 0 around 2 kHz.
        let ear =
            3.64 * khz.powf(-0.8) - 6.5 * (-0.6 * (khz - 3.3).powi(2)).exp() + 1e-3 * khz.powi(4);
        #[expect(clippy::cast_possible_truncation, reason = "a level")]
        let power = 10_f64.powf((ear.min(45.0) - 73.0) / 10.0) as f32;
        power
    })
}

/// How much of what hides a sound is left one look after it ends: 3 decibels less.
const LINGERS: f32 = 0.5;
/// The looks in which that is gone.
const GONE: usize = 12;

type Bands = [[f32; BANDS]; 2];

/// What one family hides in each look of the stretch: its levels spread over the bands, and what
/// lingers of them.
struct Family<'a> {
    name: &'a str,
    looks: Vec<Option<Box<Bands>>>,
}

impl Family<'_> {
    fn add(&mut self, look: usize, told: &Told) {
        let bands = self.looks[look].get_or_insert_with(|| Box::new([[0.0; BANDS]; 2]));
        for (ear, bands) in bands.iter_mut().enumerate() {
            for (sum, band) in bands.iter_mut().zip(spread(&told.bands(ear))) {
                *sum += band;
            }
        }
    }

    fn linger(&mut self) {
        let mut since = GONE;
        for look in 1..self.looks.len() {
            let (before, rest) = self.looks.split_at_mut(look);
            since = if rest[0].is_some() { 0 } else { since + 1 };
            let Some(last) = before[look - 1].as_deref().filter(|_| since <= GONE) else {
                continue;
            };
            let now = rest[0].get_or_insert_with(|| Box::new([[0.0; BANDS]; 2]));
            for (now, last) in now.as_flattened_mut().iter_mut().zip(last.as_flattened()) {
                *now = now.max(*last * LINGERS);
            }
        }
    }
}

/// A track's looks that fall in the stretch, each with its place in it.
pub(crate) fn within(
    track: &Track,
    begins: u64,
    ends: u64,
) -> impl Iterator<Item = (usize, &Told)> {
    let skipped = begins.saturating_sub(track.first);
    let first = track.first.max(begins);
    track
        .looks
        .iter()
        .skip(usize::try_from(skipped).unwrap_or(usize::MAX))
        .enumerate()
        .map(move |(nth, told)| (first + nth as u64, told))
        .take_while(move |&(look, _)| look < ends)
        .map(move |(look, told)| (usize::try_from(look - begins).unwrap_or(usize::MAX), told))
}

/// Sounds that do not hide one another: every play of one, or the layers of one track.
fn family<'a>(track: &Track, name: &'a str) -> &'a str {
    match track.fact.as_ref().map(|fact| fact.kind) {
        Some(Kind::Music) => name.split_once(": ").map_or(name, |(track, _)| track),
        _ => name,
    }
}

/// Everything about how much of a sound came through, summed over its looks and bands.
#[derive(Default)]
struct Through {
    /// How far each part of it stood over what else sounded there, in decibels, and what it counts.
    parts: Vec<(f32, f32)>,
    hiders: BTreeMap<String, f32>,
    /// What came through and what there was, look by look.
    looks: Vec<(usize, f32, f32)>,
}

impl Through {
    fn add(&mut self, other: &Self) {
        self.parts.extend(&other.parts);
        for (name, share) in &other.hiders {
            *self.hiders.entry(name.clone()).or_default() += share;
        }
        self.looks.extend(&other.looks);
    }

    fn share(&self) -> f32 {
        let (through, all) = self.parts.iter().fold((0.0, 0.0), |(through, all), part| {
            (
                through + if part.0 >= 0.0 { part.1 } else { 0.0 },
                all + part.1,
            )
        });
        if all > 0.0 { through / all } else { 0.0 }
    }

    /// How far the middle part of it stands over the rest: so many decibels louder or quieter, and
    /// half of it would come through.
    fn over(&mut self) -> f32 {
        self.parts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let half = self.parts.iter().map(|part| part.1).sum::<f32>() / 2.0;
        let mut sum = 0.0;
        self.parts
            .iter()
            .find(|part| {
                sum += part.1;
                sum >= half
            })
            .map_or(SILENCE, |part| part.0)
    }

    /// What hid the most of it.
    fn hidden_by(&self) -> Option<(String, f32)> {
        let all: f32 = self.hiders.values().sum();
        let (name, share) = self.hiders.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
        (all > 0.0 && !name.is_empty()).then(|| (name.clone(), share / all))
    }
}

/// How much of one track came through the families that are not its own.
fn through(
    looks: &[(usize, &Told)],
    own: &str,
    families: &[Family<'_>],
    quiet: &[f32; BANDS],
    weights: &[f32; BANDS],
) -> Through {
    let strongest = looks
        .iter()
        .flat_map(|(_, told)| [told.bands(0), told.bands(1)])
        .flat_map(|bands| std::array::from_fn::<f32, BANDS, _>(|at| bands[at] * weights[at]))
        .fold(0.0, f32::max);
    let mut all = Through::default();
    if strongest <= 0.0 {
        return all;
    }
    for &(look, told) in looks {
        let others: Vec<(&str, &Bands)> = families
            .iter()
            .filter(|other| other.name != own)
            .filter_map(|other| Some((other.name, other.looks[look].as_deref()?)))
            .collect();
        let mut hidden = [[0.0_f32; BANDS]; 2];
        for (_, bands) in &others {
            for (sum, band) in hidden
                .as_flattened_mut()
                .iter_mut()
                .zip(bands.as_flattened())
            {
                *sum += band;
            }
        }
        let ears = [told.bands(0), told.bands(1)];
        let (mut came, mut there) = (0.0, 0.0);
        for band in 0..BANDS {
            let both = [ears[0][band], ears[1][band]];
            let strength = both[0].max(both[1]) * weights[band];
            // What is 24 decibels under the strongest of it is no part of how it is known.
            if strength < strongest * 0.004 {
                continue;
            }
            let count = (strength / strongest).powf(0.3);
            let over = |ear: usize| both[ear] / (hidden[ear][band] + quiet[band]);
            // A listener attends to the ear that has it clearer.
            let ear = usize::from(over(1) > over(0));
            let decibels = 10.0 * over(ear).max(1e-7).log10();
            all.parts.push((decibels, count));
            there += count;
            if decibels >= 0.0 {
                came += count;
                continue;
            }
            // Nothing but its own quietness, unless something else sounds there.
            let mut hider = ("", quiet[band]);
            for (name, bands) in &others {
                if bands[ear][band] > hider.1 {
                    hider = (name, bands[ear][band]);
                }
            }
            *all.hiders.entry(hider.0.to_owned()).or_default() += count;
        }
        all.looks.push((look, came, there));
    }
    all
}

/// The power of both ears in a look.
fn power(told: &Told) -> f64 {
    f64::from(told.loud[0]) + f64::from(told.loud[1])
}

/// The loudest 400 ms of these powers, each with its look, in LUFS.
fn loudest(looks: impl Iterator<Item = (usize, f64)>) -> f32 {
    let mut window = std::collections::VecDeque::new();
    let (mut sum, mut most) = (0.0_f64, 0.0_f64);
    for (look, power) in looks {
        window.push_back((look, power));
        sum += power;
        while window
            .front()
            .is_some_and(|&(first, _)| look - first >= MOMENTARY)
        {
            sum -= window.pop_front().map_or(0.0, |(_, power)| power);
        }
        most = most.max(sum);
    }
    level(most / MOMENTARY as f64)
}

fn level(power: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "a level in decibels")]
    let level = meter::lufs(power).max(f64::from(SILENCE)) as f32;
    level
}

/// Where between the ears these powers are, by the law the mix pans with.
fn side([left, right]: [f64; 2]) -> f32 {
    if left + right <= 0.0 {
        return 0.0;
    }
    #[expect(clippy::cast_possible_truncation, reason = "from -1 to 1")]
    let side = (right.sqrt().atan2(left.sqrt()) / std::f64::consts::FRAC_PI_4 - 1.0) as f32;
    side
}

fn powers<'a>(looks: impl Iterator<Item = &'a Told>) -> [f64; 2] {
    looks.fold([0.0; 2], |sum, told| {
        [0, 1].map(|ear| sum[ear] + f64::from(told.loud[ear]))
    })
}

#[expect(clippy::cast_possible_truncation, reason = "seconds of a stretch")]
fn second(look: usize) -> f32 {
    (look as f64 * LOOK) as f32
}

/// Looks one after another that hold, joined over gaps of up to a tenth of a second.
fn spans(looks: impl Iterator<Item = usize>) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for look in looks {
        let (from, to) = (second(look), second(look + 1));
        match spans.last_mut() {
            Some(span) if from - span.to < 0.1 => span.to = to,
            _ => spans.push(Span {
                from,
                to,
                through: None,
            }),
        }
    }
    spans
}

pub(crate) fn of(stretch: &Stretch<'_>) -> Report {
    let measured = meter::loudness(stretch.frames.iter());
    let loudest = measured
        .momentary
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))
        .map(|(step, loudness)| Loudest {
            at: (step + 1) as f32 / 10.0,
            loudness: *loudness,
        });
    let ears = stretch
        .frames
        .iter()
        .fold([0.0; 2], |sum: [f64; 2], frame| {
            [0, 1].map(|ear| sum[ear] + f64::from(frame[ear]).powi(2))
        });
    let mut report = Report {
        seconds: stretch.frames.len() as f32 / RATE as f32,
        loudness: measured.integrated,
        loudest: loudest.unwrap_or_default(),
        peak: meter::true_peak(stretch.frames.iter()),
        silent: silent(
            &measured.momentary,
            stretch.frames.len() as f32 / RATE as f32,
        ),
        momentary: measured.momentary,
        right: decibels(ears[1] + 1e-9) - decibels(ears[0] + 1e-9),
        ..Report::default()
    };
    report.sounds = sounds(stretch);
    report.limited = limited(stretch);
    report.missed = missed(stretch);
    report.left_out = stretch.left_out;
    report.begin_at(stretch.from);
    report
}

/// The report on a sound that no game made: what is in the frames and nothing more.
#[must_use]
fn plain(frames: Vec<[f32; 2]>) -> Report {
    let highest = frames
        .chunks(HOP)
        .map(|hop| {
            hop.iter()
                .flatten()
                .fold(0.0_f32, |high, x| high.max(x.abs()))
        })
        .collect();
    let mut report = of(&Stretch {
        from: 0.0,
        left_out: 0.0,
        begins: 0,
        ends: (frames.len() / HOP) as u64,
        frames,
        highest: &highest,
        highest_from: 0,
        tracks: &BTreeMap::new(),
        missed: &std::collections::VecDeque::new(),
    });
    // Whether a limiter was at work is not to be seen from here.
    report.limited = None;
    report
}

impl Report {
    /// The report on a sound that no game made.
    #[must_use]
    pub fn plain(frames: Vec<[f32; 2]>) -> Self {
        plain(frames)
    }

    /// Count its seconds from the beginning of the run, `from` seconds before the stretch.
    fn begin_at(&mut self, from: f32) {
        self.from = from;
        self.loudest.at += from;
        let sounds = &mut self.sounds;
        for play in sounds.iter_mut().flat_map(|own| &mut own.plays) {
            play.from += from;
            play.to += from;
        }
        for missed in &mut self.missed {
            missed.last += from;
        }
        let limited = self.limited.iter_mut().flat_map(|own| &mut own.spans);
        let when = sounds.iter_mut().flat_map(|own| &mut own.when);
        for span in limited.chain(when).chain(&mut self.silent) {
            span.from += from;
            span.to += from;
        }
    }

    /// Add something that was asked for and not heard. The same again is counted, and of its places
    /// the nearest is kept.
    pub fn miss(&mut self, missed: Missed) {
        let known = self.missed.iter_mut().find(|known| {
            known.name == missed.name && known.why == missed.why && known.line == missed.line
        });
        let Some(known) = known else {
            self.missed.push(missed);
            return;
        };
        known.times += missed.times;
        known.last = known.last.max(missed.last);
        let away = |at: &Option<Where>| at.map_or(f32::INFINITY, |at| at.away());
        if away(&missed.at) < away(&known.at) {
            known.at = missed.at;
        }
    }
}

fn silent(momentary: &[f32], seconds: f32) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (step, level) in momentary.iter().enumerate() {
        // A reading looks back 400 ms, so it is quiet that long after the last sound.
        let begins = step.saturating_sub(3) as f32 / 10.0;
        let ends = (step + 1) as f32 / 10.0;
        if *level > QUIET {
            continue;
        }
        match spans.last_mut() {
            Some(span) if span.to >= begins => span.to = ends,
            _ => spans.push(Span {
                from: begins,
                to: ends,
                through: None,
            }),
        }
    }
    // The last reading may be of a tenth that is not whole.
    if let Some(last) = spans.last_mut() {
        last.to = last.to.min(seconds);
    }
    spans.retain(|span| span.to - span.from >= 0.45);
    spans
}

fn limited(stretch: &Stretch<'_>) -> Option<Limited> {
    let skipped = stretch.begins.saturating_sub(stretch.highest_from);
    let highs = || {
        let skipped = usize::try_from(skipped).unwrap_or(usize::MAX);
        stretch.highest.iter().skip(skipped).copied().enumerate()
    };
    let highest = highs().map(|look| look.1).fold(0.0, f32::max);
    if highest < KNEE {
        return None;
    }
    // Where a mix goes over the top, what only comes near it is not worth a word.
    let least = if highest > 1.0 { 1.0 } else { KNEE };
    let looks: Vec<_> = highs().filter(|look| look.1 >= least).collect();
    let mut by = BTreeMap::<&str, (f64, bool)>::new();
    for track in stretch.tracks.values() {
        let Some(fact) = &track.fact else { continue };
        for (look, told) in within(track, stretch.begins, stretch.ends) {
            if looks.binary_search_by(|own| own.0.cmp(&look)).is_ok() {
                let own = by.entry(&fact.name).or_default();
                *own = (own.0 + power(told), fact.kind == Kind::Echo);
            }
        }
    }
    // The echo is louder only because of what it answers.
    if by.len() > 1 {
        by.retain(|_, (_, echo)| !*echo);
    }
    let mut by: Vec<_> = by
        .into_iter()
        .map(|(name, (power, _))| (name, power))
        .collect();
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    let most = by.first().map_or(0.0, |own| own.1);
    Some(Limited {
        seconds: second(looks.len()),
        spans: spans(looks.iter().map(|look| look.0)),
        over: 20.0 * highest.log10(),
        by: by
            .into_iter()
            .filter(|own| own.1 >= most / 4.0)
            .take(3)
            .map(|own| own.0.to_owned())
            .collect(),
    })
}

fn missed(stretch: &Stretch<'_>) -> Vec<Missed> {
    let mut all = Report::default();
    for (look, own) in stretch.missed {
        let Some(look) = look.checked_sub(stretch.begins) else {
            continue;
        };
        all.miss(Missed {
            last: second(usize::try_from(look).unwrap_or(0)),
            ..own.clone()
        });
    }
    all.missed
}

/// The least that `when` tells apart.
const STEP: usize = 5;

/// When a sound was heard, and how much came through then.
fn when(looks: &[(usize, f32, f32)]) -> Vec<Span> {
    let mut steps = BTreeMap::<usize, (f32, f32)>::new();
    for &(look, came, there) in looks {
        let step = steps.entry(look / STEP).or_default();
        *step = (step.0 + came, step.1 + there);
    }
    let mut spans: Vec<Span> = Vec::new();
    for (step, (came, there)) in steps {
        if there <= 0.0 {
            continue;
        }
        let through = came / there;
        let (from, to) = (second(step * STEP), second((step + 1) * STEP));
        match spans.last_mut() {
            Some(span)
                if span.to >= from - 0.001
                    && span.through.is_some_and(|own| (own - through).abs() < 0.2) =>
            {
                span.to = to;
            }
            _ => spans.push(Span {
                from,
                to,
                through: Some((through * 100.0).round() / 100.0),
            }),
        }
    }
    spans
}

fn sounds(stretch: &Stretch<'_>) -> Vec<Sound> {
    let quiet = quiet();
    #[expect(clippy::cast_possible_truncation, reason = "a gain")]
    let weights = std::array::from_fn(|band| meter::weight(middle(band)) as f32);
    let tracks: Vec<_> = stretch
        .tracks
        .values()
        .filter_map(|track| {
            let fact = track.fact.as_ref()?;
            let looks: Vec<_> = within(track, stretch.begins, stretch.ends).collect();
            let heard = looks.iter().any(|(_, told)| told.is_heard());
            heard.then_some((track, fact, looks))
        })
        .collect();
    let long = usize::try_from(stretch.ends.saturating_sub(stretch.begins)).unwrap_or(0);
    let mut families: Vec<Family<'_>> = Vec::new();
    for (track, fact, looks) in &tracks {
        // The echo is of every sound, and to a listener it belongs to the sound.
        if fact.kind == Kind::Echo {
            continue;
        }
        let name = family(track, &fact.name);
        let own = families.iter().position(|own| own.name == name);
        let own = own.unwrap_or_else(|| {
            families.push(Family {
                name,
                looks: vec![None; long],
            });
            families.len() - 1
        });
        for (look, told) in looks {
            if !is_nothing(told.loud) {
                families[own].add(*look, told);
            }
        }
    }
    families.iter_mut().for_each(Family::linger);
    // Each sound with what came through of all its plays, their powers by ear, and by look.
    let mut all = BTreeMap::<&str, (Sound, Through, [f64; 2], BTreeMap<usize, f64>)>::new();
    for (track, fact, looks) in &tracks {
        let name = family(track, &fact.name);
        let mut own = through(looks, name, &families, &quiet, &weights);
        let heard: Vec<_> = looks
            .iter()
            .filter(|(_, told)| level(f64::from(told.loud[0] + told.loud[1])) > QUIET)
            .map(|(look, _)| *look)
            .collect();
        let powers = powers(looks.iter().map(|(_, told)| *told));
        let ends = |look: Option<&usize>| second(look.copied().unwrap_or(looks[0].0));
        let played = Played {
            from: ends(heard.first()),
            to: ends(heard.last()) + second(1),
            tick: fact.tick,
            line: fact.line.clone(),
            on: fact.on.clone(),
            at: fact.at,
            volume: fact.volume,
            muffle: fact.muffle,
            loudness: loudest(looks.iter().map(|(look, told)| (*look, power(told)))),
            side: side(powers),
            through: own.share(),
            over: own.over(),
            hidden_by: own.hidden_by().map(|(name, _)| name),
        };
        let entry = all.entry(&fact.name).or_insert_with(|| {
            let sound = Sound {
                name: fact.name.clone(),
                kind: fact.kind,
                seconds: 0.0,
                loudness: SILENCE,
                side: 0.0,
                through: 0.0,
                over: 0.0,
                hidden_by: None,
                recording: None,
                join: None,
                plays: Vec::new(),
                when: Vec::new(),
            };
            (sound, Through::default(), [0.0; 2], BTreeMap::new())
        });
        entry.0.plays.push(played);
        entry.1.add(&own);
        entry.2 = [0, 1].map(|ear| entry.2[ear] + powers[ear]);
        for (look, told) in looks {
            *entry.3.entry(*look).or_default() += power(told);
        }
    }
    let mut sounds: Vec<_> = all
        .into_values()
        .map(|(mut sound, mut own, powers, looks)| {
            sound.plays.sort_by(|a, b| a.from.total_cmp(&b.from));
            // Plays that sound together are louder together.
            sound.loudness = loudest(looks.into_iter());
            sound.side = side(powers);
            sound.through = own.share();
            sound.over = own.over();
            sound.hidden_by = own.hidden_by();
            sound.when = when(&own.looks);
            sound.seconds = sound.when.iter().map(|span| span.to - span.from).sum();
            sound
        })
        .collect();
    // The echo is as loud as what it answers, and tells less.
    let echo = |own: &Sound| own.kind == Kind::Echo;
    sounds.sort_by(|a, b| (echo(a).cmp(&echo(b))).then_with(|| b.loudness.total_cmp(&a.loudness)));
    sounds
}

#[cfg(test)]
mod tests;
