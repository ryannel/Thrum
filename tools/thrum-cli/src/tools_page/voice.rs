//! What the running game says: its own `log!` lines, what it prints, and what the engine tells its maker.
//!
//! The terminal shows it as it comes, each place at most once a second. An agent and the tools page ask
//! for it later, by rule, entity or tick, so the newest lines are kept.

use std::{
    collections::VecDeque,
    io::{self, Write as _},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_link::{
    pulse::HANGS,
    said::{MARK, NOTICE, Quiet, Said},
};

/// The most `log!` lines that are kept, which is over a minute of one that speaks every tick.
const KEPT: usize = 6000;
/// The most lines of any other kind.
const FEW: usize = 200;
/// The rows of one place that an answer holds, when nobody asks for more.
const LAST: usize = 5;
/// The most places in one answer.
const PLACES: usize = 40;
/// How long printed text without a line end waits for the rest of its line, and how much of it does.
const WAITS: Duration = Duration::from_secs(1);
const LONGEST: usize = 4096;

pub(super) struct Voice {
    said: VecDeque<(u64, Said)>,
    printed: VecDeque<(u64, String)>,
    /// What the game printed of a line that has no end yet, and since when.
    unfinished: Option<(String, Instant)>,
    notices: VecDeque<(u64, String)>,
    faults: VecDeque<(u64, Value)>,
    next: u64,
    began: Instant,
    quiet: Quiet,
    /// Whether the terminal shows what the game says with `log!`.
    pub(super) shows: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            said: VecDeque::new(),
            printed: VecDeque::new(),
            unfinished: None,
            notices: VecDeque::new(),
            faults: VecDeque::new(),
            next: 0,
            began: Instant::now(),
            quiet: Quiet::default(),
            shows: false,
        }
    }
}

fn keep<T>(rows: &mut VecDeque<(u64, T)>, next: &mut u64, most: usize, row: T) {
    if rows.len() == most {
        rows.pop_front();
    }
    *next += 1;
    rows.push_back((*next, row));
}

/// Show a line to whoever sits at the terminal, who may have closed it.
fn show(line: &str) {
    let _shown = writeln!(io::stderr().lock(), "{line}");
}

/// What a line of the program's output says to its tool.
enum Marked {
    Said(Said),
    Notice(String),
}

/// What the program told its tool in this line, and what the game printed before that.
fn marked(line: &str) -> Option<(&str, Marked)> {
    let (at, _) = line.match_indices('\u{1}').next_back()?;
    let (printed, marked) = line.split_at(at);
    let said = marked.strip_prefix(MARK).map(|said| {
        let said = serde_json::from_str(said);
        said.map(Marked::Said)
    });
    let notice = marked.strip_prefix(NOTICE).map(|notice| {
        let notice = serde_json::from_str(notice);
        notice.map(Marked::Notice)
    });
    Some((printed, said.or(notice)?.ok()?))
}

impl Voice {
    /// Hear a line of the program's output, from its standard output or its standard error.
    ///
    /// A game that prints without a line end leaves its text in front of the next marked line.
    pub(super) fn line(&mut self, line: &str, output: bool) {
        if !output {
            self.print(line, false);
        } else if let Some((printed, marked)) = marked(line) {
            if !printed.is_empty() {
                let (text, _) = self
                    .unfinished
                    .get_or_insert_with(|| (String::new(), Instant::now()));
                text.push_str(printed);
                if text.len() > LONGEST {
                    self.finish();
                }
            }
            match marked {
                Marked::Said(said) => self.said(said),
                Marked::Notice(notice) => self.notice(notice),
            }
        } else if let Some((mut text, _)) = self.unfinished.take() {
            text.push_str(line);
            self.print(&text, true);
        } else {
            self.print(line, true);
        }
    }

    /// Take printed text for a whole line, although its end never came.
    fn finish(&mut self) {
        if let Some((text, _)) = self.unfinished.take() {
            self.print(&text, true);
        }
    }

    fn print(&mut self, line: &str, output: bool) {
        if !line.is_empty() || self.shows {
            if output && self.shows {
                let _shown = writeln!(io::stdout().lock(), "{line}");
            } else {
                show(line);
            }
            if !line.is_empty() {
                keep(&mut self.printed, &mut self.next, FEW, line.to_owned());
            }
        }
    }

