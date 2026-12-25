//! `PLAYTEST` entries contributed to the tool's command table.

use std::{path::Path, process::ExitCode, time::Instant};

use serde_json::{Map, Value, json};
use thrum_playtest::protocol::SHORTEST_WAIT;

use super::{
    explore, found,
    run::{self, Found, Request},
    told, watch,
};
use crate::{
    ProcessEnvironment, Result,
    command_table::{CliContext, CliEntry, CommandEntry, FORMAT, Flag, McpContext, McpEntry},
    mcp::{
        arguments,
        schemas::{text, whole},
    },
};

const FLAGS: &[Flag] = &[
    Flag::taking(
        "--seeds",
        "<count>|<first>..<last>",
        "How many seeds to play, from 0, or which (default 1000)",
    ),
    Flag::taking(
        "--set",
        "<key>=<value>",
        "A setting of the game for every play. Repeatable",
    ),
    Flag::taking(
        "--compare",
        "<key>=<value>[,<value>...]",
        "Values of a setting to compare, seed by seed. One value is compared with the game's own. Repeatable",
    ),
    Flag::taking("--jobs", "<count>", "Plays at once (default: every core)"),
    Flag::taking(
        "--stuck-after",
        "<seconds>",
        "Stop a play whose tick takes this long, 1 or more (default 10)",
    ),
    Flag::taking(
        "--watch",
        "<seed>",
        "Play this one seed and keep it as a take under each variant, to watch side by side",
    ),
    Flag::taking(
        "--from",
        "<tick>",
        "With --watch, where to start (default: four seconds around the end of the shorter play)",
    ),
    Flag::new(
        "--explore",
        "Search the game with a player that needs no scenario, and say what is wrong and how far it gets",
    ),
    Flag::taking(
        "--seed",
        "<seed>",
        "With --explore, the seed of the world and of the search (default 0)",
    ),
    Flag::taking(
        "--ticks",
        "<count>",
        "With --explore, how many ticks to play in all (default 3000000)",
    ),
    Flag::taking(
        "--goal",
        "<word>[=<value>]",
        "With --explore, what counts as the game's end, such as phase=Cleared",
    ),
    FORMAT,
];

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "scenario": text("The scenario to play. Leave it out to play the only one, or to list them."),
            "seeds": whole("How many seeds to play. Default 1000.", 1, Some(1_000_000)),
            "first_seed": whole("The first seed, or the one to explore. Default 0.", 0, None),
            "settings": {"type": "object", "additionalProperties": true,
                "description": "Settings of the game for every play, by the keys in `catalog`."},
            "compare": {"type": "object", "additionalProperties": true,
                "description": "Setting keys, each with the values to compare, such as {\"feel.jump_speed\": [14, 18]}. One value is compared with the game's own."},
            "explore": {"type": "boolean",
                "description": "Search the game with no scenario: what breaks, where a player is stuck, falls out or never gets, and what an edit changed."},
            "ticks": whole("With explore, ticks in all. Default 3000000.", 10_000, Some(1_000_000_000)),
            "goal": text("With explore, the game's end, such as `phase=Cleared` or `Run.key`."),
            "jobs": whole("Plays at once. Default: every core.", 1, Some(512)),
            "watch": whole("Play this one seed and keep four seconds as a take under each variant, for `takes`.", 0, None),
            "watch_from": whole("With watch, the tick to start from. Default: around the end of the shorter play.", 1, None),
            "stuck_after": {"type": "number", "minimum": SHORTEST_WAIT.as_secs_f64(), "maximum": 3600,
                "description": "Seconds a tick may take before its play is stopped. Default 10."},
        },
        "additionalProperties": false
    })
}

pub(crate) fn entries() -> Vec<CommandEntry> {
    vec![CommandEntry::both(
        "playtest",
        CliEntry::new(
            "Play a scenario over many seeds with no window, and say what happened.",
            FLAGS,
            &[
                "thrum playtest [<scenario>] [--seeds <count>|<first>..<last>] [--set <key>=<value>]...",
                "    [--compare <key>=<value>[,<value>...]]... [--jobs <count>] [--stuck-after <seconds>] [--message-format text|json]",
                "thrum playtest --explore [<scenario>] [--seed <seed>] [--ticks <count>] [--goal <word>[=<value>]] [--set <key>=<value>]... [--jobs <count>]",
                "thrum playtest [<scenario>] --watch <seed> [--from <tick>] [--set <key>=<value>]... [--compare <key>=<value>[,<value>...]]...",
            ],
            run_cli,
        ),
        tool(),
    )]
}

