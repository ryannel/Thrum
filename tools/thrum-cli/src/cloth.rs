//! `thrum cloth`: which meshes of a model swing, what holds each, and why the others do not.

use std::{fmt::Write as _, process::ExitCode};

use serde_json::{Value, json};

use crate::{
    command_table::{CliContext, CliEntry, FORMAT},
    refusal::Refusal,
};

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Show the cloaks and other cloth that were found in a model: what holds each and what it is made of, or why it follows the bones.",
        &[FORMAT],
        &["thrum cloth [<model>] [--message-format text|json]"],
        run,
    );
    (
        "cloth",
        entry.with_validator(|words| model(words).map(drop)),
    )
}

/// The model named, if one is.
fn model(words: &[String]) -> Result<Option<String>, String> {
    match crate::args::take_format(words.to_vec())?.as_slice() {
        [] => Ok(None),
        [name] if !name.starts_with('-') => Ok(Some(name.clone())),
        [name] | [_, name, ..] => Err(format!("unexpected argument {name}")),
    }
}

fn run(context: &mut CliContext<'_>, words: &[String]) -> ExitCode {
    let name = match model(words) {
        Ok(name) => name,
        Err(why) => return context.misread(&why),
    };
    match found(context, name.as_deref()) {
        Ok((document, text)) => context.answer(&document, &text),
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// The models asked for, as a document and as the text of one table each.
fn found(context: &CliContext<'_>, name: Option<&str>) -> crate::Result<(Value, String)> {
    crate::metadata::game_folder(context.directory)?;
    let models = crate::catalog::models(&context.directory.join("assets"), context.json)?;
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
    let asked = models.iter().filter(|record| match name {
        Some(name) => record["model"] == name,
        None => record["cloths"]
            .as_array()
            .is_some_and(|cloths| !cloths.is_empty()),
    });
    let (mut document, mut text) = (Vec::new(), String::new());
    for record in asked {
        let (own, shown) = (&record["model"], table(record)?);
        if name.is_none() {
            writeln!(text, "{}", own.as_str().unwrap_or_default())?;
        }
        text.push_str(&shown);
        document.push(json!({"model": own, "cloths": record["cloths"]}));
    }
    if text.is_empty() {
        text.push_str("No model has a mesh called Cloak or Cape, so nothing swings.\n");
    }
    Ok((json!({"models": document}), text))
}

/// What the cook found in one model.
fn table(record: &Value) -> crate::Result<String> {
    let none = Vec::new();
    let cloths = record["cloths"].as_array().unwrap_or(&none);
    let (swing, lie): (Vec<_>, Vec<_>) = cloths
        .iter()
        .partition(|cloth| crate::catalog::swings(cloth));
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut rows = vec![["part", "from", "held by", "points", "far", "fabric"].map(str::to_owned)];
    rows.extend(swing.iter().map(|cloth| {
        [
            crate::catalog::constant(&word(&cloth["name"])),
            "mesh".to_owned(),
            format!("{}, top 5 cm", word(&cloth["held_by"])),
            cloth["points"][0].to_string(),
            cloth["points"][1].to_string(),
            format!("{}, by its name", word(&cloth["fabric"])),
        ]
    }));
    let mut text = String::new();
    if rows.len() > 1 {
        let wide: [usize; 6] = std::array::from_fn(|column| {
            let words = rows.iter().map(|row| row[column].len());
            words.max().unwrap_or(0)
        });
        for row in &rows {
            let mut line = String::new();
            for (word, wide) in row.iter().zip(wide) {
                write!(line, "{word:wide$}  ")?;
            }
            writeln!(text, "{}", line.trim_end())?;
        }
    }
    for cloth in lie {
        let name = word(&cloth["name"]);
        writeln!(
            text,
            "Left to the bones: {name}. It lies on the body all over."
        )?;
    }
    if text.is_empty() {
        text.push_str(match record["no_figure"].as_str() {
            Some(_) => "Nothing swings. Only a model that walks as a Figure has cloth so far.\n",
            None => "Nothing swings. It has no mesh called Cloak or Cape.\n",
        });
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use thrum_test_support::Scratch;

    use super::*;

    #[test]
    fn the_template_s_cloak_is_found_and_said() {
        let game = Scratch::new("cloth-command");
        let assets = game.join("assets");
        std::fs::create_dir_all(&assets).expect("an asset folder");
        std::fs::write(game.join("Cargo.toml"), "").expect("a manifest");
        let person = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/templates/3d/assets/person.glb"
        );
        std::fs::copy(person, assets.join("person.glb")).expect("the person");
        let ask = |words: &[&str], json| {
            let words: Vec<_> = words.iter().map(|&word| word.to_owned()).collect();
            let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
            let mut context = CliContext {
                directory: game.path(),
                environment: &crate::ProcessEnvironment::default(),
                stdout: &mut stdout,
                stderr: &mut stderr,
                json,
            };
            let code = run(&mut context, &words);
            let text = |bytes| String::from_utf8(bytes).expect("words");
            (code, text(stdout), text(stderr))
        };
        let (code, table, _) = ask(&["person"], false);
        assert_eq!(code, ExitCode::SUCCESS);
        let rows: Vec<Vec<_>> = table
            .lines()
            .map(|line| line.split_whitespace().collect())
            .collect();
        assert_eq!(rows[0].join(" "), "part from held by points far fabric");
        assert!(table.contains("CLOAK  mesh  chest, top 5 cm"), "{table}");
        assert!(table.contains("WOOL, by its name"), "{table}");
        assert_eq!(rows.len(), 2, "{table}");
        let (_, all, _) = ask(&[], false);
        assert_eq!(all, format!("person\n{table}"));
        let (_, document, _) = ask(&["person"], true);
        assert!(document.contains("\"held_by\":\"chest\""), "{document}");
        let (code, _, told) = ask(&["queen"], false);
        assert_ne!(code, ExitCode::SUCCESS);
        assert!(told.contains("It has: person"), "{told}");
    }
}
