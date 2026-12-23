//! A rule that only enables, disables or moves an entity changes which queries
//! match it without staging a world edit. The overlap check (`T0303`) must
//! still run before the next rule, or that rule is lent `&mut T` and `&T` to
//! one component.
#![expect(
    clippy::needless_pass_by_value,
    reason = "the SDK hands rules their declared parameters by value"
)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use thrum::prelude::*;

#[derive(Component)]
struct Health(u32);

/// Carried instead of `Health` by the controls' entities.
#[derive(Component)]
struct Plain;

/// The entity rule A acts on.
#[derive(Component)]
struct Target;

/// The parent rule A enables, or moves the target under.
#[derive(Component)]
struct Holder;

/// Staged by rule B so the runtime's own barrier follows it.
#[derive(Component)]
struct Seen;

const CASES: usize = 8;
static RAN: [AtomicBool; CASES] = [const { AtomicBool::new(false) }; CASES];

/// Rule B for cases (1) to (3) and (6): its queries overlap once an entity
/// with `Health` is enabled. With `STAGES`, it stages a world edit.
fn alias_enabled<const CASE: usize, const STAGES: bool>(
    mut entities: Entities<'_>,
    mut write: Query<'_, &mut Health>,
    read: Query<'_, &Health, WithDisabled>,
) {
    RAN[CASE].store(true, Ordering::SeqCst);
    for health in &mut write {
        health.0 += read.count();
    }
    if STAGES {
        entities.spawn((Seen,));
    }
}

/// Rule B for cases (4) and (5): its queries overlap once an entity with
/// `Health` is disabled.
fn alias_disabled<const CASE: usize>(
    mut entities: Entities<'_>,
    mut write: Query<'_, &mut Health, Disabled>,
    read: Query<'_, &Health, WithDisabled>,
) {
    RAN[CASE].store(true, Ordering::SeqCst);
    for health in &mut write {
        health.0 += read.count();
    }
    entities.spawn((Seen,));
}

// Rule A in each case makes exactly one edit of the family tree, once, and
// stages no world edit: no entity here has a transform to preserve.

fn enable_target(
    mut entities: Entities<'_>,
    sleeping: Query<'_, Entity, (With<Target>, Disabled)>,
) {
    if let Some(target) = sleeping.iter().next() {
        assert!(entities.enable(target));
    }
}

fn enable_holder(
    mut entities: Entities<'_>,
    sleeping: Query<'_, Entity, (With<Holder>, Disabled)>,
) {
    if let Some(holder) = sleeping.iter().next() {
        assert!(entities.enable(holder));
    }
}

fn release_target(mut entities: Entities<'_>, hidden: Query<'_, Entity, (With<Target>, Disabled)>) {
    if let Some(target) = hidden.iter().next() {
        entities.detach(target).keep_world();
    }
}

fn disable_target(mut entities: Entities<'_>, awake: Query<'_, Entity, With<Target>>) {
    if let Some(target) = awake.iter().next() {
        assert!(entities.disable(target));
    }
}

fn stow_target(
    mut entities: Entities<'_>,
    awake: Query<'_, Entity, With<Target>>,
    holder: Query<'_, Entity, (With<Holder>, WithDisabled)>,
) {
    if let Some(target) = awake.iter().next() {
        let holder = holder.iter().next().expect("the scene spawns a holder");
        entities.attach(target).to(holder).keep_world();
    }
}

/// How the scene's entry lays out the target: carrying `Health`, or `Plain`
/// for the control.
#[derive(Clone, Copy)]
enum Layout {
    /// A target spawned from a tuple and disabled in the same rule.
    Disabled,
    /// A target under a disabled holder.
    UnderDisabled,
    /// An enabled target and a disabled holder beside it.
    BesideDisabled,
    /// An enabled target alone.
    Enabled,
}

fn enter(layout: Layout, health: bool) -> impl Fn(Entities<'_>) + Send + Sync + Copy + 'static {
    move |mut entities: Entities<'_>| {
        let target = if health {
            entities.spawn((Health(8), Target))
        } else {
            entities.spawn((Plain, Target))
        };
        match layout {
            Layout::Disabled => {
                entities.disable(target);
            }
            Layout::UnderDisabled => {
                let holder = entities.spawn((Holder,));
                entities.attach(target).to(holder).keep_world();
                entities.disable(holder);
            }
            Layout::BesideDisabled => {
                let holder = entities.spawn((Holder,));
                entities.disable(holder);
            }
            Layout::Enabled => {}
        }
    }
}

