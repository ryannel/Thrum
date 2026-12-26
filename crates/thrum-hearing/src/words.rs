//! A report in the words of somebody who listened.

use std::fmt::{self, Write as _};

use crate::{
    SILENCE,
    recorder::Kind,
    report::{Played, Report, Sound, Span, Where},
};

/// The most sounds that a report names unless more is asked.
const MOST: usize = 12;

impl fmt::Display for Report {
    /// What was heard, short: the whole, the loudest dozen sounds and what was not heard.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.words(false).map_err(|_| fmt::Error)?)
    }
}

impl Report {
    /// What was heard, in words. `all` names every play and every sound.
    ///
    /// # Errors
    /// None: it is written to a string.
    pub fn words(&self, all: bool) -> Result<String, fmt::Error> {
        let mut out = String::new();
        self.whole(&mut out)?;
        if !self.sounds.is_empty() {
            let echo = self.sounds.iter().any(|sound| sound.kind == Kind::Echo);
            let last = if echo { " and the echo last" } else { "" };
            writeln!(out, "\nHeard, the loudest first{last} (LUFS):")?;
        }
        let most = if all { usize::MAX } else { MOST };
        for sound in self.sounds.iter().take(most) {
            sound.line(&mut out, self, all)?;
        }
        if self.sounds.len() > most {
            writeln!(out, "  and {} quieter ones", self.sounds.len() - most)?;
        }
        if !self.missed.is_empty() {
            writeln!(out, "\nPlayed and not heard:")?;
        }
        for missed in self.missed.iter().take(most) {
            write!(
                out,
                "  {}{}: {}",
                missed.name,
                times(missed.times),
                missed.why
            )?;
            if let Some(at) = &missed.at {
                let which = if missed.times > 1 {
                    "The nearest"
                } else {
                    "It"
                };
                write!(out, ". {which} was {}", at.words())?;
                if let Some(radius) = at.radius {
                    write!(out, ", and it carries {}", length(radius))?;
                }
            }
            if let Some(line) = &missed.line {
                write!(out, "  [{line}]")?;
            }
            writeln!(out)?;
        }
        if !self.unsounded.is_empty() {
            let shown = self.unsounded.len().min(if all { usize::MAX } else { 8 });
            let told: Vec<_> = self.unsounded[..shown]
                .iter()
                .map(|(name, sent)| format!("{name}{}", times(*sent)))
                .collect();
            write!(
                out,
                "\nSent since the game started, and no frame function played a sound for them: {}",
                told.join(", ")
            )?;
            if self.unsounded.len() > shown {
                write!(out, " and {} more", self.unsounded.len() - shown)?;
            }
            writeln!(out)?;
        }
        if !self.never.is_empty() {
            let shown = self.never.len().min(if all { usize::MAX } else { 8 });
            write!(
                out,
                "\nNothing has asked for these since the game started: {}",
                self.never[..shown].join(", ")
            )?;
            if self.never.len() > shown {
                write!(out, " and {} more", self.never.len() - shown)?;
            }
            writeln!(out)?;
        }
        Ok(out)
    }

    /// The first lines: how long, how loud, limited where and silent when.
    fn whole(&self, out: &mut String) -> fmt::Result {
        if let Some(alone) = &self.alone {
            writeln!(out, "{alone} by itself, as loud as it is in the game.")?;
        }
        if self.from > 0.0 || self.left_out > 0.0 {
            let to = self.from + self.seconds;
            write!(out, "From second {:.1} to {to:.1} of the run", self.from)?;
            if self.left_out > 0.0 {
                write!(
                    out,
                    ", without the {:.1} s before that, which are no longer kept",
                    self.left_out
                )?;
            }
            out.push_str(": ");
        }
        if self.loudest.loudness <= SILENCE {
            return writeln!(out, "{:.1} s of silence.", self.seconds);
        }
        writeln!(
            out,
            "{:.1} s at {:.1} LUFS in all. The loudest moment is {:.1} LUFS at {:.1} s, and the true peak {:.1} dBTP.",
            self.seconds, self.loudness, self.loudest.loudness, self.loudest.at, self.peak
        )?;
        if let Some(limited) = &self.limited {
            let by = limited.by.join(" with ");
            if limited.over > 0.0 {
                write!(
                    out,
                    "CLIPS: {:.1} dB too loud at worst, so the limiter squashes it for {:.2} s, {}.",
                    limited.over,
                    limited.seconds,
                    moments(&limited.spans)
                )?;
            } else {
                write!(
                    out,
                    "Close to the top: the limiter softens it a little for {:.2} s, {}.",
                    limited.seconds,
                    moments(&limited.spans)
                )?;
            }
            if by.is_empty() {
                writeln!(out)?;
            } else {
                writeln!(out, " Loudest there: {by}.")?;
            }
        }
        if let Some(volumes) = self.volumes {
            for (volume, name) in volumes.into_iter().zip(["master", "music", "effects"]) {
                if volume <= 0.01 {
                    writeln!(out, "The player's {name} volume is off.")?;
                }
            }
        }
        if !self.silent.is_empty() {
            writeln!(out, "Silent {}.", moments(&self.silent))?;
        }
        if self.right.abs() > 6.0 {
            let side = if self.right > 0.0 { "right" } else { "left" };
            writeln!(
                out,
                "The {side} is {:.0} dB louder than the other side.",
                self.right.abs()
            )?;
        }
        Ok(())
    }
}

