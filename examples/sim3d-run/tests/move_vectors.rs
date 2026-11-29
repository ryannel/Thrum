use crate::fixed_vectors::difference;

pub(crate) const MOVE: &str = include_str!("fixtures/move-vectors.txt");

#[test]
fn complete_move_words_match_and_a_changed_word_names_its_case() {
    let actual = sim3d_run::vector_rows();
    let start = actual.find("move/").expect("move family");
    let actual = &actual[start..];
    assert_eq!(difference(MOVE, actual), None);

    let case = "move/sphere/slide";
    let original = MOVE.lines().find(|line| line.starts_with(case)).unwrap();
    let (prefix, word) = original.rsplit_once(' ').unwrap();
    let changed = MOVE.replacen(original, &format!("{prefix} badword"), 1);
    let last_word = original.split_ascii_whitespace().count() - 2;
    assert_eq!(
        difference(&changed, actual),
        Some((case, last_word, Some("badword"), Some(word)))
    );
}

#[test]
fn required_move_cases_are_present_and_unique() {
    let retained: Vec<_> = MOVE
        .lines()
        .map(|row| row.split_once(' ').unwrap().0)
        .collect();
    assert_eq!(
        retained,
        [
            "move/sphere/slide",
            "move/capsule/stop",
            "move/capsule/crease-level-index",
            "move/sphere/deep-start",
            "move/cuboid/seam-origin",
            "move/cuboid/seam-corner",
            "move/cuboid/climb",
            "move/cuboid/refused-step",
            "move/cuboid/snap",
        ]
    );
}
