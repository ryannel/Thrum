//! One echo for every placed voice: a line that remembers what was sent, six answers read from it
//! at their own times and sides, and a feedback network that makes their tail.
//!
//! The sums are plain arithmetic, so a page and a Mac hear the same bits. A mix without an echo
//! never touches the lines, and one whose tail has died does no work until something sounds.

use crate::{Echo, SAMPLE_RATE};

/// Metres a sound goes in a second.
const SPEED: f64 = 343.0;
/// How much later than the first each answer comes, how loud it is, and the side it comes from, as
/// a direction in the world. No two gaps between them are alike, or the place would ring.
const ANSWERS: [(f64, f32, [f32; 2]); 6] = [
    (1.0, 1.0, [0.64, -0.77]),
    (1.29, -0.74, [-0.87, -0.5]),
    (1.57, 0.62, [0.94, 0.34]),
    (1.93, -0.47, [-0.42, 0.91]),
    (2.24, 0.38, [-0.98, 0.17]),
    (2.56, -0.3, [0.17, -0.98]),
];
/// The line's frames, a power of two: the last answer of the largest place, 2.54 seconds.
const LINE: usize = 1 << 17;
/// The delays that spread an answer out, and those that thicken the tail before it goes round. The
/// last two spread ring for most of a second, so a place with a short tail takes the first two.
const SPREAD: [usize; 4] = [223, 557, 1231, 2887];
const THICKEN: [usize; 3] = [113, 281, 601];
const DIFFUSION: f32 = 0.6;
/// The shortest tail, in seconds, that hides the ring of them all.
const ALL_SPREAD: f32 = 1.2;
/// The delays of the network, all prime, so that few of their echoes fall together.
const ROUNDS: [usize; 8] = [1553, 1867, 2239, 2659, 3109, 3581, 4001, 4513];
/// The frames in which one place becomes another: half a second.
const FADE: u32 = SAMPLE_RATE / 2;
/// Below this a filter's memory is silence. Smaller numbers yet are slow to count with.
const SILENT: f32 = 1e-15;

/// One delay that gives back all it is given, spread out in time.
struct AllPass {
    line: Box<[f32]>,
    at: usize,
}

impl AllPass {
    fn new(frames: usize) -> Self {
        Self {
            line: vec![0.0; frames].into(),
            at: 0,
        }
    }

    fn pass(&mut self, input: f32) -> f32 {
        let old = self.line[self.at];
        let kept = quiet(input + DIFFUSION * old);
        self.line[self.at] = kept;
        self.at += 1;
        if self.at == self.line.len() {
            self.at = 0;
        }
        old - DIFFUSION * kept
    }
}

/// A place in the units of the mix.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    lag: [usize; 6],
    gain: [f32; 6],
    /// The share of the way to the next sample that each answer's low-pass goes in a frame.
    share: [f32; 6],
    /// How much of what goes in is spread by the first two delays, and by all four.
    ragged: [f32; 2],
    wash: f32,
    /// What one round through each delay of the network keeps.
    keep: [f32; 8],
    /// The low-pass of a round.
    dull: f32,
    /// Frames until the whole of it is 90 decibels down.
    lasts: u32,
}

impl Place {
    fn new(echo: Echo) -> Self {
        let first = 2.0 * f64::from(echo.size) / SPEED * f64::from(SAMPLE_RATE);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the largest place's last answer is within the line"
        )]
        let lag = ANSWERS.map(|(later, ..)| (first * later).round() as usize);
        let tail = f64::from(echo.tail) * f64::from(SAMPLE_RATE);
        // Sixty decibels are 6.907755 times e's own fall.
        let kept = |frames: usize| falls(6.907_755 * frames as f64 / tail);
        #[expect(clippy::cast_possible_truncation, reason = "shares and gains")]
        let keep = ROUNDS.map(|frames| kept(frames) as f32);
        let mean = kept(3000);
        // A long tail holds more sound than a short one; this makes the whole of each as loud. Each
        // ear hears four and a half of the eight delays, or 2.12 times one.
        #[expect(clippy::cast_possible_truncation, reason = "a gain")]
        let wash = echo.wash * (0.47 * (1.0 - mean * mean).sqrt()) as f32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most fifteen seconds"
        )]
        let lasts = (lag[5] as f64 + 1.5 * tail) as u32 + 24_000;
        Self {
            lag,
            gain: ANSWERS.map(|(_, gain, _)| gain * echo.answers),
            share: ANSWERS.map(|(later, ..)| share(f64::from(echo.treble) / later)),
            ragged: if echo.tail < ALL_SPREAD {
                [echo.ragged, 0.0]
            } else {
                [0.0, echo.ragged]
            },
            wash,
            keep,
            // A round is short beside the way of an answer, and loses less.
            dull: share(f64::from(echo.treble) * 1.6),
            lasts,
        }
    }

    /// The same place with nothing in it to answer.
    fn hushed(self) -> Self {
        Self {
            gain: [0.0; 6],
            wash: 0.0,
            ..self
        }
    }
}