fn build<M>(
    name: &str,
    layout: Layout,
    health: bool,
    rules: impl Rules<M> + 'static,
) -> Result<thrum::TestGame> {
    let enter = enter(layout, health);
    Game::new(name)
        .component::<Health>()
        .component::<Plain>()
        .component::<Target>()
        .component::<Holder>()
        .component::<Seen>()
        .scene(move |scene: &mut Scene| {
            scene.on_enter(enter);
            scene.rules(rules);
        })
        .test()
}

/// The case's game refuses its tick with `T0303`, naming rule B and `Health`,
/// before rule B is called; the control with `Plain` commits it.
fn refused<M, N>(
    case: usize,
    rule_b: &str,
    layout: Layout,
    rules: impl Rules<M> + 'static,
    control: impl Rules<N> + 'static,
) -> Result {
    let mut game = build(rule_b, layout, true, rules)?;
    RAN[case].store(false, Ordering::SeqCst);
    let before = game.digest();
    let error = game
        .step()
        .expect_err("rule A's family edit makes rule B's queries overlap");
    let text = error.to_string();
    assert_eq!(error.code(), "T0303", "{text}");
    for part in [rule_b, "Health", "disjoint"] {
        assert!(text.contains(part), "missing {part:?} in {text}");
    }
    assert!(
        !RAN[case].load(Ordering::SeqCst),
        "rule B ran with overlapping queries"
    );
    assert_eq!(game.digest(), before);
    assert_eq!(game.count::<With<Seen>>(), 0);

    let mut control = build(rule_b, layout, false, control)?;
    control.step()?;
    assert!(
        RAN[case].load(Ordering::SeqCst),
        "the control's rule B runs"
    );
    control.step()?;
    Ok(())
}

#[test]
fn family_overlap_after_enabling_a_tuple_spawned_disabled_entity() -> Result {
    refused(
        1,
        "alias_enabled",
        Layout::Disabled,
        (enable_target, alias_enabled::<1, true>),
        (enable_target, alias_enabled::<1, true>),
    )
}

#[test]
fn family_overlap_after_enabling_a_disabled_parent() -> Result {
    refused(
        2,
        "alias_enabled",
        Layout::UnderDisabled,
        (enable_holder, alias_enabled::<2, true>),
        (enable_holder, alias_enabled::<2, true>),
    )
}

#[test]
fn family_overlap_after_moving_out_from_under_a_disabled_parent() -> Result {
    refused(
        3,
        "alias_enabled",
        Layout::UnderDisabled,
        (release_target, alias_enabled::<3, true>),
        (release_target, alias_enabled::<3, true>),
    )
}

#[test]
fn family_overlap_after_disabling_an_enabled_entity() -> Result {
    refused(
        4,
        "alias_disabled",
        Layout::Enabled,
        (disable_target, alias_disabled::<4>),
        (disable_target, alias_disabled::<4>),
    )
}

#[test]
fn family_overlap_after_moving_under_a_disabled_parent() -> Result {
    refused(
        5,
        "alias_disabled",
        Layout::BesideDisabled,
        (stow_target, alias_disabled::<5>),
        (stow_target, alias_disabled::<5>),
    )
}

#[test]
fn family_overlap_when_no_later_rule_stages_a_world_edit() -> Result {
    refused(
        6,
        "alias_enabled",
        Layout::Disabled,
        (enable_target, alias_enabled::<6, false>),
        (enable_target, alias_enabled::<6, false>),
    )
}

/// When the enabling rule ends the tick, the change is checked in that tick:
/// the next tick starts with no record of which entities changed.
#[test]
fn family_overlap_when_the_changing_rule_ends_the_tick() -> Result {
    let mut game = build(
        "alias_enabled",
        Layout::Disabled,
        true,
        (alias_enabled::<7, false>, enable_target),
    )?;
    let before = game.digest();
    let error = game
        .step()
        .expect_err("rule A's family edit makes rule B's queries overlap");
    let text = error.to_string();
    assert_eq!(error.code(), "T0303", "{text}");
    assert!(text.contains("alias_enabled"), "{text}");
    assert_eq!(game.digest(), before);
    let mut control = game_control()?;
    control.step()?;
    control.step()?;
    Ok(())
}

fn game_control() -> Result<thrum::TestGame> {
    build(
        "alias_enabled",
        Layout::Disabled,
        false,
        (alias_enabled::<7, false>, enable_target),
    )
}

// A control rule runs once per player inside one step, before the runtime's
// barrier. When one player's call enables an entity, the next player's call
// is refused before it is lent its queries, whether or not the first call
// also staged a world edit.

