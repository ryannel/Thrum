//! What a scene's description names, held against what the scene declares, before the game starts.
//!
//! A name the scene never declared would otherwise do nothing for the whole of play.

use std::any::{Any, TypeId};

use crate::{Error, PhaseType, Result};

use super::{Definition, Duration, Expiry, PhaseDefinition, SceneNames};
use crate::rule::access::Signature;

pub(crate) mod kind;
pub(crate) mod together;
pub(crate) mod unread;

/// What a phase name says that no scene can hear.
const PHASE: &str = "T0219";

/// The phases one scene goes through: one type, and every value of it the scene can be in.
#[derive(Default)]
pub(crate) struct Phases {
    /// The type the scene's first phase named.
    pub(crate) kind: Option<TypeId>,
    /// Every value of that type which takes no fields.
    pub(crate) plain: Vec<crate::runtime::ValueRef>,
}

/// Every rule and condition of a scene, with what each reads and writes.
fn rules_and_signatures(scene: &Definition) -> Vec<(&'static str, &Signature)> {
    let phases = scene.phases.iter();
    let rules = scene
        .main
        .iter()
        .map(|(_, rule)| rule)
        .chain(&scene.enter)
        .chain(&scene.exit)
        .chain(phases.clone().flat_map(PhaseDefinition::rules));
    let mut all = Vec::new();
    for rule in rules {
        all.push((rule.invoke.name, &rule.invoke.signature));
        for condition in &rule.conditions {
            all.push((condition.name, &condition.signature));
        }
    }
    for phase in phases {
        if let Some(Duration::Read(read)) = &phase.duration {
            all.push((read.name, &read.signature));
        }
    }
    if let Some((_, spawn)) = &scene.player_spawn {
        all.push((spawn.name, &spawn.signature));
    }
    for deal in &scene.deals {
        all.push((deal.0.name, &deal.0.signature));
    }
    all
}

fn signatures(scene: &Definition) -> impl Iterator<Item = &Signature> {
    rules_and_signatures(scene)
        .into_iter()
        .map(|(_, signature)| signature)
}

