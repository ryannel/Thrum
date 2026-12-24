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
pub(crate) fn model(words: &[String]) -> Result<Option<String>, String> {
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
    let found = record["cloths"].as_array().into_iter().flatten();
    let swing = crate::catalog::cloths(record).filter_map(|(key, name)| {
        let cloth = found.clone().find(|cloth| cloth["name"] == name)?;
        Some((key, cloth))
    });
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut rows = vec![["part", "from", "held by", "points", "far", "fabric"].map(str::to_owned)];
    rows.extend(swing.map(|(key, cloth)| {
        [
            key,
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
    for cloth in found {
        if let (Some(name), Some(why)) = (cloth["name"].as_str(), cloth["left"].as_str()) {
            writeln!(text, "Left to the bones: {name}. {why}")?;
        }
    }
    if text.is_empty() {
        text.push_str("Nothing swings. It has no mesh called Cloak or Cape.\n");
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
        crate::fs::create_dir_all(&assets).expect("an asset folder");
        crate::fs::write(game.join("Cargo.toml"), "").expect("a manifest");
        let person = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/templates/3d/assets/person.glb"
        );
        crate::fs::copy(person, assets.join("person.glb")).expect("the person");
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

        // The same file whose idle has another name of as many letters: nobody walks by it.
        let person = assets.join("person.glb");
        let mut bytes = crate::fs::read(&person).expect("the person");
        let idle = b"\"Idle\"";
        let at = bytes.windows(idle.len()).position(|word| word == idle);
        bytes[at.expect("an idle")..][..idle.len()].copy_from_slice(b"\"Wave\"");
        crate::fs::write(&person, bytes).expect("a changed person");
        let (code, table, _) = ask(&["person"], false);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(table.starts_with("Left to the bones: Cloak. Only a model that walks as a Figure"));
        assert!(table.contains("no clip called Idle"), "{table}");
        let (_, all, _) = ask(&[], false);
        assert_eq!(all, format!("person\n{table}"));
        let (_, document, _) = ask(&["person"], true);
        assert!(document.contains("\"left\":\"Only a model"), "{document}");
    }
}