impl Sound {
    /// How it came through, in words.
    #[must_use]
    pub fn verdict(&self) -> String {
        verdict(
            self.through,
            self.over,
            self.hidden_by.as_ref().map(|(name, _)| name.as_str()),
        )
    }

    /// The thing that made it, or that there is none where it was played, which is often a place
    /// that was worked out wrong.
    fn whose(&self, play: &Played) -> String {
        match &play.on {
            // One without a name of its own tells nobody anything.
            Some(on) if on.starts_with("entity") => String::new(),
            Some(on) if self.kind == Kind::Loop => format!(" on {on}"),
            Some(on) => format!(" by {on}"),
            None if self.kind == Kind::Play && play.at.is_some() => " with nothing near".to_owned(),
            None => String::new(),
        }
    }

    /// Where the level of a play went between its recording and the ear.
    fn went(&self, play: &Played, volumes: Option<[f32; 3]>) -> Option<String> {
        let file = self.recording?.loudness;
        let [master, _, effects] = volumes.unwrap_or([1.0; 3]);
        let takes = |volume: f32| -crate::decibels(f64::from(volume).powi(2) + 1e-9);
        let (own, player) = (takes(play.volume), takes(master * effects));
        let way = file - play.loudness - own - player;
        // Distance takes what the engine says it does and the rest of the way is the wall's, treble and
        // all. With no wall it is all the distance's: the air takes treble too.
        let near = play.at.and_then(|at| {
            let radius = at.radius?;
            let near = (1.0 - at.away() / radius).max(0.0);
            Some(takes(near * near).min(way.max(0.0)))
        });
        let [far, walls, rest] = match near {
            Some(near) if play.muffle > 0.0 => [near, way - near, 0.0],
            Some(_) => [way, 0.0, 0.0],
            None if play.muffle > 0.0 => [0.0, way, 0.0],
            None => [0.0, 0.0, way],
        };
        let parts: Vec<_> = [
            ("its volume", own),
            ("the player's volume", player),
            ("its distance", far),
            ("the walls between", walls),
            ("the way here", rest),
        ]
        .into_iter()
        .filter(|part| part.1 >= 1.5)
        .map(|(name, taken)| {
            let take = if name.starts_with("the walls") {
                "take"
            } else {
                "takes"
            };
            format!("{name} {take} {taken:.0} dB")
        })
        .collect();
        Some(if parts.is_empty() {
            format!("its recording is {file:.1} LUFS, and nothing takes any of that")
        } else {
            format!("its recording is {file:.1} LUFS: {}", parts.join(", "))
        })
    }