/// The share of the way to the next sample that a one-pole low-pass with this corner goes in a
/// frame.
fn share(corner: f64) -> f32 {
    let turn = std::f64::consts::TAU * corner.min(20_000.0) / f64::from(SAMPLE_RATE);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the share is between 0 and 1"
    )]
    let share = (1.0 - falls(turn)) as f32;
    share
}

/// `e` to the minus `turn`, by the first terms of its series. The exponential itself is a library
/// call, whose last bits differ between the Mac and WebAssembly.
fn falls(turn: f64) -> f64 {
    let part = turn / 64.0;
    let mut value =
        1.0 / (1.0 + part * (1.0 + part / 2.0 * (1.0 + part / 3.0 * (1.0 + part / 4.0))));
    for _ in 0..6 {
        value *= value;
    }
    value
}

fn quiet(value: f32) -> f32 {
    if value.abs() < SILENT { 0.0 } else { value }
}

/// The low-passes of one place's answers.
type Dulled = [f32; 6];

pub(super) struct Unit {
    line: Box<[f32]>,
    at: usize,
    spread: [AllPass; 4],
    thicken: [AllPass; 3],
    rounds: [Box<[f32]>; 8],
    round_at: [usize; 8],
    round_kept: [f32; 8],
    /// Where each answer comes from: its gains in the two ears.
    sides: [[f32; 2]; 6],
    from: Place,
    into: Place,
    /// The place last said, taken up when the fade that runs has ended.
    next: Option<Echo>,
    answers: [Dulled; 2],
    /// Frames left of the fade between the two places.
    fading: u32,
    /// An echo was said, so voices send to it.
    on: bool,
    /// Frames until the last of it has died away.
    awake: u32,
}

impl Unit {
    pub(super) fn new() -> Self {
        let hushed = Place::new(Echo {
            size: 1.0,
            answers: 0.0,
            wash: 0.0,
            tail: 0.1,
            treble: 100.0,
            ragged: 0.0,
        });
        let mut unit = Self {
            line: vec![0.0; LINE].into(),
            at: 0,
            spread: SPREAD.map(AllPass::new),
            thicken: THICKEN.map(AllPass::new),
            rounds: ROUNDS.map(|frames| vec![0.0; frames].into()),
            round_at: [0; 8],
            round_kept: [0.0; 8],
            sides: [[1.0; 2]; 6],
            from: hushed,
            into: hushed,
            next: None,
            answers: [[0.0; 6]; 2],
            fading: 0,
            on: false,
            awake: 0,
        };
        unit.face([1.0, 0.0, 0.0]);
        unit
    }

    /// Whether voices send to it.
    pub(super) const fn on(&self) -> bool {
        self.on
    }

    /// Become another place, or open air, in half a second.
    pub(super) fn set(&mut self, echo: Option<Echo>) {
        self.next = echo;
        self.on |= echo.is_some();
        if self.fading == 0 {
            self.fade();
        }
    }

    /// Be this place from the next frame.
    pub(super) fn settle(&mut self, echo: Option<Echo>) {
        self.next = echo;
        self.on = echo.is_some();
        self.into = echo.map_or(self.into.hushed(), Place::new);
        self.from = self.into;
        self.fading = 0;
    }

    fn fade(&mut self) {
        let hushed = self.into == self.into.hushed();
        let into = self.next.map_or(self.into.hushed(), Place::new);
        // Out of open air nothing else is heard on the way.
        self.from = if hushed { into.hushed() } else { self.into };
        if into == self.from {
            self.on = self.next.is_some();
            return;
        }
        self.into = into;
        if self.awake != 0 {
            self.awake = self.awake.max(into.lasts);
        }
        self.answers.swap(0, 1);
        self.fading = FADE;
    }

    /// Turn the sides of the answers as the listener turns. The place itself stands still.
    pub(super) fn face(&mut self, right: [f32; 3]) {
        self.sides = ANSWERS.map(|(_, _, [x, z])| {
            let pan = (x * right[0] + z * right[2]).clamp(-1.0, 1.0);
            [(1.0 - pan).sqrt(), (1.0 + pan).sqrt()]
        });
    }