fn tool() -> McpEntry {
    McpEntry::new(
        "Play a scenario over many seeds with no window. Gives each number's spread, which setting is better and how surely, every way a play broke, and recordings for `trace_input`. With `explore`, a player that needs no scenario searches the game for what is wrong.",
        schema(),
        run_mcp,
    )
}

/// Do what was asked. Returns the answer as a document and as a person reads it.
fn answer(
    directory: &Path,
    environment: &ProcessEnvironment,
    given: &Value,
    json: bool,
    told: &dyn Fn(&str),
) -> Result<(Value, String)> {
    crate::metadata::game_folder(directory)?;
    let request = Request::read(given)?;
    if let Some(search) = explore::Search::read(given)? {
        let started = Instant::now();
        let explored = explore::search(directory, environment, &request, &search, json, told)?;
        let took = started.elapsed().as_secs_f64();
        let mut document = explore::document(&explored, directory)?;
        document["seconds"] = took.into();
        shorten(&mut document);
        return Ok((document, found::report(&explored, directory, took)));
    }
    let found = run::prepare(
        directory,
        environment,
        &request,
        json,
        told,
        |ready| {
            if let Some(seed) = request.watch {
                return Ok(Found::Watched(watch::moments(&ready, &request, seed)?));
            }
            let started = Instant::now();
            let report = run::play(&ready, &request, told)?;
            Ok(Found::Played(Box::new(report), started.elapsed()))
        },
        |offered| Ok(Found::Scenarios(offered)),
    )?;
    Ok(match found {
        Found::Scenarios(offered) => {
            let document = json!({
                "scenarios": offered.scenarios,
                "settings": offered.defaults,
                "next": "name one as `scenario`",
            });
            let names = offered.scenarios.join("\n  ");
            (document, format!("This game's scenarios:\n  {names}"))
        }
        Found::Played(report, took) => {
            let mut document = serde_json::to_value(&report)?;
            document["seconds"] = took.as_secs_f64().into();
            shorten(&mut document);
            (document, told::report(&report, took.as_secs_f64()))
        }
        // The pictures are taken by the game itself, which this folder has room for now.
        Found::Watched(watched) => {
            let kept = watch::keep(directory, environment, &watched, told)?;
            let text = watch::told(&watched, &kept);
            (kept, text)
        }
    })
}

/// Cut every fraction to six figures, which is more than a playtest knows and less to read.
fn shorten(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(shorten),
        Value::Object(fields) => fields.values_mut().for_each(shorten),
        Value::Number(number) if number.is_f64() => {
            let short = number
                .as_f64()
                .and_then(|n| format!("{n:.5e}").parse::<f64>().ok());
            if let Some(short) = short {
                *value = short.into();
            }
        }
        _ => {}
    }
}

fn run_mcp(context: &McpContext<'_>, given: &Value) -> Result<Value> {
    Ok(answer(context.directory, context.environment, given, true, &|_| {})?.0)
}