/// The name a refusal gives a scene.
pub(crate) fn named(label: &'static str) -> &'static str {
    // A scene that no type names is the only one of its game.
    match label {
        "()" => "the game's one scene",
        label => label,
    }
}

/// A type's own name, without the modules it is in.
pub(crate) fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// A phase as its writer spells it: `Stage::Play`, or `Wave(3)` for a struct.
pub(crate) fn spelled(kind: &str, value: &str) -> String {
    let kind = short(kind);
    let fields = value.strip_prefix(kind);
    if fields.is_some_and(|rest| rest.is_empty() || rest.starts_with(['(', ' '])) {
        value.to_owned()
    } else {
        format!("{kind}::{value}")
    }
}

/// Refuse a move to a phase the running scene doesn't have.
pub(crate) fn unknown_phase<P: PhaseType>(
    phase: &P,
    call: &str,
    scene: Option<&SceneNames>,
) -> Error {
    let kind = crate::names::type_name::<P>();
    let value = spelled(kind, &format!("{phase:?}"));
    let has_phases = scene.is_some_and(|scene| {
        scene
            .phase_values
            .first()
            .is_some_and(|known| known.id() == TypeId::of::<P>())
    });
    if has_phases {
        Error::refused(
            PHASE,
            format!("phase.{call}({value})"),
            "the scene never declares that phase",
            format!("Declare it in the scene with scene.phase({value})."),
        )
    } else {
        Error::refused(
            PHASE,
            format!("phase.{call}({value})"),
            format!("the scene has no phases of type {}", short(kind)),
            format!(
                "Name its first phase in the scene with scene.phases({}::..).",
                short(kind)
            ),
        )
    }
}

/// Refuse a function that reads a phase its scene never goes through.
pub(crate) fn no_phase(rule: &str, parameter: &str, kind: &str) -> Error {
    let kind = short(kind);
    Error::refused(
        PHASE,
        format!("{rule}, {parameter}"),
        format!("the scene has no phases of type {kind}"),
        format!("Name the scene's first phase with scene.phases({kind}::..)."),
    )
}

/// Declare the phases a scene need not spell out, then refuse the ones it names and never enters.
pub(super) fn phases(definition: &mut Definition) -> Result {
    let scene = named(definition.label);
    for value in std::mem::take(&mut definition.known_phases.plain) {
        if !definition
            .phase_values
            .iter()
            .any(|known| known.equals(value.as_ref()))
        {
            definition.phase_values.push(value);
            definition.phases.push(PhaseDefinition::default());
        }
    }
    let kind = definition.known_phases.kind;
    if let Some(stray) = definition
        .phase_values
        .iter()
        .find(|value| Some(value.id()) != kind)
    {
        let value = spelled(stray.name(), &stray.describe());
        let first = definition
            .first_phase
            .map(|first| &definition.phase_values[first]);
        return Err(first.map_or_else(
            || {
                Error::refused(
                    PHASE,
                    scene,
                    format!(
                        "the scene describes phase {value}, and never says which phase it starts in"
                    ),
                    format!("Add scene.phases({value}), naming the first phase."),
                )
            },
            |first| {
                Error::refused(
                    PHASE,
                    scene,
                    format!(
                        "the scene starts in a phase of type {}, so it is never in phase {value}",
                        short(first.name())
                    ),
                    "Make every phase of one scene a value of one type.",
                )
            },
        ));
    }
    for (value, phase) in definition.phase_values.iter().zip(&definition.phases) {
        if phase.duration.is_some() || phase.expiry.is_none() {
            continue;
        }
        let value = spelled(value.name(), &value.describe());
        let call = match phase.expiry {
            Some(Expiry::Phase(_)) => "then",
            _ => "then_run",
        };
        return Err(Error::refused(
            "T0220",
            scene,
            format!("phase {value} says .{call}(..), and never how long the phase lasts"),
            format!(
                "Say its length first: scene.phase({value}).lasts(seconds(3)).{call}(..). To leave it from a rule instead, use phase.go_to(..)."
            ),
        ));
    }
    rules(definition, scene)
}

/// Refuse a frame function that reads what its scene never provides.
///
/// Its first picture would say so, and `thrum check` draws none.
pub(crate) fn frames(
    program: &super::Program,
    scene: usize,
    frames: &[crate::frame::FrameCallback],
    global: &[TypeId],
) -> Result {
    use crate::frame::NeedKind;
    let running = &program.names().0[scene];
    for frame in frames {
        for need in frame.needs.iter().filter(|need| !need.optional) {
            match need.kind {
                NeedKind::Event
                | NeedKind::Offer
                | NeedKind::Flat
                | NeedKind::Deep
                | NeedKind::Pointer
                | NeedKind::Content
                | NeedKind::Actions(_) => {}
                NeedKind::Phase => {
                    let first = running.phase_values.first();
                    if first.is_none_or(|first| first.id() != need.id) {
                        return Err(no_phase(frame.name, "Phase", need.name));
                    }
                }
                NeedKind::Resource => {
                    let provided = need.id == running.id
                        || global.contains(&need.id)
                        || program
                            .scene_resources(scene)
                            .iter()
                            .any(|value| value.id() == need.id);
                    if !provided {
                        return Err(Error::refused(
                            "T0201",
                            format!("{}, Res", frame.name),
                            format!("resource {} has no provider", need.name),
                            "Register it with scene.resource(..) or Game::resource(..).",
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Refuse a rule that waits for a phase the scene is never in.
fn rules(definition: &Definition, scene: &str) -> Result {
    let declared: Vec<&dyn Any> = definition
        .phase_values
        .iter()
        .map(|value| value.any())
        .collect();
    let in_phases = definition.phases.iter().flat_map(PhaseDefinition::rules);
    let all = definition
        .main
        .iter()
        .map(|(_, rule)| rule)
        .chain(&definition.enter)
        .chain(&definition.exit)
        .chain(in_phases);
    for rule in all {
        let Some((kind, value)) = rule
            .phases
            .iter()
            .find_map(|phases| phases.missing(&declared))
        else {
            continue;
        };
        let value = spelled(kind, &value);
        let rule = format!("{scene}, {}", rule.invoke.name);
        return Err(match definition.phase_values.first() {
            None => Error::refused(
                PHASE,
                rule,
                format!("the rule runs .during({value}), and the scene has no phases"),
                format!("Add scene.phases({value}), naming the phase the scene starts in."),
            ),
            Some(first) if first.name() != kind => Error::refused(
                PHASE,
                rule,
                format!(
                    "the rule runs .during({value}), and the scene's phases are of type {}",
                    short(first.name())
                ),
                format!("Name a phase of type {}.", short(first.name())),
            ),
            Some(_) => Error::refused(
                PHASE,
                rule,
                format!("the rule runs .during({value}), and the scene never declares that phase"),
                format!("Declare it in the scene with scene.phase({value})."),
            ),
        });
    }
    Ok(())
}