    pub(super) fn clear(&mut self) {
        // Memory that no echo ever used stays untouched.
        if self.awake != 0 {
            self.line.fill(0.0);
            let passes = self.spread.iter_mut().chain(&mut self.thicken);
            passes.for_each(|pass| pass.line.fill(0.0));
            self.rounds.iter_mut().for_each(|round| round.fill(0.0));
        }
        self.round_kept = [0.0; 8];
        self.answers = [[0.0; 6]; 2];
        self.awake = 0;
        self.settle(self.next);
    }

    /// Take one frame of what the voices sent, and add what the place gives back.
    pub(super) fn answer(&mut self, sent: f32, out: &mut [f32; 2]) {
        if sent != 0.0 {
            self.awake = self.from.lasts.max(self.into.lasts);
        }
        if self.awake != 0 {
            self.awake -= 1;
            self.sound(sent, out);
        }
        if self.fading != 0 {
            self.fading -= 1;
            if self.fading == 0 {
                self.from = self.into;
                self.on = self.next.is_some();
                if self.next.map_or(self.into.hushed(), Place::new) != self.into {
                    self.fade();
                }
            }
        }
    }

    fn sound(&mut self, sent: f32, out: &mut [f32; 2]) {
        let mut spread = [sent; 2];
        for (index, pass) in self.spread.iter_mut().enumerate() {
            spread[1] = pass.pass(spread[1]);
            if index == 1 {
                spread[0] = spread[1];
            }
        }
        // How far the fade has come: 1 is all of the new place.
        let share = 1.0 - self.fading as f32 / FADE as f32;
        let mixed = |from: f32, into: f32| from + (into - from) * share;
        self.line[self.at] = (0..2).fold(sent, |sum, some| {
            let ragged = mixed(self.from.ragged[some], self.into.ragged[some]);
            sum + (spread[some] - sent) * ragged
        });
        let mut heard = [0.0; 2];
        let mut first = 0.0;
        let places = [(&self.into, share, 0), (&self.from, 1.0 - share, 1)];
        let sounding = if self.fading == 0 { 1 } else { 2 };
        for (place, weight, memory) in places.into_iter().take(sounding) {
            let kept = &mut self.answers[memory];
            first += weight * self.line[self.at.wrapping_sub(place.lag[0]) & (LINE - 1)];
            for (answer, side) in self.sides.iter().enumerate() {
                let past = self.line[self.at.wrapping_sub(place.lag[answer]) & (LINE - 1)];
                kept[answer] = quiet(kept[answer] + place.share[answer] * (past - kept[answer]));
                let answered = kept[answer] * place.gain[answer] * weight;
                heard[0] += answered * side[0];
                heard[1] += answered * side[1];
            }
        }
        self.at = (self.at + 1) & (LINE - 1);

        for pass in &mut self.thicken {
            first = pass.pass(first);
        }
        let mut rounds: [f32; 8] =
            std::array::from_fn(|round| self.rounds[round][self.round_at[round]]);
        let wash = mixed(self.from.wash, self.into.wash);
        let left = rounds[0] - rounds[1] + rounds[2] - rounds[3];
        let right = rounds[4] - rounds[5] + rounds[6] - rounds[7];
        out[0] += heard[0] + (left + right * 0.35) * wash;
        out[1] += heard[1] + (right - left * 0.35) * wash;
        // Every delay hears all the others, each with a different sign (Hadamard).
        for half in [1, 2, 4] {
            for low in (0..8).filter(|low| low & half == 0) {
                let (a, b) = (rounds[low], rounds[low + half]);
                rounds[low] = a + b;
                rounds[low + half] = a - b;
            }
        }
        let dull = mixed(self.from.dull, self.into.dull);
        for (round, mixed_in) in rounds.into_iter().enumerate() {
            let keep = mixed(self.from.keep[round], self.into.keep[round]);
            // One over the square root of eight keeps the sum as loud as its parts.
            let next = mixed_in * 0.353_553_4 * keep + first;
            let kept = &mut self.round_kept[round];
            *kept = quiet(*kept + dull * (next - *kept));
            self.rounds[round][self.round_at[round]] = *kept;
            self.round_at[round] += 1;
            if self.round_at[round] == self.rounds[round].len() {
                self.round_at[round] = 0;
            }
        }
    }
}
