//! What a search found, as a person reads it.

use std::{fmt::Write as _, path::Path};

use thrum_playtest::explore::{Explored, Fault, Finding, Goal, Level, Milestone, Since, Temper};

/// The game's words that are told. The rest are in the report's file.
const WORDS: usize = 16;
/// Places where a player falls out of one level that are told in full. An open edge has a dozen.
const FALLS: usize = 3;
/// Opens the word that says whether an end was reached. The report begins with those.
const GOAL: &str = "goal ";

/// A whole number with its thousands apart.
fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut told = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            told.push(',');
        }
        told.push(digit);
    }
    told
}

fn place(at: [f32; 3], deep: bool) -> String {
    let short = |axis: f32| {
        let near = (axis * 10.0).round() / 10.0;
        if near == 0.0 {
            "0".to_owned()
        } else {
            near.to_string()
        }
    };
    let [x, y, z] = at.map(short);
    if deep {
        format!("({x}, {y}, {z})")
    } else {
        format!("({x}, {y})")
    }
}

/// How many attempts something took.
fn attempts(milestone: &Milestone) -> String {
    match milestone.attempts {
        Some(attempts) => format!(" (attempt {})", count(attempts)),
        None => " (by the way of the earlier search)".into(),
    }
}

struct Page<'a> {
    text: String,
    directory: &'a Path,
    /// Whether places have three numbers.
    deep: bool,
    /// Whether there is more than one level.
    several: bool,
}

/// The report in full, with the commands that open what it found.
pub(super) fn report(explored: &Explored, directory: &Path, seconds: f64) -> String {
    let mut page = Page {
        text: String::new(),
        directory,
        deep: explored.levels.iter().any(|level| level.ground.is_some()),
        several: explored.levels.len() > 1,
    };
    page.head(explored, seconds);
    page.goals(&explored.goals);
    page.findings(explored);
    if let Some(since) = &explored.since {
        page.since(since, explored.cut_short);
    }
    if let Some(why) = &explored.uncompared {
        page.line(format_args!("\n{why}"));
    }
    page.milestones(&explored.milestones);
    page.levels(explored);
    page.text
}

