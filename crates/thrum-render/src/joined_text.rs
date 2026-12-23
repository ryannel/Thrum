//! Carry a saved shader file into the text the program joined from it, and lead an error in
//! that joined text back to its file and line.
//!
//! The composers join files with `concat!`, `format!` and replacements of their own, and none of
//! them runs again on a save. The save is applied to what they made: the lines that changed are
//! found in the joined text and exchanged there.

use std::ops::Range;

/// Most cells of the line comparison. A larger edit is treated as one replaced stretch.
const MOST_CELLS: usize = 4_000_000;
/// Unchanged lines before and after an edit that identify its place, tried in this order.
const CONTEXTS: [[usize; 2]; 9] = [
    [8, 8],
    [3, 3],
    [1, 1],
    [3, 0],
    [0, 3],
    [1, 0],
    [0, 1],
    [0, 0],
    [40, 40],
];

/// What became of one file's save in one joined text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Carried {
    /// The text holds none of the changed lines.
    Absent,
    /// The text with the save applied.
    Placed(String),
    /// The text holds the declaration that changed but not its lines as the file has them, so
    /// the program rewrote them while joining. The line is counted from one in the saved file.
    Rewritten(usize),
}

/// Apply the change from `built` to `now` to `joined`, which was made from `built`.
pub(crate) fn carry(joined: &str, built: &str, now: &str) -> Carried {
    if built == now || built.is_empty() {
        return Carried::Absent;
    }
    if joined.contains(built) {
        return Carried::Placed(joined.replace(built, now));
    }
    let (old, new) = (lines(built), lines(now));
    let mut text = None::<String>;
    let mut rewritten = None;
    for (from, to) in changes(&old, &new) {
        let current = text.as_deref().unwrap_or(joined);
        if let Some(next) = place(current, built, [&old, &new], [&from, &to]) {
            text = Some(next);
        } else if declaration(&old, from.start).is_some_and(|line| joined.contains(line)) {
            rewritten.get_or_insert(to.start + 1);
        }
    }
    match (rewritten, text) {
        (Some(line), _) => Carried::Rewritten(line),
        (None, Some(text)) => Carried::Placed(text),
        (None, None) => Carried::Absent,
    }
}

/// Exchange one changed stretch where its lines and enough of their neighbours occur once.
fn place(
    joined: &str,
    built: &str,
    [old, new]: [&[&str]; 2],
    [from, to]: [&Range<usize>; 2],
) -> Option<String> {
    CONTEXTS.iter().find_map(|&[before, after]| {
        let start = from.start.saturating_sub(before);
        let end = (from.end + after).min(old.len());
        let needle = old[start..end].concat();
        let place = once(joined, &needle)?;
        once(built, &needle)?;
        let mut text = String::with_capacity(joined.len());
        text.push_str(&joined[..place]);
        for part in [
            &old[start..from.start],
            &new[to.clone()],
            &old[from.end..end],
        ] {
            text.extend(part.iter().copied());
        }
        text.push_str(&joined[place + needle.len()..]);
        Some(text)
    })
}

/// Where `needle` occurs in `text`, if it occurs exactly once and says anything.
fn once(text: &str, needle: &str) -> Option<usize> {
    if needle.trim().is_empty() {
        return None;
    }
    let first = text.find(needle)?;
    (text[first + 1..].find(needle).is_none()).then_some(first)
}

/// The declaration a line stands in: the nearest line at or above it that starts in the first
/// column with a word.
fn declaration<'a>(lines: &[&'a str], from: usize) -> Option<&'a str> {
    lines[..lines.len().min(from + 1)]
        .iter()
        .rev()
        .find(|line| line.starts_with(|c: char| c.is_alphabetic() || c == '@'))
        .map(|line| line.trim_end())
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The stretches of lines that differ, in order, as ranges of the old and new lines.
fn changes(old: &[&str], new: &[&str]) -> Vec<(Range<usize>, Range<usize>)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if a.len() * b.len() > MOST_CELLS {
        return vec![(head..old.len() - tail, head..new.len() - tail)];
    }
    // Longest common run of lines, counted from the end so that it is read forwards.
    let width = b.len() + 1;
    let mut common = vec![0_u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * width + j] = if a[i] == b[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let mut found: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let (from, to) = (i, j);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                break;
            }
            if j == b.len()
                || (i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1])
            {
                i += 1;
            } else {
                j += 1;
            }
        }
        found.push((head + from..head + i, head + to..head + j));
    }
    found
}

/// The file and line, counted from one, that `line` of `joined` came from: of the files that hold
/// the line, the one that shares the most lines around it.
pub(crate) fn origin<'a>(
    joined: &str,
    line: usize,
    files: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<(&'a str, usize)> {
    let joined: Vec<&str> = joined.lines().collect();
    let at = line.checked_sub(1)?;
    let wanted = *joined.get(at)?;
    if wanted.trim().is_empty() {
        return None;
    }
    let mut best = None;
    let mut most = 0;
    for (name, text) in files {
        if !text.contains(wanted) {
            continue;
        }
        let file: Vec<&str> = text.lines().collect();
        for (index, _) in file.iter().enumerate().filter(|(_, line)| **line == wanted) {
            let above = file[..index]
                .iter()
                .rev()
                .zip(joined[..at].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let below = file[index..]
                .iter()
                .zip(&joined[at..])
                .take_while(|(a, b)| a == b)
                .count();
            if above + below > most {
                most = above + below;
                best = Some((name, index + 1));
            }
        }
    }
    best
}

/// Text to find in every shader, and what to put there, to time a trial without building it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) find: String,
    pub(crate) put: String,
}