    /// Tell the maker something, here and for whoever asks later.
    pub(super) fn notice(&mut self, notice: String) {
        show(&notice);
        keep(&mut self.notices, &mut self.next, FEW, notice);
    }

    pub(super) fn said(&mut self, said: Said) {
        if self.shows
            && let Some(line) = self.quiet.hear(&said, self.began.elapsed())
        {
            show(&line);
        }
        keep(&mut self.said, &mut self.next, KEPT, said);
    }

    /// Show what waited, although its place says nothing more.
    pub(super) fn show_waiting(&mut self) {
        let waited = |(_, since): &(_, Instant)| since.elapsed() > WAITS;
        if self.unfinished.as_ref().is_some_and(waited) {
            self.finish();
        }
        if self.shows {
            for line in self.quiet.due(self.began.elapsed()) {
                show(&line);
            }
        }
    }

    /// The game's own code failed, in the fields of every answer about it. A rule that hangs is told
    /// again when it is stopped, by when it has taken longer.
    pub(super) fn fault(&mut self, fault: Value) {
        let same = |told: &Value| {
            fault["error_code"] == HANGS
                && told["error_code"] == HANGS
                && told["fault"] == fault["fault"]
        };
        if self.faults.back().is_some_and(|(_, told)| same(told)) {
            self.faults.pop_back();
        }
        keep(&mut self.faults, &mut self.next, FEW, fault);
    }

    /// Answer `log`. Without a filter it holds what came after `heard`, which moves on, or, for `all`,
    /// everything that is kept.
    pub(super) fn answer(&mut self, asked: &Value, heard: &mut u64) -> Value {
        self.finish();
        let word = |name: &str| asked[name].as_str();
        let (rule, entity, text) = (word("rule"), word("entity"), word("text"));
        let tick = asked["tick"].as_u64();
        let filtered = rule.is_some() || entity.is_some() || text.is_some() || tick.is_some();
        let all = asked["all"] == true;
        let after = if filtered || all { 0 } else { *heard };
        let last = asked["last"]
            .as_u64()
            .and_then(|last| usize::try_from(last).ok())
            .unwrap_or(LAST);
        let mut places: Vec<(&Said, Vec<&Said>)> = Vec::new();
        for (_, said) in self.said.iter().filter(|(at, said)| {
            *at > after
                && rule.is_none_or(|rule| said.rule.as_deref().is_some_and(|it| it.contains(rule)))
                && entity.is_none_or(|entity| said.entity.as_deref() == Some(entity))
                && text.is_none_or(|text| said.text.contains(text))
                && tick.is_none_or(|tick| said.tick == Some(tick))
        }) {
            let same =
                |(first, _): &&mut (&Said, _)| (&first.at, &first.rule) == (&said.at, &said.rule);
            match places.iter_mut().find(same) {
                Some((_, rows)) => rows.push(said),
                None => places.push((said, vec![said])),
            }
        }
        let more_places = places.len().saturating_sub(PLACES);
        let said: Vec<_> = places
            .iter()
            .take(PLACES)
            .map(|place| place_of(place, last))
            .collect();
        let mut answer = json!({"said": said});
        if more_places > 0 {
            answer["more_places"] = more_places.into();
        }
        if !filtered {
            let since = |rows: &VecDeque<(u64, String)>| {
                let new = rows.iter().filter(|(at, _)| *at > after);
                new.map(|(_, line)| line.clone()).collect::<Vec<_>>()
            };
            let (printed, notices) = (since(&self.printed), since(&self.notices));
            if !printed.is_empty() {
                answer["printed"] = json!(printed);
                answer["hint"] = "A printed line has no tick, rule or entity, and a page prints nothing. `log!(entity, \"text {value}\")` says the same and has them.".into();
            }
            if !notices.is_empty() {
                answer["notices"] = json!(notices);
            }
            let faults: Vec<_> = self
                .faults
                .iter()
                .filter(|(at, _)| *at > after)
                .map(|(_, fault)| fault)
                .collect();
            if !faults.is_empty() {
                answer["faults"] = json!(faults);
            }
            if !all {
                *heard = self.next;
            }
        }
        answer
    }
}