fn run_cli(context: &mut CliContext<'_>, args: &[String]) -> ExitCode {
    let given = match asked(args) {
        Ok(given) => given,
        Err(error) => return context.misread(&error),
    };
    if let Err(refusal) = arguments::check("playtest", &tool(), &given) {
        return context.refuse(&refusal.misread());
    }
    let quiet = context.json;
    let errors = std::cell::RefCell::new(&mut *context.stderr);
    let told = |what: &str| {
        if !quiet {
            let _told = writeln!(errors.borrow_mut(), "thrum playtest: {what}");
        }
    };
    let answered = answer(context.directory, context.environment, &given, quiet, &told);
    match answered {
        Ok((document, text)) => context.answer(&document, &text),
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// The command line as the tool's arguments, so that both go through one reader.
fn asked(args: &[String]) -> std::result::Result<Value, String> {
    let mut given = Map::new();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if !flag.starts_with('-') {
            if given
                .insert("scenario".into(), flag.as_str().into())
                .is_some()
            {
                return Err(format!("unexpected argument {flag}"));
            }
            continue;
        }
        if flag == "--explore" {
            given.insert("explore".into(), true.into());
            continue;
        }
        let (flag, value) = if let Some((flag, value)) = flag.split_once('=') {
            (flag, value.to_owned())
        } else {
            let value = args
                .next()
                .ok_or_else(|| format!("missing value for {flag}"))?;
            (flag.as_str(), value.clone())
        };
        let number = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{flag} needs a whole number"))
        };
        match flag {
            "--message-format" => match value.as_str() {
                "text" | "json" => {}
                other => {
                    return Err(format!(
                        "unsupported message format `{other}`. Use text or json"
                    ));
                }
            },
            "--seeds" => {
                let (first, count) =
                    seeds(&value).ok_or("--seeds is a count, or <first>..<last>")?;
                given.insert("first_seed".into(), first.into());
                given.insert("seeds".into(), count.into());
            }
            "--jobs" => {
                given.insert("jobs".into(), number()?.into());
            }
            "--seed" => {
                given.insert("first_seed".into(), number()?.into());
            }
            "--ticks" => {
                given.insert("ticks".into(), number()?.into());
            }
            "--goal" => {
                given.insert("goal".into(), value.into());
            }
            "--watch" => {
                given.insert("watch".into(), number()?.into());
            }
            "--from" => {
                given.insert("watch_from".into(), number()?.into());
            }
            "--stuck-after" => {
                let seconds = value
                    .parse::<f64>()
                    .ok()
                    .filter(|seconds| seconds.is_finite());
                let seconds = seconds.ok_or("--stuck-after needs a number of seconds")?;
                given.insert("stuck_after".into(), seconds.into());
            }
            "--set" | "--compare" => {
                let (key, value) = value
                    .split_once('=')
                    .ok_or_else(|| format!("{flag} is written <key>=<value>"))?;
                let read = |value: &str| {
                    serde_json::from_str::<Value>(value.trim()).unwrap_or_else(|_| value.into())
                };
                let (group, value) = if flag == "--set" {
                    ("settings", read(value))
                } else {
                    ("compare", value.split(',').map(read).collect())
                };
                let group = given.entry(group).or_insert_with(|| json!({}));
                if !group[key].is_null() {
                    return Err(format!("{flag} {key} is given twice"));
                }
                group[key] = value;
            }
            _ => return Err(format!("unexpected argument {flag}")),
        }
    }
    Ok(given.into())
}