impl Page<'_> {
    fn line(&mut self, line: impl std::fmt::Display) {
        let _ = writeln!(self.text, "{line}");
    }

    fn head(&mut self, explored: &Explored, seconds: f64) {
        self.line(format_args!(
            "{}  {} ticks in {seconds:.1} s, {} attempts, seed {}, version {}",
            explored.game,
            count(explored.ticks),
            count(explored.attempts),
            explored.seed,
            explored.version,
        ));
        let player = explored.player.as_deref();
        self.line(format_args!(
            "It worked {} and watched {}",
            if explored.controls.is_empty() {
                "nothing, because the game declares no action".to_owned()
            } else {
                explored.controls.join(", ")
            },
            player.unwrap_or("no player, because nothing the controls move has a place"),
        ));
        if let [first, .., last] = explored.worlds[..] {
            self.line(format_args!(
                "World {first} breaks at one tick of nearly every play, so this is of world {last}"
            ));
        }
        if explored.gave_up {
            self.line(
                "The game ended the program again and again, so the search stopped early. Mend that first",
            );
        }
        if explored.cut_short {
            self.line("The clock stopped it. This report will not repeat; ask for fewer --ticks");
        } else if explored.dry {
            self.line("It stopped early, because nothing new came of trying more");
        }
    }

    /// Whether anybody got to each end that was named, which is the first thing to know of one.
    fn goals(&mut self, goals: &[Goal]) {
        for (index, goal) in goals.iter().enumerate() {
            let gap = if index == 0 { "\n" } else { "" };
            let name = &goal.name;
            let Some(reached) = &goal.reached else {
                let instead = goal.instead.as_ref();
                let instead = instead.map_or_else(String::new, |instead| format!(". {instead}"));
                self.line(format_args!("{gap}goal {name}: never reached{instead}"));
                continue;
            };
            if reached.attempts == Some(0) {
                self.line(format_args!("{gap}goal {name}: holds from the start"));
                continue;
            }
            self.line(format_args!(
                "{gap}goal {name}: reached at tick {}{}",
                reached.tick,
                attempts(reached)
            ));
            self.open(reached.recording.as_deref(), reached.tick);
        }
    }

    fn open(&mut self, recording: Option<&Path>, tick: u64) {
        if let Some(file) = recording {
            let file = file.strip_prefix(self.directory).unwrap_or(file);
            self.line(format_args!(
                "     thrum trace \"{}\" --tick {tick}",
                file.display()
            ));
        }
    }

    fn findings(&mut self, explored: &Explored) {
        let numbered = explored.findings.iter().enumerate();
        let (ends, wrong): (Vec<_>, Vec<_>) =
            numbered.partition(|(_, finding)| finding.fault == Fault::Ends);
        if wrong.is_empty() {
            self.line("\nNothing broke, and the player was never stuck or out of the level");
        } else {
            self.line(format_args!("\nLooks wrong ({})", wrong.len()));
        }
        for alike in wrong.chunk_by(|(_, a), (_, b)| a.fault == b.fault) {
            self.alike(alike);
        }
        // Most games mean to end somewhere. Whether this is there, their maker knows.
        if !ends.is_empty() {
            self.line("\nWhere the game stops");
        }
        for (index, finding) in ends {
            self.finding(index + 1, finding);
        }
    }

    /// Findings of one kind. A level with an open edge lets a player fall at dozens of places, of which
    /// the first few say what is wrong.
    fn alike(&mut self, findings: &[(usize, &Finding)]) {
        let falls = matches!(findings[0].1.fault, Fault::FellOut | Fault::LeftLevel);
        let mut told = [0; 2];
        let mut more = Vec::new();
        for (index, finding) in findings {
            let told = &mut told[usize::from(finding.new)];
            *told += 1;
            if !falls || *told <= FALLS {
                self.finding(index + 1, finding);
            } else if let Some(at) = finding.at {
                let new = if finding.new { "new, " } else { "" };
                let (at, of) = (place(at, self.deep), self.of(&finding.level));
                more.push(format!("{} {new}{at}{of}", index + 1));
            }
        }
        if !more.is_empty() {
            self.line(format_args!(
                "     and at {} more places, whose plays the report's file names: {}",
                more.len(),
                more.join("; ")
            ));
        }
    }

    fn finding(&mut self, number: usize, finding: &Finding) {
        let mut what = finding.what.clone();
        match finding.fault {
            Fault::Infinite => what += " is at no place a number can say",
            Fault::FellOut => what += " falls and nothing stops it",
            Fault::LeftLevel => what += " is over the edge of the level and does not fall",
            _ => {}
        }
        let new = if finding.new { "new, " } else { "" };
        self.line(format_args!(
            "{number:>3}  {new}{}: {what}",
            finding.fault.words()
        ));
        let mut also = Vec::new();
        if let Some(line) = &finding.line {
            also.push(line.clone());
        }
        if let Some(at) = finding.at {
            also.push(format!(
                "at {}{}",
                place(at, self.deep),
                self.of(&finding.level)
            ));
        }
        also.push(format!("tick {}", finding.tick));
        if !matches!(
            finding.fault,
            Fault::ShutIn | Fault::Ends | Fault::Slow | Fault::Differs
        ) {
            also.push(if finding.times == 1 {
                "once".into()
            } else {
                format!("{} times", count(finding.times))
            });
        }
        also.push(match finding.by {
            Temper::Careful => "a careful player gets here".to_owned(),
            Temper::Reckless => "only a reckless player did".to_owned(),
        });
        if finding.recording.is_none() {
            also.push(format!("in the world of --seed {}", finding.seed));
        }
        self.line(format_args!("     {}", also.join(", ")));
        if let Some(problem) = &finding.problem {
            self.line(format_args!("     {problem}"));
        }
        self.open(finding.recording.as_deref(), finding.tick);
    }

    /// Which level, where there are several.
    fn of(&self, level: &str) -> String {
        if self.several && !level.is_empty() {
            format!(" of the level {level}")
        } else {
            String::new()
        }
    }

    fn since(&mut self, since: &Since, cut_short: bool) {
        self.line(format_args!("\nSince the version {}", since.version));
        if let Some(why) = &since.only_findings {
            self.line(format_args!(
                "  Only what is wrong is compared, not how far the player got: {why}"
            ));
        }
        // Where the old way still goes where it did, chance alone may have kept this search away.
        let how = |parts: bool| if parts { "lost" } else { "not found again" };
        for lost in &since.lost {
            self.line(format_args!(
                "  {}: {} places near {}{}, which the player got to at tick {}",
                how(lost.parts.is_some()),
                lost.places,
                place(lost.at, self.deep),
                self.of(&lost.level),
                lost.tick,
            ));
            self.old_way(lost.parts, lost.recording.as_deref(), lost.tick);
        }
        for gone in &since.gone {
            self.line(format_args!(
                "  {}: {} = {}, reached at tick {}",
                how(gone.parts.is_some()),
                gone.word,
                gone.value,
                gone.tick
            ));
            self.old_way(gone.parts, gone.recording.as_deref(), gone.tick);
        }
        if cut_short && !since.is_whole() && since.only_findings.is_none() {
            self.line(
                "  The clock stopped this search, so what it did not find again may still be there",
            );
        }
        let mut words: Vec<(&str, Vec<&str>)> = Vec::new();
        for come in &since.come {
            match words.iter_mut().find(|(word, _)| *word == come.word) {
                Some((_, values)) => values.push(&come.value),
                None => words.push((&come.word, vec![&come.value])),
            }
        }
        for (word, values) in words {
            let more = match values.len() {
                1 => String::new(),
                count => format!(", and {} more", count - 1),
            };
            self.line(format_args!("  new: {word} = {}{more}", values[0]));
        }
        for mended in &since.mended {
            self.line(format_args!("  no longer found: {mended}"));
        }
        if since.is_whole() {
            self.line("  Everything the player got to before, it still gets to");
        }
    }

    fn old_way(&mut self, parts: Option<([f32; 3], u64)>, recording: Option<&Path>, tick: u64) {
        if let Some((at, tick)) = parts {
            self.line(format_args!(
                "     The way there goes otherwise from tick {tick}, at {}",
                place(at, self.deep)
            ));
        }
        self.open(recording, parts.map_or(tick, |(_, tick)| tick));
    }

    fn milestones(&mut self, milestones: &[Milestone]) {
        let milestones = milestones.iter().filter(|m| !m.word.starts_with(GOAL));
        let milestones: Vec<_> = milestones.collect();
        if milestones.is_empty() {
            self.line(
                "\nNothing the game keeps ever changed, so there is nothing to call progress",
            );
            return;
        }
        self.line("\nHow far it got, in the game's own words");
        let mut words: Vec<(&str, Vec<&Milestone>)> = Vec::new();
        for milestone in milestones {
            match words.iter_mut().find(|(word, _)| *word == milestone.word) {
                Some((_, values)) => values.push(milestone),
                None => words.push((&milestone.word, vec![milestone])),
            }
        }
        let own = |word: &str| !word.starts_with("count of ") && !word.contains(" is ");
        // What a scene sets as it begins is no progress until it is something else.
        let blank =
            |value: &&Milestone| matches!(value.value.as_str(), "0" | "false" | "none" | "0 long");
        words.sort_by_key(|(word, values)| {
            let goal = values.iter().any(|value| value.goal);
            (
                !goal,
                values.len() == 1 && values.iter().all(blank),
                !matches!(*word, "scene" | "phase" | "level"),
                !own(word),
            )
        });
        let more = words.len().saturating_sub(WORDS);
        for (word, values) in words.iter().take(WORDS) {
            let told = |value: &Milestone| format!("{} at tick {}", value.value, value.tick);
            let (first, last) = (values[0], values[values.len() - 1]);
            let mut line = format!("  {word}: {}", told(first));
            if values.len() > 2 {
                let _ = write!(line, ", {} more", values.len() - 2);
            }
            if values.len() > 1 {
                let _ = write!(line, ", {}", told(last));
            }
            line.push_str(&attempts(last));
            if last.goal || first.goal {
                line.push_str(", a goal");
            }
            if !last.careful && last.attempts.is_some() {
                line.push_str(", only a reckless player");
            }
            self.line(line);
            for value in values
                .iter()
                .filter(|value| value.goal || value.tick == last.tick)
            {
                self.open(value.recording.as_deref(), value.tick);
            }
        }
        if more > 0 {
            self.line(format_args!(
                "  and {more} more words, in the report's file"
            ));
        }
    }

    fn levels(&mut self, explored: &Explored) {
        self.line("\nWhere the player gets to");
        for level in &explored.levels {
            self.level(level, explored.cell);
        }
    }

    fn level(&mut self, level: &Level, cell: f32) {
        let name = if level.name.is_empty() {
            String::new()
        } else {
            format!("The level {}: ", level.name)
        };
        let stood = match level.standing {
            Some([0, 0]) | None => format!("{} places", level.places.len()),
            Some([stood, all]) => format!(
                "{} of the {} places it would stand in",
                count(stood as u64),
                count(all as u64)
            ),
        };
        self.line(format_args!("  {name}{stood}, each {cell:.1} wide"));
        if let Some(map) = &level.map {
            let map = map.strip_prefix(self.directory).unwrap_or(map);
            let outside = match super::map::outside(level) {
                0 => String::new(),
                places => format!(". {places} places lie beyond its edges"),
            };
            self.line(format_args!("     Map: {}{outside}", map.display()));
        }
        for never in &level.never {
            let holds = if never.holds.is_empty() {
                String::new()
            } else {
                format!(", where {} is", never.holds.join(" and "))
            };
            let [across, up] = never.off;
            let how = if up > 0.0 { "up" } else { "down" };
            self.line(format_args!(
                "     never: {} places near {}{holds}. The nearest it stood is {}, {across:.1} across and {:.1} {how} from there",
                never.places,
                place(never.at, self.deep),
                place(never.nearest, self.deep),
                up.abs(),
            ));
        }
        if level.more > 0 {
            self.line(format_args!(
                "     never: {} more parts, far off or high over anywhere it stood",
                level.more
            ));
        }
        for back in &level.back {
            self.line(format_args!(
                "     put back: {} times from near {}",
                count(back.times),
                place(back.at, self.deep)
            ));
        }
    }
}
