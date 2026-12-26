//! The part of the changes that reads and writes the maker's files, on a thread of its own: a file
//! takes longer than a game's turn on the link.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};

use super::{Change, Kept, Reading, TOLD, What, who};
use crate::{
    catalog, fs,
    refusal::{Refusal, document},
    tools_page::broker::Broker,
    written::{Sources, Spot, Thing},
};

/// Something to look up in the source, or to write there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Errand {
    /// What the source says of a value that has just been changed.
    Note(u64),
    List {
        client: String,
        id: u64,
    },
    Keep {
        client: String,
        id: u64,
        change: u64,
    },
    /// The source as it is now goes to the compiler.
    Building,
    /// What went to the compiler last is what runs.
    Running,
}

/// The game's source, as it is and as it was while this tool has run.
struct Desk {
    game: PathBuf,
    stamp: Vec<(PathBuf, Option<SystemTime>, u64)>,
    sources: Option<Sources>,
    /// Every edition of the source since this tool started. One that is the same in a file shares it.
    editions: Vec<BTreeMap<PathBuf, Arc<str>>>,
    /// The edition that was built last, and the one whose code runs.
    built: usize,
    runs: usize,
}

impl Desk {
    fn new(game: PathBuf) -> Self {
        Self {
            game,
            stamp: Vec::new(),
            sources: None,
            editions: Vec::new(),
            built: 0,
            runs: 0,
        }
    }

    /// Read what was saved since the last time.
    fn look(&mut self) -> Result<&Sources, String> {
        let files = catalog::files(&self.game.join("src")).map_err(|why| why.to_string())?;
        let stamp: Vec<_> = files
            .into_iter()
            .map(|path| {
                let meta = fs::metadata(&path).ok();
                let (written, long) =
                    meta.map_or((None, 0), |meta| (meta.modified().ok(), meta.len()));
                (path, written, long)
            })
            .collect();
        if self.sources.is_none() || stamp != self.stamp {
            // What was parsed before goes with its places, which would pile up otherwise.
            self.sources = None;
            proc_macro2::extra::invalidate_current_thread_spans();
            let sources = Sources::read(&self.game).map_err(|why| why.to_string())?;
            let last = self.editions.last();
            let shared = |(path, text): (&Path, &str)| {
                let before = last
                    .and_then(|last| last.get(path))
                    .filter(|before| ***before == *text);
                (
                    path.to_owned(),
                    before.map_or_else(|| text.into(), Arc::clone),
                )
            };
            let mut now: BTreeMap<_, Arc<str>> = sources.texts().map(shared).collect();
            if let Some(broken) = &sources.broken
                && let Some(before) = last.and_then(|last| last.get(broken))
            {
                now.insert(broken.clone(), Arc::clone(before));
            }
            if last != Some(&now) {
                self.editions.push(now);
            }
            (self.sources, self.stamp) = (Some(sources), stamp);
        }
        Ok(self.sources.as_ref().expect("read above"))
    }

    /// The line that the code of a running game has, as it is in the source now. One that was made by
    /// earlier code is followed from every edition that code can have been.
    fn line(&self, file: &str, line: usize, earlier: bool) -> Option<usize> {
        let of = |edition: &BTreeMap<PathBuf, Arc<str>>| {
            let known = edition
                .iter()
                .find(|(path, _)| Path::new(file).ends_with(path));
            known.map(|(_, text)| Arc::clone(text))
        };
        let texts: Vec<_> = self.editions.iter().map(of).collect();
        // One save after another, since each of them changed less than all of them together.
        let now = |from: usize| {
            texts[from..]
                .windows(2)
                .try_fold(line, |line, pair| match pair {
                    [Some(then), Some(now)] if Arc::ptr_eq(then, now) => Some(line),
                    [Some(then), Some(now)] => moved(then, now, line),
                    _ => None,
                })
        };
        let from = if earlier { 0 } else { self.runs };
        let known = |at: &usize| texts.get(*at).is_some_and(Option::is_some);
        let mut there = (from..=self.runs).filter(known).map(now);
        let first = there.next()??;
        there.all(|other| other == Some(first)).then_some(first)
    }
}

