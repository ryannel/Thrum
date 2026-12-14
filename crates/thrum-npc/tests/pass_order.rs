//! WP10.6: Standard order of the nine NPC passes as data and validation against it.

use thrum_npc::{Pass, PassEntry, PassNeed, PassOrderError, STANDARD_ORDER, check_pass_order};

#[test]
fn standard_order_lists_all_nine_passes_with_needs_and_reasons() {
    let expected = [
        (Pass::Tiers, "tiers", None),
        (Pass::Neighbours, "neighbours", Some(PassNeed::Group)),
        (Pass::Senses, "senses", Some(PassNeed::Senses)),
        (Pass::Think, "think", Some(PassNeed::Choice)),
        (Pass::Act, "act", Some(PassNeed::Routine)),
        (Pass::Routes, "routes", None),
        (Pass::Steer, "steer", None),
        (Pass::Avoid, "avoid", Some(PassNeed::Avoidance)),
        (Pass::Walk, "walk", None),
    ];
    assert_eq!(STANDARD_ORDER.len(), expected.len());
    for (i, &(pass, name, need)) in expected.iter().enumerate() {
        let spec = &STANDARD_ORDER[i];
        assert_eq!(spec.pass, pass);
        assert_eq!(spec.name, name);
        assert_eq!(spec.needed_by, need);
        assert_ne!(spec.early_reason, "");
        assert_eq!(spec.after.len(), i);
    }
}

#[test]
fn standard_order_and_valid_subsets_are_accepted() {
    let full: Vec<PassEntry> = STANDARD_ORDER
        .iter()
        .map(|s| PassEntry::new(s.pass))
        .collect();
    let all_needs = [
        PassNeed::Group,
        PassNeed::Avoidance,
        PassNeed::Senses,
        PassNeed::Choice,
        PassNeed::Routine,
    ];
    assert_eq!(check_pass_order(&full, &all_needs), Ok(()));

    // Leaving out passes that no declared thing needs is accepted.
    let minimal = [
        PassEntry::new(Pass::Neighbours),
        PassEntry::new(Pass::Think),
        PassEntry::new(Pass::Act),
        PassEntry::new(Pass::Steer),
        PassEntry::new(Pass::Walk),
    ];
    assert_eq!(
        check_pass_order(
            &minimal,
            &[PassNeed::Group, PassNeed::Choice, PassNeed::Routine]
        ),
        Ok(())
    );
    assert_eq!(check_pass_order(&[], &[]), Ok(()));
}

#[test]
fn every_swapped_neighbouring_pair_is_refused_unless_marked_on_purpose() {
    for i in 0..(STANDARD_ORDER.len() - 1) {
        let earlier = STANDARD_ORDER[i].pass;
        let later = STANDARD_ORDER[i + 1].pass;
        let mut swapped: Vec<PassEntry> = STANDARD_ORDER
            .iter()
            .map(|s| PassEntry::new(s.pass))
            .collect();
        swapped.swap(i, i + 1);
        let err = check_pass_order(&swapped, &[]).expect_err("swapped pair must be refused");
        assert_eq!(
            err,
            PassOrderError::OutOfOrder {
                earlier,
                later,
                reason: later.spec().early_reason,
            }
        );
        let msg = err.to_string();
        assert!(msg.contains(earlier.name()), "{msg}");
        assert!(msg.contains(later.name()), "{msg}");
        assert!(msg.contains(later.spec().early_reason), "{msg}");

        // Marking the later pass as placed on purpose makes the swapped pair accepted.
        swapped[i] = PassEntry::on_purpose(later);
        assert_eq!(check_pass_order(&swapped, &[]), Ok(()));
    }
}

#[test]
fn missing_needed_pass_and_duplicate_pass_are_refused() {
    for need in [
        PassNeed::Group,
        PassNeed::Avoidance,
        PassNeed::Senses,
        PassNeed::Choice,
        PassNeed::Routine,
    ] {
        let missing = need.pass();
        let list: Vec<PassEntry> = STANDARD_ORDER
            .iter()
            .filter(|s| s.pass != missing)
            .map(|s| PassEntry::new(s.pass))
            .collect();
        let err = check_pass_order(&list, &[need]).expect_err("missing pass must be refused");
        assert_eq!(
            err,
            PassOrderError::Missing {
                need,
                pass: missing
            }
        );
        let msg = err.to_string();
        assert!(msg.contains(need.name()), "{msg}");
        assert!(msg.contains(missing.name()), "{msg}");
    }

    let dup = [
        PassEntry::new(Pass::Think),
        PassEntry::new(Pass::Act),
        PassEntry::new(Pass::Think),
    ];
    assert_eq!(
        check_pass_order(&dup, &[]),
        Err(PassOrderError::Duplicate { pass: Pass::Think })
    );
}