    fn line(&self, out: &mut String, report: &Report, all: bool) -> fmt::Result {
        let whole = report.seconds;
        write!(out, "  {:>5.1}  {}", self.loudness, self.name)?;
        if self.kind == Kind::Play || self.plays.len() > 1 {
            write!(
                out,
                "{}",
                times(u32::try_from(self.plays.len()).unwrap_or(u32::MAX))
            )?;
        }
        match self.kind {
            Kind::Play if self.plays.len() == 1 => {
                write!(out, " at {:.2} s", self.plays[0].from)?;
            }
            Kind::Play if self.plays[self.plays.len() - 1].from - self.plays[0].from < 0.02 => {
                write!(out, " at once, at {:.2} s", self.plays[0].from)?;
            }
            Kind::Play => write!(
                out,
                " from {:.1} to {:.1} s",
                self.plays[0].from,
                self.plays.iter().map(|play| play.to).fold(0.0, f32::max)
            )?,
            Kind::Loop | Kind::Music if self.seconds > whole * 0.95 => {
                write!(out, " all the time")?;
            }
            Kind::Loop | Kind::Music => write!(out, " for {:.1} s", self.seconds)?,
            Kind::Echo => {}
        }
        write!(out, ", {}", between(self.side))?;
        // The place of a sound that was played often is told play by play.
        if let ([play], false) = (&self.plays[..], all) {
            if let Some(at) = &play.at {
                write!(out, " ({})", at.words())?;
            }
            out.push_str(&self.whose(play));
        }
        if self.kind != Kind::Echo {
            write!(out, ": {}", self.verdict())?;
        }
        let mut lines: Vec<_> = self
            .plays
            .iter()
            .filter_map(|play| play.line.as_deref())
            .collect();
        lines.sort_unstable();
        lines.dedup();
        if !lines.is_empty() {
            write!(out, "  [{}]", lines.join(", "))?;
        }
        writeln!(out)?;
        for fault in self
            .recording
            .iter()
            .flat_map(crate::recording::Recording::faults)
        {
            writeln!(out, "         {fault}")?;
        }
        for fault in self
            .join
            .into_iter()
            .flat_map(crate::recording::Join::faults)
        {
            writeln!(out, "         the recording {fault}")?;
        }
        if !all {
            // What came through badly is what somebody wants louder.
            let loudest = self
                .plays
                .iter()
                .max_by(|a, b| a.loudness.total_cmp(&b.loudness));
            if let Some(went) = loudest
                .filter(|_| self.through < 0.7 || report.alone.is_some())
                .and_then(|play| self.went(play, report.volumes))
            {
                writeln!(out, "         {went}")?;
            }
            return Ok(());
        }
        for play in &self.plays {
            write!(out, "         {:.2} s", play.from)?;
            out.push_str(&self.whose(play));
            if let Some(at) = &play.at {
                let [x, y, z] = at.place;
                write!(out, " {}, at ({x:.1}, {y:.1}", at.words())?;
                if at.ahead.is_some() {
                    write!(out, ", {z:.1}")?;
                }
                write!(out, ")")?;
            }
            write!(out, ", {:.1} LUFS {}", play.loudness, between(play.side))?;
            if play.muffle > 0.0 {
                write!(out, ", {:.0} % muffled", play.muffle * 100.0)?;
            }
            write!(
                out,
                ": {}",
                verdict(play.through, play.over, play.hidden_by.as_deref())
            )?;
            if let Some(went) = self.went(play, report.volumes) {
                write!(out, "; {went}")?;
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

/// How a sound came through, from the share of it that did, how far it stood over the
/// rest and what hid it.
fn verdict(through: f32, over: f32, hidden_by: Option<&str>) -> String {
    let share = through * 100.0;
    let Some(name) = hidden_by.filter(|_| through < 0.7) else {
        return if through < 0.35 && hidden_by.is_none() {
            "too quiet to hear in an ordinary room".to_owned()
        } else {
            "clear".to_owned()
        };
    };
    let how = if through >= 0.45 {
        "partly hidden"
    } else if through >= 0.15 {
        "mostly hidden"
    } else {
        "HIDDEN"
    };
    let mut told = format!("{how} by {name}, {share:.0} % comes through");
    if over < 0.0 {
        let _written = write!(told, ", {:.0} dB under it", -over);
    }
    told
}

/// Where between the ears, in words.
fn between(side: f32) -> &'static str {
    match side {
        ..-0.6 => "on the left",
        -0.6..-0.15 => "a little left",
        -0.15..0.15 => "in the middle",
        0.15..0.6 => "a little right",
        _ => "on the right",
    }
}

fn times(times: u32) -> String {
    if times == 1 {
        String::new()
    } else {
        format!(" x{times}")
    }
}

fn length(far: f32) -> String {
    if far >= 10.0 {
        format!("{far:.0}")
    } else {
        format!("{far:.1}")
    }
}

impl Where {
    /// Where it is for the listener, in words: `3.1 off, ahead to the right`.
    #[must_use]
    pub fn words(&self) -> String {
        let away = self.away();
        if away < 0.5 {
            return format!("{} off, at the listener", length(away));
        }
        let mut ways = Vec::new();
        // A share of the way that is small beside the rest is not worth a word.
        let counts = |part: f32| part.abs() > away * 0.3;
        if let Some(ahead) = self.ahead.filter(|&ahead| counts(ahead)) {
            ways.push(if ahead > 0.0 { "ahead" } else { "behind" });
        }
        if counts(self.up) {
            ways.push(if self.up > 0.0 { "above" } else { "below" });
        }
        if counts(self.right) {
            ways.push(if self.right > 0.0 {
                "to the right"
            } else {
                "to the left"
            });
        }
        format!("{} off, {}", length(away), ways.join(" "))
    }
}

/// The first few of some spans, in words.
fn moments(spans: &[Span]) -> String {
    let told: Vec<_> = spans
        .iter()
        .take(4)
        .map(|span| {
            if span.to - span.from < 0.15 {
                format!("at {:.2} s", span.from)
            } else {
                format!("from {:.1} to {:.1} s", span.from, span.to)
            }
        })
        .collect();
    let more = spans.len() - told.len();
    let rest = if more == 0 {
        String::new()
    } else {
        format!(" and {more} times more")
    };
    told.join(", ") + &rest
}