/// Everything one line of the game's source said, with its newest rows.
fn place_of((first, rows): &(&Said, Vec<&Said>), last: usize) -> Value {
    let more: u64 = rows.iter().map(|said| u64::from(said.more)).sum();
    let spoken = rows.iter().filter(|said| said.more == 0);
    let mut place =
        json!({"at": first.at, "rule": first.rule, "times": spoken.count() as u64 + more});
    let ticks = || rows.iter().filter_map(|said| said.tick);
    if let (Some(from), Some(to)) = (ticks().min(), ticks().max()) {
        place["ticks"] = json!([from, to]);
    }
    let newest: Vec<_> = rows
        .iter()
        .skip(rows.len().saturating_sub(last))
        .map(|said| {
            let mut row = serde_json::Map::new();
            if let Some(tick) = said.tick {
                row.insert("tick".into(), tick.into());
            }
            if let Some(entity) = &said.entity {
                row.insert("entity".into(), entity.clone().into());
            }
            if said.more > 0 {
                row.insert("more".into(), said.more.into());
            } else {
                row.insert("text".into(), said.text.clone().into());
            }
            Value::Object(row)
        })
        .collect();
    place["last"] = newest.into();
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_grouped_by_place_and_found_by_rule_entity_and_tick() {
        let mut voice = Voice::default();
        for tick in 1..=90 {
            for entity in ["1", "c"] {
                voice.said(Said {
                    at: Some("src/rules.rs:9:5".into()),
                    tick: Some(tick),
                    rule: Some("marsh::rules::walk".into()),
                    entity: Some(entity.into()),
                    text: format!("at {tick}"),
                    more: 0,
                });
            }
        }
        voice.line("[src/rules.rs:12:5] speed = 3.0", false);
        let mut heard = 0;
        let all = voice.answer(&json!({}), &mut heard);
        assert_eq!(all["said"][0]["times"], 180);
        assert_eq!(all["said"][0]["ticks"], json!([1, 90]));
        assert_eq!(all["said"][0]["last"].as_array().unwrap().len(), LAST);
        assert_eq!(all["printed"], json!(["[src/rules.rs:12:5] speed = 3.0"]));
        assert_eq!(voice.answer(&json!({}), &mut heard), json!({"said": []}));
        let asked = json!({"rule": "walk", "entity": "c", "tick": 30});
        let one = voice.answer(&asked, &mut heard);
        assert_eq!(
            one["said"][0]["last"],
            json!([{"tick": 30, "entity": "c", "text": "at 30"}])
        );
    }

    #[test]
    fn what_is_printed_without_a_line_end_spoils_nothing_that_is_said() {
        let mut voice = Voice::default();
        for tick in 1..=3 {
            voice.line(&format!(".{MARK}{{\"tick\":{tick},\"text\":\"on\"}}"), true);
        }
        voice.line(&format!("a{NOTICE}\"it waits\""), true);
        voice.line("b", true);
        voice.line(&format!("c{MARK}{{\"text\":\"last\"}}"), true);
        // What only looks like a mark is printed as it is.
        voice.line("d\u{1}said nothing", false);
        let all = voice.answer(&json!({}), &mut 0);
        assert_eq!(all["said"][0]["times"], 4, "{all}");
        assert_eq!(all["printed"], json!(["...ab", "d\u{1}said nothing", "c"]));
        assert_eq!(all["notices"], json!(["it waits"]));
    }

    #[test]
    fn one_hang_is_told_once_however_long_it_takes() {
        let mut voice = Voice::default();
        let hang = |taking: &str, tick: u64| json!({"error": taking, "error_code": HANGS, "fault": {"rule": "walk", "tick": tick}});
        for (taking, tick) in [("1.0 s", 31), ("5.0 s", 31), ("1.0 s", 32)] {
            voice.fault(hang(taking, tick));
        }
        let all = voice.answer(&json!({}), &mut 0);
        assert_eq!(all["faults"], json!([hang("5.0 s", 31), hang("1.0 s", 32)]));
    }
}
