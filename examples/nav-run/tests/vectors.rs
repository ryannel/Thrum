//! The retained vectors, reproduced bit for bit, and tiles built on real
//! threads equal to tiles built on one.

const RETAINED: &str = include_str!("fixtures/nav-vectors.txt");

#[test]
fn retained_vectors_match() {
    let actual = nav_run::vector_rows();
    assert_eq!(first_difference(RETAINED, &actual), None);
    for family in ["tile/", "query/", "change/", "walk/"] {
        assert!(
            RETAINED.lines().any(|row| row.starts_with(family)),
            "no {family} vectors"
        );
    }
}

#[test]
fn a_changed_word_names_its_vector() {
    let actual = nav_run::vector_rows();
    let (first, rest) = RETAINED.split_once('\n').expect("a retained vector");
    let (prefix, word) = first.rsplit_once(' ').expect("a result word");
    let changed = format!("{prefix} {word}0\n{rest}");
    let id = first.split_ascii_whitespace().next().expect("an ID");
    assert_eq!(first_difference(&changed, &actual).as_deref(), Some(id));
}

#[test]
fn tiles_built_on_any_number_of_threads_are_the_same_bytes() {
    for (seed, agent) in [(3, nav_run::example_agent()), (5, nav_run::small_agent())] {
        let reference = nav_run::threaded_tiles(agent, 1, 0);
        assert!(reference.len() >= 9);
        for (workers, order) in [(2, seed), (4, seed + 1), (8, seed + 2)] {
            assert_eq!(nav_run::threaded_tiles(agent, workers, order), reference);
        }
    }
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
