use std::collections::BTreeMap;

pub(crate) const FIXED: &str = include_str!("fixtures/fixed-vectors.txt");
const INPUTS: &str = include_str!("fixtures/fixed-inputs.txt");

#[test]
fn retained_fixed_words_match_and_a_changed_word_names_its_case() {
    let actual = sim3d_run::vector_rows();
    let actual = actual
        .find("fixed/")
        .map(|start| &actual[start..])
        .expect("fixed output");
    let (actual, _) = actual
        .split_once("move/")
        .expect("move output follows fixed");
    assert_eq!(difference(FIXED, actual), None);

    let id = "fixed/height/first-half";
    let original = format!("{id} height 3f800000");
    let changed = FIXED.replacen(&original, &format!("{id} height 3f800001"), 1);
    assert_eq!(
        difference(&changed, actual),
        Some((id, 1, Some("3f800001"), Some("3f800000")))
    );
}

pub(crate) type Difference<'a> = (&'a str, usize, Option<&'a str>, Option<&'a str>);

pub(crate) fn difference<'a>(expected: &'a str, actual: &'a str) -> Option<Difference<'a>> {
    let mut actual = actual.lines();
    for retained in expected.lines() {
        let answer = actual.next().unwrap_or_default();
        if retained == answer {
            continue;
        }
        let (id, fields) = retained.split_once(' ').expect("named vector");
        let mut wanted = fields.split_ascii_whitespace();
        let mut got = answer
            .strip_prefix(id)
            .unwrap_or_default()
            .split_ascii_whitespace();
        let mut word = 0;
        loop {
            let (a, b) = (wanted.next(), got.next());
            if a != b || a.is_none() {
                return Some((id, word, a, b));
            }
            word += 1;
        }
    }
    actual.next().map(|row| {
        (
            row.split_ascii_whitespace().next().expect("named vector"),
            0,
            None,
            Some(row),
        )
    })
}