const PLAYERS: usize = 4;
static GO: [AtomicBool; PLAYERS] = [const { AtomicBool::new(false) }; PLAYERS];
static CALLS: [AtomicU32; PLAYERS] = [const { AtomicU32::new(0) }; PLAYERS];
static ALIASED: [AtomicU32; PLAYERS] = [const { AtomicU32::new(0) }; PLAYERS];

fn control_enable<const CASE: usize, const STAGES: bool>(
    mut entities: Entities<'_>,
    mut write: Query<'_, &mut Health>,
    read: Query<'_, &Health, WithDisabled>,
    sleeping: Query<'_, Entity, (With<Target>, Disabled)>,
) {
    if !GO[CASE].load(Ordering::SeqCst) {
        return;
    }
    CALLS[CASE].fetch_add(1, Ordering::SeqCst);
    if write.iter().count() > 0 {
        ALIASED[CASE].fetch_add(1, Ordering::SeqCst);
    }
    for health in &mut write {
        health.0 += read.count();
    }
    if let Some(target) = sleeping.iter().next() {
        assert!(entities.enable(target));
        if STAGES {
            entities.spawn((Seen,));
        }
    }
}

/// Three seated players share `control_enable`; the target carries `Health`
/// or, for the control, `Plain`.
fn control_game<const CASE: usize, const STAGES: bool>(health: bool) -> Result<thrum::TestGame> {
    let enter = enter(Layout::Disabled, health);
    GO[CASE].store(false, Ordering::SeqCst);
    let mut game = Game::new("control family overlap")
        .component::<Health>()
        .component::<Plain>()
        .component::<Target>()
        .component::<Seen>()
        .scene(move |scene: &mut Scene| {
            scene.on_enter(enter);
            scene
                .players()
                .spawn(|| (Plain,))
                .control(control_enable::<CASE, STAGES>);
        })
        .test()?;
    // The test game seats its first player itself.
    game.join()?;
    game.add_bot()?;
    game.step_ticks(2)?;
    assert_eq!(game.players().iter().count(), 3);
    CALLS[CASE].store(0, Ordering::SeqCst);
    ALIASED[CASE].store(0, Ordering::SeqCst);
    GO[CASE].store(true, Ordering::SeqCst);
    Ok(game)
}

fn control_refused<const CASE: usize, const STAGES: bool>() -> Result {
    let mut game = control_game::<CASE, STAGES>(true)?;
    let before = game.digest();
    let error = game
        .step()
        .expect_err("the first player's call makes the next call's queries overlap");
    let text = error.to_string();
    assert_eq!(error.code(), "T0303", "{text}");
    for part in ["control_enable", "Health", "disjoint"] {
        assert!(text.contains(part), "missing {part:?} in {text}");
    }
    assert_eq!(
        CALLS[CASE].load(Ordering::SeqCst),
        1,
        "a later player's call ran"
    );
    assert_eq!(ALIASED[CASE].load(Ordering::SeqCst), 0);
    assert_eq!(game.digest(), before);

    let mut control = control_game::<CASE, STAGES>(false)?;
    control.step()?;
    assert_eq!(
        CALLS[CASE].load(Ordering::SeqCst),
        3,
        "every player's call runs"
    );
    control.step()?;
    Ok(())
}

#[test]
fn family_overlap_in_a_control_rule_after_an_enable_and_a_staged_spawn() -> Result {
    control_refused::<1, true>()
}

#[test]
fn family_overlap_in_a_control_rule_after_an_enable_alone() -> Result {
    control_refused::<2, false>()
}

/// A rule that removes `Health` and enables the entity in one call stages a
/// world edit; the next rule meets the edited world, where nothing overlaps,
/// so the tick commits.
#[test]
fn family_overlap_is_judged_on_the_world_the_next_rule_meets() -> Result {
    fn remove_and_enable(
        mut entities: Entities<'_>,
        sleeping: Query<'_, Entity, (With<Target>, Disabled)>,
    ) {
        if let Some(target) = sleeping.iter().next() {
            entities.remove::<Health>(target);
            assert!(entities.enable(target));
        }
    }
    let mut game = build(
        "alias_enabled",
        Layout::Disabled,
        true,
        (remove_and_enable, alias_enabled::<7, false>),
    )?;
    RAN[7].store(false, Ordering::SeqCst);
    game.step()?;
    assert!(RAN[7].load(Ordering::SeqCst), "rule B runs");
    assert_eq!(game.count::<With<Health>>(), 0);
    game.step()?;
    Ok(())
}