/// The first seed and how many: `200`, or `100..299` with both ends played.
fn seeds(value: &str) -> Option<(u64, u64)> {
    let Some((first, last)) = value.split_once("..") else {
        return Some((0, value.parse().ok()?));
    };
    let (first, last): (u64, u64) = (first.parse().ok()?, last.parse().ok()?);
    Some((first, last.checked_sub(first)?.checked_add(1)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(line: &str) -> std::result::Result<Value, String> {
        asked(&line.split(' ').map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn a_command_line_and_a_call_of_the_tool_ask_the_same() {
        let line = "rooftops --compare feel.jump_speed=14,16 --set feel.gravity=40 --set mode=\"calm\" \
                    --seeds 100..299 --jobs 4 --stuck-after 2.5";
        let call = json!({
            "scenario": "rooftops",
            "compare": {"feel.jump_speed": [14, 16]},
            "settings": {"feel.gravity": 40, "mode": "calm"},
            "first_seed": 100,
            "seeds": 200,
            "jobs": 4,
            "stuck_after": 2.5,
        });
        assert_eq!(given(line).unwrap(), call);
        arguments::check("playtest", &tool(), &call).unwrap();
        assert_eq!(
            given("--watch 7 --from 60").unwrap(),
            json!({"watch": 7, "watch_from": 60})
        );
        for (line, why) in [
            ("--seeds many", "--seeds is a count"),
            ("--seeds 9..3", "--seeds is a count"),
            ("--compare speed", "<key>=<value>"),
            ("--set a=1 --set a=2", "given twice"),
            ("one two", "unexpected argument two"),
            ("--jobs", "missing value"),
        ] {
            assert!(given(line).unwrap_err().contains(why), "{line}");
        }
    }

    #[test]
    fn a_request_settles_every_variant_and_refuses_one_it_cannot() {
        let request = |line: &str| Request::read(&given(line).unwrap());
        let both = request("--set c=9 --compare a=1,2 --compare b=3").unwrap();
        let variants = both.variants().unwrap();
        let shown: Vec<_> = variants.iter().map(|v| json!(v).to_string()).collect();
        // One value is compared with the game's own.
        assert_eq!(
            shown,
            [
                r#"{"a":1,"c":9}"#,
                r#"{"a":1,"b":3,"c":9}"#,
                r#"{"a":2,"c":9}"#,
                r#"{"a":2,"b":3,"c":9}"#
            ]
        );
        let own = serde_json::from_value(json!({"b": 5})).unwrap();
        assert_eq!(both.name(&variants[0], &own), "a=1 b=5");
        let refused = |line: &str| match request(line) {
            Ok(request) => request.variants().unwrap_err().to_string(),
            Err(why) => why.to_string(),
        };
        assert!(refused("--compare a=1,2,3,4 --compare b=1,2,3,4").contains("16 variants"));
        assert!(refused("--set a=1 --compare a=2").contains("also in `settings`"));
        assert!(refused("--from 9").contains("needs a seed"));
        // These come from an agent, whose session a panic would end.
        let refused = |call: Value| {
            arguments::check("playtest", &tool(), &call).unwrap();
            let why = Request::read(&call).err().unwrap();
            crate::refusal::document(why.as_ref())
        };
        for (call, field) in [
            (json!({"compare": {"a": []}}), "compare"),
            (json!({"seeds": 2, "first_seed": u64::MAX}), "first_seed"),
        ] {
            let told = refused(call);
            assert_eq!(
                (&told["error_code"], &told["field"]),
                (&"invalid-arguments".into(), &field.into())
            );
        }
        assert!(Request::read(&json!({"seeds": 1, "first_seed": u64::MAX})).is_ok());
        // A worker speaks four times a second, so a shorter wait would stop plays that go well.
        let hasty = given("--stuck-after 0.1").unwrap();
        assert!(arguments::check("playtest", &tool(), &hasty).is_err());
    }

    #[test]
    fn a_search_is_asked_for_by_one_flag_and_keeps_to_what_is_its_own() {
        let line =
            "--explore --seed 3 --ticks 400000 --goal Climb.lit --set feel.gravity=40 --jobs 2";
        let call = json!({
            "explore": true,
            "first_seed": 3,
            "ticks": 400_000,
            "goal": "Climb.lit",
            "settings": {"feel.gravity": 40},
            "jobs": 2,
        });
        assert_eq!(given(line).unwrap(), call);
        arguments::check("playtest", &tool(), &call).unwrap();
        let search = explore::Search::read(&call).unwrap().expect("a search");
        assert_eq!((search.seed, search.ticks), (3, 400_000));
        assert_eq!(search.goal.as_deref(), Some("Climb.lit"));
        assert!(
            explore::Search::read(&given("--seeds 5").unwrap())
                .unwrap()
                .is_none()
        );
        for (line, why) in [
            (
                "--explore --seeds 5",
                "`seeds` is for the plays of a scenario",
            ),
            ("--goal phase=Cleared", "Ask for it with `explore`"),
        ] {
            let refused = explore::Search::read(&given(line).unwrap());
            assert!(refused.err().unwrap().to_string().contains(why), "{line}");
        }
    }

    #[test]
    fn numbers_are_told_in_six_figures() {
        let mut told = json!({"mean": 0.213_999_999_9, "of": [1.0, 293_049, 21.883_618_986]});
        shorten(&mut told);
        assert_eq!(told, json!({"mean": 0.214, "of": [1.0, 293_049, 21.8836]}));
    }
}
