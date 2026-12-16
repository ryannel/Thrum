//! WP11.5: The standard order's data lets a game's rule be tied directly before or after a pass.

use thrum_npc::{
    Pass, PassEntry, PassNeed, PassOrderError, PassTieSide, RuleTie, STANDARD_ORDER, ScheduleItem,
    build_pass_schedule, check_pass_order, check_pass_schedule,
};

#[test]
fn standard_order_with_tied_rules_is_accepted() {
    let passes: Vec<Pass> = STANDARD_ORDER.iter().map(|s| s.pass).collect();
    let ties = [
        RuleTie::after("awareness", Pass::Senses),
        RuleTie::after("pack_plan", Pass::Think),
        RuleTie::before("corner_copy", Pass::Steer),
    ];
    let schedule = build_pass_schedule(&passes, &ties).expect("build schedule");
    let declared = [
        PassNeed::Group,
        PassNeed::Senses,
        PassNeed::Choice,
        PassNeed::Routine,
        PassNeed::Avoidance,
    ];
    assert_eq!(check_pass_schedule(&schedule, &declared, &ties), Ok(()));
}

#[test]
fn omitting_unneeded_passes_keeps_tied_rules_beside_their_passes() {
    // Leave out Tiers, Neighbours, Avoid (none declared).
    let passes = [
        Pass::Senses,
        Pass::Think,
        Pass::Act,
        Pass::Routes,
        Pass::Steer,
        Pass::Walk,
    ];
    let ties = [
        RuleTie::after("awareness", Pass::Senses),
        RuleTie::after("pack_plan", Pass::Think),
        RuleTie::before("corner_copy", Pass::Steer),
    ];
    let schedule = build_pass_schedule(&passes, &ties).expect("build reduced schedule");
    let declared = [PassNeed::Senses, PassNeed::Choice, PassNeed::Routine];
    assert_eq!(check_pass_schedule(&schedule, &declared, &ties), Ok(()));
}

#[test]
fn rule_tied_to_missing_pass_is_refused_naming_both() {
    let passes = [Pass::Think, Pass::Act, Pass::Steer, Pass::Walk];
    let ties = [RuleTie::after("awareness", Pass::Senses)];

    let err = build_pass_schedule(&passes, &ties).expect_err("missing pass refused");
    assert_eq!(
        err,
        PassOrderError::TiedPassMissing {
            rule: "awareness",
            pass: Pass::Senses,
        }
    );
    let msg = err.to_string();
    assert!(msg.contains("awareness") && msg.contains("senses"), "{msg}");

    let items = [
        ScheduleItem::pass(Pass::Think),
        ScheduleItem::rule("awareness"),
        ScheduleItem::pass(Pass::Act),
    ];
    let err2 = check_pass_schedule(&items, &[], &ties).expect_err("missing pass refused");
    assert_eq!(
        err2,
        PassOrderError::TiedPassMissing {
            rule: "awareness",
            pass: Pass::Senses,
        }
    );
}

#[test]
fn tied_rule_not_directly_beside_its_pass_is_refused_naming_both() {
    let ties = [RuleTie::after("awareness", Pass::Senses)];
    // Placed after Think instead of directly after Senses.
    let items = [
        ScheduleItem::pass(Pass::Senses),
        ScheduleItem::pass(Pass::Think),
        ScheduleItem::rule("awareness"),
        ScheduleItem::pass(Pass::Act),
    ];
    let err = check_pass_schedule(&items, &[], &ties).expect_err("displaced rule refused");
    assert_eq!(
        err,
        PassOrderError::RuleNotBesidePass {
            rule: "awareness",
            pass: Pass::Senses,
            side: PassTieSide::After,
        }
    );
    let msg = err.to_string();
    assert!(msg.contains("awareness") && msg.contains("senses"), "{msg}");

    // Placed on the wrong side (before Senses instead of after).
    let wrong_side = [
        ScheduleItem::rule("awareness"),
        ScheduleItem::pass(Pass::Senses),
        ScheduleItem::pass(Pass::Think),
    ];
    let err_side = check_pass_schedule(&wrong_side, &[], &ties).expect_err("wrong side refused");
    assert_eq!(
        err_side,
        PassOrderError::RuleNotBesidePass {
            rule: "awareness",
            pass: Pass::Senses,
            side: PassTieSide::After,
        }
    );
}

#[test]
fn wp10_6_cases_unchanged() {
    let standard: Vec<PassEntry> = STANDARD_ORDER
        .iter()
        .map(|s| PassEntry::new(s.pass))
        .collect();
    assert_eq!(
        check_pass_order(
            &standard,
            &[
                PassNeed::Group,
                PassNeed::Senses,
                PassNeed::Choice,
                PassNeed::Routine,
                PassNeed::Avoidance,
            ]
        ),
        Ok(())
    );
    let swapped = [PassEntry::new(Pass::Avoid), PassEntry::new(Pass::Steer)];
    assert!(matches!(
        check_pass_order(&swapped, &[]),
        Err(PassOrderError::OutOfOrder {
            earlier: Pass::Steer,
            later: Pass::Avoid,
            ..
        })
    ));
}