/// Where a line of one edition of a file is in the next, unless it was rewritten.
fn moved(then: &str, now: &str, line: usize) -> Option<usize> {
    let (then, now): (Vec<_>, Vec<_>) = (then.lines().collect(), now.lines().collect());
    let same = |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| {
        pairs.take_while(|(one, other)| one == other).count()
    };
    let before = same(&mut then.iter().zip(&now));
    if line <= before {
        return Some(line);
    }
    let after = same(&mut then.iter().rev().zip(now.iter().rev()));
    let after = after.min(then.len().min(now.len()) - before);
    if line > then.len() - after {
        return Some(line + now.len() - then.len());
    }
    // It is among those that changed. It may have moved as it is, or have another number now.
    let text = *then.get(line.checked_sub(1)?)?;
    let [then_there, now_there] = [
        &then[before..then.len() - after],
        &now[before..now.len() - after],
    ];
    let only = |like: &dyn Fn(&str) -> bool| {
        let mut there = now_there.iter().enumerate().filter(|(_, line)| like(line));
        let (at, _) = there.next()?;
        let alone =
            there.next().is_none() && then_there.iter().filter(|line| like(line)).count() == 1;
        alone.then_some(before + at + 1)
    };
    let wordy = without_numbers(text);
    only(&|line| line == text)
        .or_else(|| only(&|line| without_numbers(line) == wordy))
        .or_else(|| (then.len() == now.len()).then_some(line))
}

/// A line with every number the same.
fn without_numbers(line: &str) -> String {
    let mut out = String::new();
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        let digit = |letter: &char| letter.is_ascii_digit();
        let inside = out.ends_with('0');
        match letter {
            '0'..='9' | '_' if inside => {}
            '0'..='9' => out.push('0'),
            '.' if inside && letters.peek().is_some_and(digit) => {}
            _ => out.push(letter),
        }
    }
    out
}

/// Do what the broker's clients ask of the source, until the tool stops.
pub(in crate::tools_page) fn keep_on(broker: &Mutex<Broker>, told: &Condvar, stop: &AtomicBool) {
    let mut desk = None;
    while !stop.load(Ordering::Relaxed) {
        let errand = {
            let broker = broker.lock().expect("tools broker");
            let idle = |broker: &mut Broker| broker.changes.errands.is_empty();
            let (mut broker, _) = told
                .wait_timeout_while(broker, Duration::from_millis(100), idle)
                .expect("tools broker");
            let game = &broker.changes.game;
            if desk.as_ref().map(|desk: &Desk| &desk.game) != game.as_ref() {
                desk = game.clone().map(Desk::new);
            }
            let Some(errand) = broker.changes.errands.pop_front() else {
                // Every save is looked at, so that a line can be followed from any code that has run.
                drop(broker);
                if let Some(desk) = &mut desk {
                    drop(desk.look());
                }
                continue;
            };
            errand
        };
        run(errand, broker, desk.as_mut());
        told.notify_all();
    }
}