#[test]
fn retained_inputs_and_answers_name_the_required_cases() {
    let mut answers = BTreeMap::new();
    let mut rows = FIXED.lines();
    for input in INPUTS.lines() {
        let (id, definition) = input.split_once(' ').expect("named input");
        let (answer_id, answer) = rows
            .next()
            .expect("each input has an answer")
            .split_once(' ')
            .expect("named answer");
        assert_eq!(id, answer_id);
        assert!(answers.insert(id, answer).is_none(), "duplicate case {id}");
        let mut fields = definition.split_ascii_whitespace();
        let operation = fields.next().expect("complete vector fixture");
        if ["mesh", "heightfield"].contains(&operation) {
            let input_bytes = fields.nth(1).expect("complete vector fixture");
            assert_eq!(
                answer.split_ascii_whitespace().nth(1),
                Some(input_bytes),
                "{id}"
            );
        }
    }
    assert!(rows.next().is_none(), "every answer has an input");
    let answer = |id: &str| {
        answers
            .get(id)
            .copied()
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    assert!(answer("fixed/mixed/mesh").starts_with("mesh 01000000"));
    assert!(answer("fixed/mixed/terrain").starts_with("heightfield 01000000"));
    assert_eq!(answer("fixed/mixed/box"), "box");
    let all = answer("fixed/mixed/ray-all")
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    let (hits, spare) = all[1..].as_chunks::<10>();
    assert_eq!(spare, [""; 0]);
    assert_eq!(
        hits.iter().map(|hit| (hit[0], hit[1])).collect::<Vec<_>>(),
        [
            ("0", "0"),
            ("0", "1"),
            ("2", "0"),
            ("2", "1"),
            ("1", "0"),
            ("1", "1"),
            ("3", "-")
        ]
    );
    assert_eq!(answer("fixed/mixed/no-layers"), "ray");
    for (name, count) in [
        ("mesh-only", 4),
        ("terrain-only", 2),
        ("box-only", 1),
        ("ray-first", 1),
    ] {
        assert_eq!(
            answer(&format!("fixed/mixed/{name}"))
                .split_ascii_whitespace()
                .count(),
            1 + count * 10
        );
    }
    assert_eq!(
        answer("fixed/mixed/overlap-ties")
            .split_ascii_whitespace()
            .count(),
        13
    );
    for (name, hits) in [("sweep-all", 7), ("sweep-first", 1), ("sweep-along", 5)] {
        assert_eq!(
            answer(&format!("fixed/mixed/{name}"))
                .split_ascii_whitespace()
                .count(),
            1 + hits * 10
        );
    }
    for (probe, word) in [
        ("first-half", "3f800000"),
        ("second-half", "40000000"),
        ("diagonal", "40000000"),
        ("outside", "none"),
        ("highest", "40c00000"),
    ] {
        assert_eq!(
            answer(&format!("fixed/height/{probe}")),
            format!("height {word}")
        );
    }
    for frame in ["origin", "corner"] {
        for kind in ["triangle", "box"] {
            for endpoint in ["flush", "limit"] {
                let hit = answer(&format!("fixed/endpoint/{frame}/{kind}-{endpoint}"));
                assert_eq!(
                    hit.split_ascii_whitespace().nth(3),
                    Some("3f800000"),
                    "{hit}"
                );
            }
            assert_eq!(
                answer(&format!("fixed/endpoint/{frame}/{kind}-miss")),
                "ray"
            );
        }
    }
    let closed = answer("fixed/gate/closed");
    assert_eq!(closed, answer("fixed/gate/restored"));
    assert_eq!(closed.split_ascii_whitespace().nth(4), Some("bf800000"));
    assert_eq!(answer("fixed/gate/open"), "ray");
    assert_eq!(
        answer("fixed/gate/moved").split_ascii_whitespace().nth(4),
        Some("40400000")
    );
}

#[test]
fn retained_box_ground_recovers_the_footprint_and_steep_face() {
    let answer = |name: &str| {
        let prefix = format!("fixed/box-ground/{name} ");
        FIXED
            .lines()
            .find_map(|row| row.strip_prefix(&prefix))
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    for (name, box_height, combined, piece) in [
        ("ledge-inside", "40402000", "40402000", "1"),
        ("ledge-edge", "40400000", "40400000", "1"),
        ("ledge-outside", "none", "c1200000", "0"),
        ("steep-below", "40800000", "40880000", "0"),
        ("steep-above", "40900000", "40900000", "1"),
    ] {
        assert_eq!(answer(name), format!("height {box_height}"), "{name}");
        assert_eq!(
            answer(&format!("{name}-combined")),
            format!("height {combined}"),
            "{name}"
        );
        for length in ["short", "long"] {
            let fields: Vec<_> = answer(&format!("{name}-{length}"))
                .split_ascii_whitespace()
                .collect();
            assert_eq!(fields[1], piece, "{name} {length}");
            assert_eq!(fields[5], combined, "{name} {length}");
        }
    }
}

#[test]
fn retained_solid_edges_hit_at_both_lengths_and_miss_one_word_outside() {
    let answer = |name: &str| {
        let prefix = format!("fixed/solid-edge/{name} ");
        FIXED
            .lines()
            .find_map(|row| row.strip_prefix(&prefix))
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    for (case, inside, edge, short_edge) in [
        ("exact", "3e520000", "3e4c0000", "3e4cccc0"),
        ("scaled", "c114d000", "c114d000", "c114cccc"),
    ] {
        for (probe, box_height, combined, piece) in [
            ("inside", inside, inside, "1"),
            ("edge", edge, edge, "1"),
            ("outside", "none", "c1200000", "0"),
        ] {
            let name = format!("{case}/{probe}");
            assert_eq!(
                answer(&format!("{name}-box")),
                format!("height {box_height}")
            );
            assert_eq!(
                answer(&format!("{name}-combined")),
                format!("height {combined}")
            );
            for length in ["short", "long"] {
                let row = answer(&format!("{name}-{length}"));
                let fields: Vec<_> = row.split_ascii_whitespace().collect();
                assert_eq!(fields.len(), 11, "{name} {length}");
                assert_eq!(fields[1], piece, "{name} {length}");
                if length == "long" || probe == "outside" {
                    assert_eq!(fields[5], combined, "{name} {length}");
                } else if probe == "edge" {
                    assert_eq!(fields[5], short_edge, "{name} {length}");
                }
            }
        }
    }
}