/// Read edits whose parts are separated by a NUL: what to find, what to put there, and so on.
/// `None` when a part has no partner or an edit finds nothing.
pub(crate) fn edits(text: &str) -> Option<Vec<Edit>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let parts: Vec<&str> = text.split('\0').collect();
    let (pairs, rest) = parts.as_chunks::<2>();
    let whole = rest.is_empty() && pairs.iter().all(|[find, _]| !find.is_empty());
    whole.then(|| {
        pairs
            .iter()
            .map(|[find, put]| Edit {
                find: (*find).to_owned(),
                put: (*put).to_owned(),
            })
            .collect()
    })
}

/// Apply an edit wherever `joined` holds its text. `None` when it doesn't.
pub(crate) fn exchange(joined: &str, edit: &Edit) -> Option<String> {
    joined
        .contains(&edit.find)
        .then(|| joined.replace(&edit.find, &edit.put))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str =
        "// Sky.\nfn sky() -> f32 {\n    return 1.0;\n}\n\nfn sun() -> f32 {\n    return 2.0;\n}\n";

    fn placed(joined: &str, now: &str) -> String {
        match carry(joined, FILE, now) {
            Carried::Placed(text) => text,
            other => panic!("not placed: {other:?}"),
        }
    }

    #[test]
    fn a_whole_file_is_exchanged_wherever_it_was_joined() {
        let now = FILE.replace("1.0", "0.5");
        let joined = format!("const A: f32 = 3.0;\n{FILE}fn main() {{}}\n");
        assert_eq!(
            placed(&joined, &now),
            format!("const A: f32 = 3.0;\n{now}fn main() {{}}\n")
        );
    }

    #[test]
    fn a_change_is_placed_in_text_the_program_rewrote_elsewhere() {
        // Rust replaced the Sun's body while joining, so the file is no longer whole in the text.
        let joined = format!("{}fn main() {{}}\n", FILE.replace("2.0", "2.0 * cloud()"));
        let now = FILE.replace("return 1.0;", "let a = 0.5;\n    return a;");
        assert_eq!(
            placed(&joined, &now),
            joined.replace("return 1.0;", "let a = 0.5;\n    return a;")
        );
        // An added line has only its neighbours to say where it goes.
        let now = FILE.replace("// Sky.\n", "// Sky.\nconst B: f32 = 1.0;\n");
        assert_eq!(
            placed(&joined, &now),
            joined.replace("// Sky.\n", "// Sky.\nconst B: f32 = 1.0;\n")
        );
    }

    #[test]
    fn a_line_the_program_rewrote_is_named_and_an_unused_one_is_not() {
        let joined = FILE.replace("2.0", "2.0 * cloud()");
        let now = FILE.replace("2.0", "4.0");
        assert_eq!(carry(&joined, FILE, &now), Carried::Rewritten(7));
        assert_eq!(carry("fn other() {}\n", FILE, &now), Carried::Absent);
        assert_eq!(carry(FILE, FILE, FILE), Carried::Absent);
    }

    #[test]
    fn separate_edits_stay_separate() {
        let now = FILE.replace("1.0", "0.5").replace("2.0", "4.0");
        assert_eq!(
            changes(&lines(FILE), &lines(&now)),
            [(2..3, 2..3), (6..7, 6..7)]
        );
        let shorter = FILE.replace("// Sky.\n", "");
        assert_eq!(changes(&lines(FILE), &lines(&shorter)), [(0..1, 0..0)]);
    }

    #[test]
    fn an_error_is_led_back_to_the_file_that_shares_its_surroundings() {
        let other = "fn moon() -> f32 {\n    return 2.0;\n}\n";
        let joined = format!("// made by the program\n{other}{FILE}");
        let files = || [("moon", other), ("sky", FILE)].into_iter();
        assert_eq!(origin(&joined, 3, files()), Some(("moon", 2)));
        assert_eq!(origin(&joined, 11, files()), Some(("sky", 7)));
        assert_eq!(origin(&joined, 1, files()), None);
    }

    #[test]
    fn edits_are_pairs_of_text() {
        let pairs = edits("a\n\0b\0c\0").expect("two pairs");
        let edit = |find: &str, put: &str| Edit {
            find: find.to_owned(),
            put: put.to_owned(),
        };
        assert_eq!(pairs, [edit("a\n", "b"), edit("c", "")]);
        assert_eq!(edits(""), Some(Vec::new()));
        assert_eq!((edits("a"), edits("\0b")), (None, None));
        assert_eq!(exchange("cac", &pairs[1]).as_deref(), Some("a"));
        assert_eq!(exchange("a", &pairs[1]), None);
    }
}
