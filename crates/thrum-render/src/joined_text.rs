//! Carry a saved shader file into the text the program joined from it, and lead an error in
//! that joined text back to its file and line.
//!
//! The composers join files with `concat!`, `format!` and replacements of their own, and none of
//! them runs again on a save. The save is applied to what they made: the lines that changed are
//! found in the joined text and exchanged there.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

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

/// A file joined in the middle of a line loses its first and last as marks. With fewer marks than
/// this, those two may be the half that decides.
const FEW_MARKS: usize = 4;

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

/// The shader files as the program was built from them, by number.
#[derive(Default)]
pub(crate) struct Files {
    texts: Vec<String>,
    /// The lines that only one file has, and which file that is.
    marks: HashMap<Box<str>, usize>,
    /// How many such lines each file has.
    marked: Vec<usize>,
}

impl Files {
    pub(crate) fn new(texts: Vec<String>) -> Self {
        let mut holders = HashMap::new();
        for (file, text) in texts.iter().enumerate() {
            for line in text.lines().filter(|line| !line.trim().is_empty()) {
                let holder = holders.entry(line).or_insert(Some(file));
                if *holder != Some(file) {
                    *holder = None;
                }
            }
        }
        let marks: HashMap<Box<str>, usize> = holders
            .into_iter()
            .filter_map(|(line, holder)| Some((line.into(), holder?)))
            .collect();
        let mut marked = vec![0; texts.len()];
        for &file in marks.values() {
            marked[file] += 1;
        }
        Self {
            texts,
            marks,
            marked,
        }
    }

    pub(crate) fn text(&self, file: usize) -> &str {
        &self.texts[file]
    }

    /// The files that `joined` was made from. Shaders share many lines with files they were not
    /// made from, so a file is recognised by the lines that no other file has: at least half of
    /// them, because the program may rewrite some. A file with hardly any must be there whole.
    pub(crate) fn joined_into(&self, joined: &str) -> Vec<usize> {
        let mut found = vec![0; self.texts.len()];
        for line in joined.lines().collect::<HashSet<_>>() {
            if let Some(&file) = self.marks.get(line) {
                found[file] += 1;
            }
        }
        let mut files: Vec<usize> = (0..self.texts.len())
            .filter(|&file| found[file] > 0 && found[file] * 2 >= self.marked[file])
            .collect();
        let small: Vec<usize> = (0..self.texts.len())
            .filter(|&file| self.marked[file] < FEW_MARKS && !files.contains(&file))
            .filter(|&file| !self.whole(file, &files, joined).is_empty())
            .collect();
        files.extend(small);
        files.sort_unstable();
        files
    }