fn run(errand: Errand, broker: &Mutex<Broker>, mut desk: Option<&mut Desk>) {
    let lock = || broker.lock().expect("tools broker");
    let find = |id: u64| {
        lock()
            .changes
            .stand
            .iter()
            .find(|change| change.id == id)
            .cloned()
    };
    let spot = |desk: &mut Option<&mut Desk>, change: &Change| match desk {
        Some(desk) => locate(desk, change),
        None => Err("this game runs from a copy of your source, or plays a recording".into()),
    };
    match errand {
        Errand::Building | Errand::Running => {
            if let Some(desk) = desk {
                drop(desk.look());
                if errand == Errand::Running {
                    desk.runs = desk.built;
                } else {
                    desk.built = desk.editions.len().saturating_sub(1);
                }
            }
        }
        Errand::Note(id) => {
            let Some(change) = find(id) else { return };
            let said = spot(&mut desk, &change).ok().map(Arc::new);
            note(&mut lock().changes.stand, &change.what, said);
        }
        Errand::List { client, id } => {
            let (stand, kept, unlisted) = {
                let changes = &lock().changes;
                (
                    changes.stand.clone(),
                    changes.kept.clone(),
                    changes.unlisted(),
                )
            };
            let rows: Vec<_> = stand
                .iter()
                .map(|change| {
                    // A place that does not take this value says so before anybody presses Keep.
                    let source = spot(&mut desk, change).and_then(|spot| {
                        let written = spot.write(&change.last().to);
                        written
                            .map_err(|why| format!("{}: {why}", spot.at()))
                            .map(|_| spot)
                    });
                    change.told(&client, Some(&source))
                })
                .collect();
            let kept: Vec<_> = kept
                .iter()
                .map(|kept| {
                    json!({"name": kept.what.name(), "by": who(&kept.by, &client), "from": kept.from, "to": kept.to, "at": kept.at})
                })
                .collect();
            let mut list = json!({"changes": rows, "kept": kept});
            if let Some(unlisted) = unlisted {
                list["unlisted"] = unlisted.into();
            }
            lock().reply(&client, id, &json!({"result": list}));
        }
        Errand::Keep { client, id, change } => {
            let Some(asked) = find(change) else {
                let why = lock().changes.gone(change);
                let refused = Refusal::new("changed-since", why);
                lock().reply(&client, id, &document(&refused));
                return;
            };
            let kept = spot(&mut desk, &asked).map_err(|why| {
                Refusal::new(
                    "cannot-keep",
                    format!("{} cannot be kept: {why}", asked.what.name()),
                )
            });
            // What the source says nothing of yet may be said by what is written for this one: the sun's
            // height is written with its bearing. That is nobody's edit to be warned of.
            let mut unsaid = lock().changes.stand.clone();
            unsaid.retain(|other| {
                other.id != change && spot(&mut desk, other).is_ok_and(|spot| spot.says.is_empty())
            });
            let kept = kept.and_then(|spot| write(&asked, &spot, broker, desk.as_deref()));
            if kept.is_ok() {
                for other in unsaid {
                    let said = spot(&mut desk, &other).ok().map(Arc::new);
                    note(&mut lock().changes.stand, &other.what, said);
                }
            }
            let mut broker = lock();
            match kept {
                Ok(kept) => {
                    let answer = json!({"kept": asked.what.name(), "at": kept.at, "from": kept.from, "to": kept.to});
                    let mut event = asked.what.json();
                    event["kept"] = answer.clone();
                    broker.changed(&client, event);
                    if let What::Scene { .. } = asked.what {
                        let mut request = asked.what.set(&asked.last().to);
                        // The source has it now, so the scene has it from there.
                        request["hold"] = false.into();
                        broker.ask(request, Reading::Nothing);
                    }
                    broker.reply(&client, id, &json!({"result": answer}));
                }
                Err(refused) => broker.reply(&client, id, &document(&refused)),
            }
        }
    }
}

/// Remember what the source says of a value. Another step of it may have come meanwhile.
fn note(stand: &mut [Change], what: &What, said: Option<Arc<Spot>>) {
    if let Some(same) = stand.iter_mut().find(|other| other.what == *what) {
        same.said = said;
    }
}

/// Write a change into the source, unless it says something that whoever keeps it should know first.
fn write(
    change: &Change,
    spot: &Spot,
    broker: &Mutex<Broker>,
    desk: Option<&Desk>,
) -> Result<Kept, Refusal> {
    let name = change.what.name();
    let cannot = |why: String| Refusal::new("cannot-keep", format!("{name} cannot be kept: {why}"));
    let to = &change.last().to;
    let new = spot
        .write(to)
        .map_err(|why| cannot(format!("{}: {why}", spot.at())))?;
    let edited = change
        .said
        .as_ref()
        .filter(|said| said.says != spot.says)
        .map(|said| {
            format!(
                "{} says {} now, and said {} when {name} was changed",
                spot.at(),
                said_of(&spot.says),
                said_of(&said.says)
            )
        });
    let warning: Vec<_> = edited.into_iter().chain(spot.also.clone()).collect();
    let warning = (!warning.is_empty()).then(|| warning.join(", and "));
    if let Some(warning) = warning.filter(|warning| change.warned.as_ref() != Some(warning)) {
        let mut broker = broker.lock().expect("tools broker");
        if let Some(stands) = broker
            .changes
            .stand
            .iter_mut()
            .find(|other| other.id == change.id)
        {
            stands.warned = Some(warning.clone());
        }
        return Err(Refusal::new(
            "keep-again",
            format!("{warning}. Keep it once more to write {} there", new.trim()),
        ));
    }
    let sources = desk.and_then(|desk| desk.sources.as_ref());
    let sources = sources.ok_or_else(|| cannot("its source is not here".into()))?;
    sources
        .put(spot, &new)
        .map_err(|why| cannot(why.to_string()))?;
    let kept = Kept {
        what: change.what.clone(),
        by: change.last().by.clone(),
        from: said_of(&spot.says).into(),
        to: new.trim().into(),
        at: spot.at(),
    };
    let mut broker = broker.lock().expect("tools broker");
    let changes = &mut broker.changes;
    // Whoever changed it while it was written has a change of his own now, from here.
    if let Some(at) = changes
        .stand
        .iter()
        .position(|other| other.what == change.what)
    {
        if changes.stand[at].id == change.id {
            changes.stand.remove(at);
        } else {
            let stands = &mut changes.stand[at];
            stands.steps.retain(|step| step.by != change.last().by);
            stands.said = None;
            if stands.steps.is_empty() {
                changes.stand.remove(at);
            }
        }
    }
    if changes.kept.len() == TOLD {
        changes.kept.pop_front();
    }
    changes.kept.push_back(kept.clone());
    Ok(kept)
}

