//! Text records of what the engine builds, kept beside the tests that check them.
//!
//! A record says what is true today. A change that alters it fails here with the difference and the command that
//! rewrites it, and the rewritten record is reviewed as part of the change's diff.
use std::path::Path;

#[cfg(feature = "render-registry")]
mod graph;
#[cfg(feature = "render-registry")]
pub use graph::{GraphRecord, describe};

/// Set to rewrite each record a test checks, in place of comparing it.
pub const UPDATE: &str = "THRUM_UPDATE_RECORDS";

/// How much of a difference a failure prints. The rewritten record shows the rest.
const SHOWN: usize = 60;

/// Hold `today` to the record at `path`, or rewrite the record when [`UPDATE`] is set.
///
/// # Panics
/// Fails if the record differs, with the first differing lines and the command that rewrites it, or if it cannot
/// be written.
#[track_caller]
pub fn check(path: impl AsRef<Path>, today: &str) {
    if let Err(difference) = compare(path.as_ref(), today, std::env::var_os(UPDATE).is_some()) {
        panic!("{difference}");
    }
}

fn compare(path: &Path, today: &str, update: bool) -> Result<(), String> {
    if update {
        let folder = path.parent().expect("a record is a file in a folder");
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(path, today))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        return Ok(());
    }
    let recorded = std::fs::read_to_string(path).unwrap_or_default();
    if recorded == today {
        return Ok(());
    }
    let changed = difference(&recorded, today);
    let more = changed.len().saturating_sub(SHOWN);
    let mut shown = changed;
    shown.truncate(SHOWN);
    if more > 0 {
        shown.push(format!("... and {more} more lines"));
    }
    let named = |name| std::env::var(name).ok();
    let case = named("NEXTEST_BINARY_ID")
        .zip(named("NEXTEST_TEST_NAME"))
        .map_or_else(
            || "<binary ID> <case>".to_owned(),
            |(binary, case)| format!("{binary} {case}"),
        );
    Err(format!(
        "{} is no longer what the engine builds (- recorded, + today):\n{}\n\
         If the change is meant, rewrite the record and read its diff before you commit it:\n  \
         {UPDATE}=1 ./dev gpu-tests --case '{case}'",
        path.display(),
        shown.join("\n")
    ))
}

/// The lines that turn `before` into `after`: `-` gone, `+` new, and before each run of them `@` with the last
/// line in common that is not indented, which is the heading the run falls under.
fn difference(before: &str, after: &str) -> Vec<String> {
    let before: Vec<&str> = before.lines().collect();
    let after: Vec<&str> = after.lines().collect();
    let head = before
        .iter()
        .zip(&after)
        .take_while(|(old, new)| old == new)
        .count();
    let tail = before[head..]
        .iter()
        .rev()
        .zip(after[head..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    let old = &before[head..before.len() - tail];
    let new = &after[head..after.len() - tail];
    // `common[i][j]` is the most lines `old[i..]` and `new[j..]` share in order.
    let mut common = vec![vec![0_u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = if old[i] == new[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let heading = |line: &&str| !line.starts_with(' ');
    let mut under = before[..head].iter().copied().rfind(heading);
    let mut lines = Vec::new();
    let (mut i, mut j, mut running) = (0, 0, false);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            if heading(&old[i]) {
                under = Some(old[i]);
            }
            (i, j, running) = (i + 1, j + 1, false);
            continue;
        }
        if !running {
            lines.extend(under.map(|line| format!("@ {line}")));
            running = true;
        }
        if j == new.len() || (i < old.len() && common[i + 1][j] >= common[i][j + 1]) {
            lines.push(format!("- {}", old[i]));
            i += 1;
        } else {
            lines.push(format!("+ {}", new[j]));
            j += 1;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{UPDATE, compare, difference};
    use crate::Scratch;

    #[test]
    fn a_difference_names_the_heading_each_run_falls_under() {
        let before = "sky\n  chart A\n  chart B\nshadow\n  map\nencode\n";
        let after = "sky\n  chart A\n  chart C\nshadow\n  map\nlight\n  buffer\nencode\n";
        assert_eq!(
            difference(before, after),
            [
                "@ sky",
                "-   chart B",
                "+   chart C",
                "@ shadow",
                "+ light",
                "+   buffer",
            ]
        );
        assert_eq!(difference("", "first\n"), ["+ first"]);
        assert_eq!(difference(before, before), Vec::<String>::new());
    }

    #[test]
    fn a_changed_record_fails_with_its_difference_until_it_is_rewritten() {
        let scratch = Scratch::new("record");
        let path = scratch.join("records/graph.txt");
        let missing = compare(&path, "sky\n", false).expect_err("no record yet");
        assert!(missing.contains("+ sky"), "{missing}");
        assert!(
            missing.contains(&format!("{UPDATE}=1 ./dev gpu-tests --case '")),
            "{missing}"
        );
        compare(&path, "sky\n", true).expect("the record is written");
        compare(&path, "sky\n", false).expect("the record holds");
        let long = (0..99)
            .map(|line| format!("pass {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        let changed = compare(&path, &long, false).expect_err("the record is out of date");
        assert!(changed.contains("- sky\n"), "{changed}");
        assert!(changed.contains("... and 40 more lines"), "{changed}");
    }
}
