//! `thrum figure`: what a model walks by as a `Figure`: its legs, what each clip is used for, how
//! fast it goes and how far its feet slide in the file itself.

use std::{fmt::Write as _, path::Path, process::ExitCode};

use serde_json::{Value, json};
use thrum_cook::{FigureClip, FigureReport};

use crate::{
    command_table::{CliContext, CliEntry, FORMAT},
    refusal::Refusal,
};

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Show what a model walks by as a Figure: its legs, what each clip is used for, how fast it goes and how far its feet slide in the file itself.",
        &[FORMAT],
        &["thrum figure [<model>] [--message-format text|json]"],
        run,
    );
    (
        "figure",
        entry.with_validator(|words| crate::cloth::model(words).map(drop)),
    )
}

fn run(context: &mut CliContext<'_>, words: &[String]) -> ExitCode {
    let name = match crate::cloth::model(words) {
        Ok(name) => name,
        Err(why) => return context.misread(&why),
    };
    match found(context, name.as_deref()) {
        Ok((document, text)) => context.answer(&document, &text),
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// The models asked for, as a document and as the text of one table each: every one that walks
/// when none is named.
fn found(context: &CliContext<'_>, name: Option<&str>) -> crate::Result<(Value, String)> {
    crate::metadata::game_folder(context.directory)?;
    let root = context.directory.join("assets");
    let models = crate::catalog::models(&root, context.json)?;
    let known = || models.iter().filter_map(|record| record["model"].as_str());
    if let Some(name) = name
        && !known().any(|own| own == name)
    {
        let known = known().collect::<Vec<_>>().join(", ");
        return Err(Refusal::new(
            "unknown-name",
            format!("assets has no model {name}. It has: {known}"),
        )
        .into());
    }
    let (mut document, mut text) = (Vec::new(), String::new());
    for own in known().filter(|own| name.is_none_or(|name| name == *own)) {
        let report = read(&root, own)?;
        if name.is_none() && report.missing.is_some() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&table(own, &report)?);
        let mut record = serde_json::to_value(&report)?;
        record["model"] = json!(own);
        if let Some(record) = record.as_object_mut() {
            record.remove("files");
        }
        document.push(record);
    }
    if text.is_empty() {
        text.push_str(
            "No model walks as a Figure. One does that has legs, a clip called Idle and one called Walk or Run.\n",
        );
    }
    Ok((json!({"models": document}), text))
}

fn read(root: &Path, name: &str) -> crate::Result<FigureReport> {
    let path = ["glb", "gltf"]
        .into_iter()
        .map(|extension| root.join(format!("{name}.{extension}")))
        .find(|path| path.is_file())
        .ok_or_else(|| format!("assets has no file for the model {name}"))?;
    Ok(thrum_cook::sdk_figure(root, &path)?)
}

/// `2 legs (thigh_l > calf_l > foot_l, ...)` and what else is said over the table.
fn head(name: &str, report: &FigureReport) -> String {
    let legs: Vec<String> = report.legs.iter().map(|leg| leg.join(" > ")).collect();
    let mut text = format!("{name}: {} joints", report.joints);
    if !legs.is_empty() {
        let _written = write!(text, ", {} legs ({})", legs.len(), legs.join(", "));
    }
    if !report.looks_with.is_empty() {
        let _written = write!(text, ", neck and head {}", report.looks_with.join(", "));
    }
    text
}

fn cells(clip: &FigureClip) -> [String; 6] {
    let or = |value: Option<String>| value.unwrap_or_else(|| "-".to_owned());
    [
        clip.name.clone(),
        clip.used_as.clone(),
        format!("{:.2}", clip.seconds),
        or(clip.speed.map(|speed| format!("{speed:.1} m/s"))),
        or(clip.slides.map(|far| format!("{:.0} mm", far * 1000.0))),
        clip.note.clone().unwrap_or_default(),
    ]
}

/// What was found in one model.
fn table(name: &str, report: &FigureReport) -> crate::Result<String> {
    let mut text = String::new();
    writeln!(text, "{}", head(name, report))?;
    let mut rows =
        vec![["clip", "used as", "seconds", "speed", "feet slide", "note"].map(str::to_owned)];
    rows.extend(report.clips.iter().map(cells));
    let wide: [usize; 6] = std::array::from_fn(|column| {
        let words = rows.iter().map(|row| row[column].chars().count());
        words.max().unwrap_or(0)
    });
    for row in rows.iter().filter(|_| !report.clips.is_empty()) {
        let mut line = String::new();
        for (word, wide) in row.iter().zip(wide) {
            write!(line, "{word:wide$}  ")?;
        }
        writeln!(text, "{}", line.trim_end())?;
    }
    if let Some(why) = &report.missing {
        writeln!(text, "It cannot walk as a Figure: {why}.")?;
    }
    for note in &report.notes {
        writeln!(text, "Left out: {note}.")?;
    }
    if !report.not_found.is_empty() {
        let lost = |word| report.not_found.contains(&word);
        let mut told = Vec::new();
        if lost("jump") && lost("fall") {
            told.push("The figure tucks its legs in the air.");
        }
        if lost("land") {
            told.push("It bends its knees as it lands.");
        }
        if lost("climb") {
            told.push("It climbs hand over hand, by a clip the tool writes.");
        }
        let told = told.join(" ");
        writeln!(text, "Not found: {}. {told}", report.not_found.join(", "))?;
    }
    Ok(text)
}