    /// Apply the save `now` of `file` to `joined`, which was [made from](Self::joined_into) it and
    /// the others of `files`.
    pub(crate) fn carry(&self, file: usize, files: &[usize], joined: &str, now: &str) -> Carried {
        let built = self.text(file);
        if built == now || built.is_empty() {
            return Carried::Absent;
        }
        let whole = self.whole(file, files, joined);
        if !whole.is_empty() {
            let mut text = String::with_capacity(joined.len());
            let mut from = 0;
            for at in whole {
                // Two copies cannot share lines.
                if at < from {
                    continue;
                }
                text.push_str(&joined[from..at]);
                text.push_str(now);
                from = at + built.len();
            }
            text.push_str(&joined[from..]);
            return Carried::Placed(text);
        }
        let (old, new) = (lines(built), lines(now));
        let mut text = None::<String>;
        let mut rewritten = None;
        for (from, to) in changes(&old, &new) {
            let current = text.as_deref().unwrap_or(joined);
            if let Some(next) = self.place(file, files, current, &old, &from, &new[to.clone()]) {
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

    /// Where `joined` holds the whole file.
    fn whole(&self, file: usize, files: &[usize], joined: &str) -> Vec<usize> {
        let mut found = positions(joined, self.text(file), true);
        found.retain(|&at| {
            self.has_mark(file, self.text(file))
                || self.is_nearest(file, 0, files, joined, line_at(joined, at))
        });
        found
    }

    /// Exchange one changed stretch of `file` where its lines and enough of their neighbours occur
    /// once.
    fn place(
        &self,
        file: usize,
        files: &[usize],
        joined: &str,
        old: &[&str],
        from: &Range<usize>,
        now: &[&str],
    ) -> Option<String> {
        CONTEXTS.iter().find_map(|&[before, after]| {
            let start = from.start.saturating_sub(before);
            let end = (from.end + after).min(old.len());
            let needle = old[start..end].concat();
            let once = |text| match positions(text, &needle, start == 0)[..] {
                [at] => Some(at),
                _ => None,
            };
            once(self.text(file))?;
            let place = once(joined)?;
            // An added line has only its neighbours to say whose place it is.
            let line = if from.is_empty() && from.start > start {
                from.start - 1
            } else {
                from.start
            };
            let here = line_at(joined, place) + line - start;
            if !self.has_mark(file, &needle) && !self.is_nearest(file, line, files, joined, here) {
                return None;
            }
            let mut text = String::with_capacity(joined.len());
            text.push_str(&joined[..place]);
            for part in [&old[start..from.start], now, &old[from.end..end]] {
                text.extend(part.iter().copied());
            }
            text.push_str(&joined[place + needle.len()..]);
            Some(text)
        })
    }

    /// Whether the text holds a line that only this file has.
    fn has_mark(&self, file: usize, text: &str) -> bool {
        text.lines().any(|line| self.marks.get(line) == Some(&file))
    }

    /// Whether line `here` of `joined` came from line `line` of `file`. It did not when another of
    /// the `files` in the shader shares more of the lines around it, as where the program put
    /// another file's version of a function in place of this one's.
    fn is_nearest(
        &self,
        file: usize,
        line: usize,
        files: &[usize],
        joined: &str,
        here: usize,
    ) -> bool {
        let joined: Vec<&str> = joined.lines().collect();
        let Some(wanted) = joined.get(here) else {
            return true;
        };
        let lines: Vec<&str> = self.text(file).lines().collect();
        let own = shared(&lines, line, &joined, here);
        files.iter().filter(|&&other| other != file).all(|&other| {
            let lines: Vec<&str> = self.text(other).lines().collect();
            (0..lines.len())
                .filter(|&index| lines[index] == *wanted)
                .all(|index| shared(&lines, index, &joined, here) <= own)
        })
    }
}

/// The number of the line that holds byte `at`.
fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count()
}

/// Where `needle` starts in `text`: at the start of a line, unless it is the start of a file, which
/// the program may join to the end of another's last line. Nowhere if it says nothing.
fn positions(text: &str, needle: &str, starts_file: bool) -> Vec<usize> {
    let mut found = Vec::new();
    let step = needle.chars().next().map_or(1, char::len_utf8);
    let mut from = 0;
    while !needle.trim().is_empty()
        && let Some(at) = text[from..].find(needle).map(|at| at + from)
    {
        if starts_file || at == 0 || text.as_bytes()[at - 1] == b'\n' {
            found.push(at);
        }
        from = at + step;
    }
    found
}

/// How many lines two texts share without a break around line `i` of one and `j` of the other.
fn shared(a: &[&str], i: usize, b: &[&str], j: usize) -> usize {
    let above = a[..i].iter().rev().zip(b[..j].iter().rev());
    let below = a[i..].iter().zip(&b[j..]);
    above.take_while(|(a, b)| a == b).count() + below.take_while(|(a, b)| a == b).count()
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
            let count = shared(&file, index, &joined, at);
            if count > most {
                most = count;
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

    fn files(others: &[&str]) -> Files {
        let texts = std::iter::once(&FILE).chain(others);
        Files::new(texts.map(|text| (*text).to_owned()).collect())
    }

    fn placed(joined: &str, now: &str) -> String {
        assert_eq!(files(&[]).joined_into(joined), [0]);
        match files(&[]).carry(0, &[0], joined, now) {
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
        let carry = |joined: &str, now: &str| files(&[]).carry(0, &[0], joined, now);
        assert_eq!(carry(&joined, &now), Carried::Rewritten(7));
        assert_eq!(carry("fn other() {}\n", &now), Carried::Absent);
        assert_eq!(carry(FILE, FILE), Carried::Absent);
    }

    #[test]
    fn a_shader_that_only_shares_lines_with_a_file_was_not_made_from_it() {
        // The moon's file shares a declaration and a whole body with the sky's.
        let moon = "// Moon.\nfn sky() -> f32 {\n    return 2.0;\n}\n";
        let shared = "}\n\nfn sun() -> f32 {\n";
        let files = files(&[moon, shared, ""]);
        let made = |text: &str| files.joined_into(&format!("const A: f32 = 3.0;\n{text}"));
        assert_eq!(made(moon), [1]);
        // The third file's lines are all the sky's too, so the sky's text is not made from it.
        assert_eq!(made(FILE), [0]);
        assert_eq!(made(shared), [2]);
        assert_eq!(made(&format!("{moon}{FILE}")), [0, 1]);
        // It is still made from the sky's file when the program rewrote the Sun in it.
        assert_eq!(made(&FILE.replace("fn sun()", "fn low_sun()")), [0]);
    }

    #[test]
    fn a_function_from_another_file_is_not_the_one_that_was_edited() {
        let body = "    let a = 1.0;\n    let b = 2.0;\n    return a + b;\n}\n";
        let slow = format!("fn slow() -> f32 {{\n{body}");
        let scene = format!("// Scene.\nfn one() {{}}\nfn two() {{}}\n{slow}");
        let fast = format!("// Fast.\nfn slow() -> f32 {{\n    // Quicker.\n{body}");
        let files = Files::new(vec![scene.clone(), fast.clone()]);
        let joined = scene.replace(&slow, &fast);
        assert_eq!(files.joined_into(&joined), [0, 1]);
        let edit = |text: &str| text.replace("b = 2.0", "b = 3.0");
        assert_eq!(
            files.carry(0, &[0, 1], &joined, &edit(&scene)),
            Carried::Rewritten(6)
        );
        assert_eq!(
            files.carry(1, &[0, 1], &joined, &edit(&fast)),
            Carried::Placed(edit(&joined))
        );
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
