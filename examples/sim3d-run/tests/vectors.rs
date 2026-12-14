use crate::{fixed_vectors::FIXED, move_vectors::MOVE};

const PAIR: &str = include_str!("fixtures/pair-vectors.txt");
const INDEX: &str = include_str!("fixtures/index-vectors.txt");

#[test]
fn retained_vectors_match() {
    let actual = sim3d_run::vector_rows();
    assert_eq!(
        first_difference(&[PAIR, INDEX, FIXED, MOVE].concat(), &actual),
        None
    );
    assert_eq!(
        actual
            .lines()
            .filter(|row| row.starts_with("seeded/"))
            .count(),
        5_000
    );
}

#[test]
fn changed_word_names_the_vector() {
    let actual = sim3d_run::vector_rows();
    let (id, pair) = change_first_word(PAIR);
    assert_eq!(
        first_difference(&format!("{pair}{INDEX}{FIXED}{MOVE}"), &actual).as_deref(),
        Some(id)
    );
    let (id, index) = change_first_word(INDEX);
    assert_eq!(
        first_difference(&format!("{PAIR}{index}{FIXED}{MOVE}"), &actual).as_deref(),
        Some(id)
    );
}

#[test]
fn retained_index_covers_both_frames_and_the_deep_start() {
    for frame in ["index/origin/", "index/corner/"] {
        let mut count = 0;
        let mut deep_start = false;
        for row in INDEX.lines().filter(|row| row.starts_with(frame)) {
            count += 1;
            let (id, answer) = row.split_once(' ').expect("named vector");
            if id.ends_with("-full-all") {
                let fields: Vec<_> = answer.split_ascii_whitespace().skip(1).collect();
                let (hits, remainder) = fields.as_chunks::<9>();
                assert_eq!(remainder, [""; 0]);
                deep_start |= hits.iter().any(|hit| {
                    hit[1] == "00000000"
                        && u32::from_str_radix(hit[8], 16).expect("depth word") > 0x3c80_0000
                });
            }
        }
        assert_eq!(count, 24, "{frame}");
        assert!(deep_start, "missing deep starting contact in {frame}");
        assert!(contact_count(frame, "ray-all") > 1);
        assert_eq!(contact_count(frame, "ray-first"), 1);
        for shape in ["sphere", "capsule", "cuboid"] {
            for gap in ["full", "half"] {
                let query = format!("sweep-{shape}-{gap}");
                let all = contact_count(frame, &format!("{query}-all"));
                let along = contact_count(frame, &format!("{query}-first-along-path"));
                assert!(along > 1 && along < all, "{frame}{query}");
                assert_eq!(contact_count(frame, &format!("{query}-first")), 1);
            }
        }
    }
}

fn contact_count(frame: &str, query: &str) -> usize {
    let id = format!("{frame}{query} ");
    let fields = INDEX
        .lines()
        .find_map(|row| row.strip_prefix(&id))
        .expect("retained cast");
    let words = fields.split_ascii_whitespace().skip(1).count();
    assert_eq!(words % 9, 0, "{id}");
    words / 9
}

fn change_first_word(retained: &str) -> (&str, String) {
    let (first, rest) = retained
        .split_once('\n')
        .expect("at least one retained vector");
    let (prefix, word) = first
        .rsplit_once(' ')
        .expect("the first row has a result word");
    let changed_word = u32::from_str_radix(word, 16).expect("binary32 word") ^ 1;
    let id = first
        .split_ascii_whitespace()
        .next()
        .expect("the first row has an ID");
    (id, format!("{prefix} {changed_word:08x}\n{rest}"))
}

fn first_difference(expected: &str, actual: &str) -> Option<String> {
    let mut expected = expected.lines();
    let mut actual = actual.lines();
    let mut number = 0;
    loop {
        number += 1;
        match (expected.next(), actual.next()) {
            (None, None) => return None,
            (a, b) if a == b => (),
            (a, b) => {
                let name = [a, b]
                    .into_iter()
                    .flatten()
                    .find_map(|row| row.split_ascii_whitespace().next());
                return Some(name.map_or_else(|| format!("row {number}"), str::to_owned));
            }
        }
    }
}

#[path = "../src/seeded.rs"]
mod seeded;

#[test]
fn seeded_corpus_has_distinct_inputs_and_both_answers() {
    let mut inputs = Vec::new();
    let mut rows = PAIR.lines().filter(|row| row.starts_with("seeded/"));
    let mut positives = [0; 3];
    for case in 0..1_000 {
        let input = seeded::inputs(case);
        assert!(!inputs.contains(&input), "duplicate inputs at {case}");
        inputs.push(input);
        for query in ["distance", "overlap", "depth", "ray", "sweep"] {
            let row = rows.next().expect("five rows per seeded case");
            let answer = row
                .strip_prefix(&format!("seeded/{case:04}/{query} {query} "))
                .expect("ordered seeded query")
                .split_ascii_whitespace()
                .next()
                .expect("answer");
            match (query, answer) {
                ("overlap", "1") => positives[0] += 1,
                ("ray", "hit") => positives[1] += 1,
                ("sweep", "hit") => positives[2] += 1,
                ("overlap", "0") | ("ray" | "sweep", "miss") | ("distance" | "depth", _) => {}
                _ => panic!("unexpected answer in {row}"),
            }
        }
    }
    assert!(rows.next().is_none());
    for (query, count) in ["overlap", "ray", "sweep"].into_iter().zip(positives) {
        assert!(
            (20..=980).contains(&count),
            "{query}: {count} positive answers"
        );
    }
}