fn said_of(says: &str) -> &str {
    if says.is_empty() { "nothing" } else { says }
}

/// Where the source says what a change is about.
fn locate(desk: &mut Desk, change: &Change) -> Result<Spot, String> {
    desk.look()?;
    let made = |told: &Value| -> Result<Option<(String, usize)>, String> {
        let (Some(file), Some(line)) = (told["file"].as_str(), told["line"].as_u64()) else {
            return Ok(None);
        };
        let line = usize::try_from(line).unwrap_or(usize::MAX);
        let now = desk.line(file, line, told["before_reload"] == true);
        let now = now.ok_or_else(|| {
            format!("{file} was edited round line {line}, which made it, so its line is not known any more")
        })?;
        Ok(Some((file.to_owned(), now)))
    };
    let sources = desk.sources.as_ref().ok_or("its source is not here")?;
    if let Some(broken) = &sources.broken {
        let broken = broken.display();
        return Err(format!(
            "{broken} does not read as Rust just now. Finish that edit first"
        ));
    }
    match &change.what {
        What::Setting(key) => sources.setting(key, &change.held),
        What::Scene { key, .. } => {
            let group = key.split('.').next().unwrap_or_default();
            sources.scene(key, made(&change.made[group])?, &change.held)
        }
        What::Component { name, field, .. } => {
            let count = |name: &str| change.made[name].as_u64().unwrap_or(1);
            let thing = Thing {
                made: made(&change.made["made"])?,
                of_line: count("of_line"),
                prefab: change.made["prefab"].as_str().map(str::to_owned),
                of_prefab: count("of_prefab"),
            };
            sources.component(
                &thing,
                name.rsplit("::").next().unwrap_or(name),
                field,
                &change.held,
            )
        }
        What::Resource { name, field } => sources.resource(
            name.rsplit("::").next().unwrap_or(name),
            field,
            &change.held,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn a_line_is_followed_through_what_was_put_in_and_taken_out() {
        let then = "a\nb\nc\nd\ne";
        assert_eq!(
            moved(then, "a\nb\nC\nd\ne", 3),
            Some(3),
            "a number in it was kept"
        );
        assert_eq!(moved(then, "a\nnew\nb\nc\nd\ne", 4), Some(5));
        assert_eq!(moved(then, "a\nnew\nb\nc\nd\ne", 1), Some(1));
        assert_eq!(moved(then, "a\nd\ne", 4), Some(2));
        assert_eq!(moved(then, "a\nd\ne", 2), None, "it is gone");
        assert_eq!(
            moved("a\na\na", "a\na\na\na", 3),
            Some(3),
            "it may be either"
        );
        assert_eq!(
            moved("a\nb(8)\nc", "a\nnew\nb(9.5)\nc", 2),
            Some(3),
            "another number and another line"
        );
        assert_eq!(
            moved("b(8)\nb(9)", "b(9)\nb(8)", 1),
            Some(2),
            "they changed places"
        );
    }
}
