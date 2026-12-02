use std::collections::HashSet;

use super::{ALPHABET, normalize, unique, unique_with};

#[test]
fn thousand_live_codes_and_a_forced_collision() {
    let mut live = HashSet::new();
    for _ in 0..1_000 {
        let code = unique(|code| live.contains(code)).expect("OS entropy");
        assert!(code.iter().all(|byte| ALPHABET.contains(byte)));
        assert_eq!(
            normalize(std::str::from_utf8(&code).expect("ASCII")),
            Some(code)
        );
        assert!(live.insert(code));
    }
    let mut attempts = [*b"ABCDEFGH", *b"J2345678"].into_iter();
    assert_eq!(
        unique_with(|| attempts.next().ok_or(()), |code| code == b"ABCDEFGH"),
        Ok(*b"J2345678"),
    );
}
