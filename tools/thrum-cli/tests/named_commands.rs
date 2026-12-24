use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
fn game_maker_commands_use_the_installed_parser() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates/thrum/src", "tools/thrum-cli/templates", "docs/sdk"] {
        collect(&root.join(dir), &mut files);
    }
    files.push(root.join("docs/SPRITE-SHEETS.md"));
    let mut commands = 0;
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let report = judge(&text).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        commands += report;
    }
    assert!(commands >= 10, "collected {commands} maker commands");
    let assets = fs::read_to_string(root.join("crates/thrum/src/game/assets.rs"))
        .expect("SDK asset diagnostics");
    let start = assets.find("\"T0613\"").expect("missing store diagnostic");
    let line = assets[start..]
        .lines()
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(line.contains("Run thrum check --cook"), "{line}");
    let checked = fs::read_to_string(root.join("crates/thrum/src/game/checked.rs"))
        .expect("checked startup diagnostics");
    let remedy = checked
        .lines()
        .find(|line| line.contains("Run thrum check, or "))
        .expect("T0211 maker instructions");
    assert_eq!(judge(remedy), Ok(2));
    assert!(judge(&remedy.replace("thrum run", "thrum nonexistent")).is_err());
}

#[test]
fn planted_commands_are_refused() {
    assert!(judge("`thrum run --not-a-target`").is_err());
    assert!(judge("Use `cargo play --web`").is_err());
    assert_eq!(
        judge("Run `thrum check --message-format json`.").ok(),
        Some(1)
    );
    assert_eq!(judge("`thrum run --scene 'Results(points: 12)'`"), Ok(1));
    assert!(judge("`thrum run --scene 'Results(points: 12)' --planted`").is_err());
}

fn collect(root: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("existing documentation source") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn judge(text: &str) -> Result<usize, String> {
    let mut commands = 0;
    let mut fence = None;
    for line in text.lines() {
        if let Some(language) = line.trim().strip_prefix("```") {
            if fence.is_some() {
                fence = None;
            } else if !language.is_empty() {
                fence = Some(language);
            }
            continue;
        }
        if line.contains("cargo play") {
            return Err(format!("checkout-only command in maker text: {line}"));
        }
        if fence.is_some_and(|language| !matches!(language, "sh" | "shell" | "bash")) {
            continue;
        }
        let pieces = line.split('`').flat_map(|piece| piece.split(", or "));
        for snippet in pieces {
            let snippet = snippet.trim();
            let command = snippet
                .strip_prefix("thrum ")
                .or_else(|| snippet.trim_start_matches('"').strip_prefix("Run thrum "))
                .or_else(|| snippet.strip_prefix("launch with thrum "))
                .or_else(|| snippet.split_once("and run thrum ").map(|(_, rest)| rest));
            if let Some(command) = command {
                let command = command
                    .split_once(" to cook")
                    .map_or(command, |(cmd, _)| cmd);
                let command = command.trim_end_matches(['"', ',', '.']);
                if command.starts_with("= ") || command == "alone." {
                    continue;
                }
                if !thrum_cli::accepts_command(words(command)) {
                    return Err(format!("unrecognised maker command: {command}"));
                }
                commands += 1;
            }
        }
    }
    Ok(commands)
}

/// Split a command line into words as a shell would, keeping a quoted value whole.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for character in line.chars() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (None, '\'' | '"') => {
                quote = Some(character);
                word.get_or_insert_with(String::new);
            }
            (None, _) if character.is_ascii_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_with(String::new).push(character),
        }
    }
    words.extend(word);
    words
}
