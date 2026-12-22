//! Scene lighting eligibility evaluation from explicit declarations (no static inference).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;

use crate::BakeError;
use crate::coverage::{
    BakeMode, COVERAGE_SCHEMA_VERSION, CoverageRecord, CoveredContribution, DependencyStability,
    DiffuseTerm, ExcludedContribution, ExclusionReason, LightTerm, PathKind, TransportPath,
};
use crate::snapshot::validate_identifier;

/// Declared mobility of a light source or receiver.
///
/// Defaults to [`Mobility::Unknown`]: only explicitly declared [`Mobility::Static`] is eligible.
/// A movable object that stood still for any number of frames remains [`Mobility::Movable`].
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Mobility {
    /// Explicitly declared static; transform does not change during play.
    Static,
    /// Declared movable; never inferred static even if currently stationary.
    Movable,
    /// Mobility is undeclared or unknown; treated as dynamic.
    #[default]
    Unknown,
}

/// Kind of light source declared in a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Point, spot, or area lamp.
    Lamp,
    /// Emissive material or glowing panel.
    EmissiveSurface,
    /// Directional Sun light.
    Sun,
}

/// Whether a receiver can cleanly separate covered baked terms from live dynamic terms.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TermSeparation {
    /// Receiver can sample covered diffuse terms from a bake while gathering uncovered terms live.
    #[default]
    Separable,
    /// Receiver cannot cleanly split live and covered terms and must stay wholly dynamic.
    CannotSeparate,
}

/// Explicit scene policy for baking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneBakePolicy {
    /// Requested lighting mode (defaults to [`BakeMode::Dynamic`]).
    pub mode: BakeMode,
    /// Whether direct diffuse lighting is explicitly marked safe to bake (defaults to `false`).
    pub direct_diffuse_safe: bool,
}

/// Declared light source in a scene.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent explicit scene eligibility flags"
)]
pub struct LightSourceDecl {
    /// Stable source identifier.
    pub id: String,
    /// Source category (lamp, emissive surface, or Sun).
    pub kind: SourceKind,
    /// Declared mobility (only [`Mobility::Static`] is eligible).
    pub mobility: Mobility,
    /// Whether the source is currently enabled.
    pub enabled: bool,
    /// True if emission, colour, intensity, or transform changes via script.
    pub scripted_change: bool,
    /// True if the source changes procedurally.
    pub procedural_change: bool,
    /// True if the source can break.
    pub breakable: bool,
}

impl LightSourceDecl {
    /// Create a static, enabled source with no scripted, procedural, or breakable flags.
    pub fn static_source(id: impl Into<String>, kind: SourceKind) -> Self {
        Self {
            id: id.into(),
            kind,
            mobility: Mobility::Static,
            enabled: true,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
        }
    }

    /// Create a movable, enabled source.
    pub fn movable_source(id: impl Into<String>, kind: SourceKind) -> Self {
        Self {
            id: id.into(),
            kind,
            mobility: Mobility::Movable,
            enabled: true,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
        }
    }
}

/// Declared receiving surface in a scene.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiverDecl {
    /// Stable receiver identifier.
    pub id: String,
    /// Declared mobility (defaults to [`Mobility::Unknown`]).
    pub mobility: Mobility,
    /// True if the receiver changes via script.
    pub scripted_change: bool,
    /// True if the receiver changes procedurally.
    pub procedural_change: bool,
    /// True if the receiver can break.
    pub breakable: bool,
    /// Whether the receiver can cleanly separate live and baked terms.
    pub term_separation: TermSeparation,
}

impl ReceiverDecl {
    /// Create a static, separable receiver with no dynamic flags.
    pub fn static_receiver(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            mobility: Mobility::Static,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
            term_separation: TermSeparation::Separable,
        }
    }

    /// Create a movable receiver.
    pub fn movable_receiver(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            mobility: Mobility::Movable,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
            term_separation: TermSeparation::Separable,
        }
    }

    /// Create a receiver whose mobility is unknown.
    pub fn unknown_mobility_receiver(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            mobility: Mobility::Unknown,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
            term_separation: TermSeparation::Separable,
        }
    }
}

/// Declared occluder or intermediate bounce surface referenced by transport paths.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathDependencyDecl {
    /// Stable identifier of the occluder or surface.
    pub id: String,
    /// Declared stability class of this geometry.
    pub stability: DependencyStability,
}

/// Declared transport path connecting a source to a receiver for one diffuse term.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportPathDecl {
    /// Stable path identifier.
    pub path_id: String,
    /// Target receiver identifier.
    pub receiver_id: String,
    /// Emitting source identifier.
    pub source_id: String,
    /// Diffuse term carried by this path.
    pub term: DiffuseTerm,
    /// Path kind (`direct` or `indirect_bounce`).
    pub kind: PathKind,
    /// Ordered identifiers of geometry/surface dependencies along this path.
    pub dependency_ids: Vec<String>,
}

/// Complete scene lighting declaration evaluated to produce a [`CoverageRecord`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneLightingDecl {
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded BLAKE3 lighting revision of the scene snapshot.
    pub lighting_revision: String,
    /// Bake mode and direct-diffuse permission policy.
    pub policy: SceneBakePolicy,
    /// Declared light sources.
    pub sources: Vec<LightSourceDecl>,
    /// Declared receivers.
    pub receivers: Vec<ReceiverDecl>,
    /// Declared occluders and bounce surfaces referenced by transport paths.
    pub dependencies: Vec<PathDependencyDecl>,
    /// Declared transport paths for specific `(receiver, source, term)` tuples.
    pub transport_paths: Vec<TransportPathDecl>,
}

impl SceneLightingDecl {
    /// Create a scene declaration with default policy ([`BakeMode::Dynamic`], direct diffuse unsafe).
    pub fn new(scene_id: impl Into<String>, lighting_revision: ContentHash) -> Self {
        Self {
            scene_id: scene_id.into(),
            lighting_revision: lighting_revision.to_hex(),
            policy: SceneBakePolicy::default(),
            sources: Vec::new(),
            receivers: Vec::new(),
            dependencies: Vec::new(),
            transport_paths: Vec::new(),
        }
    }
}

/// Evaluate a scene's explicit declarations and produce its deterministic [`CoverageRecord`].
///
/// Rules enforced (C08 / LIGHT-BAKING mechanism 2):
/// - Default and explicit [`BakeMode::Dynamic`] cover nothing.
/// - [`BakeMode::Baked`] covers eligible `DirectDiffuse` only when `direct_diffuse_safe` is `true`,
///   and covers eligible `IndirectDiffuse`.
/// - [`BakeMode::Hybrid`] covers only eligible `IndirectDiffuse`, even when `direct_diffuse_safe` is `true`.
/// - Specular highlights and reflections are never covered in any mode.
/// - Unknown mobility, movable objects (even if held still), scripted/procedural changes, breakable
///   objects, and changing or unknown path dependencies exclude the affected terms with reasons.
/// - A receiver with [`TermSeparation::CannotSeparate`] has no coverage and stays wholly dynamic.
///
/// # Errors
/// Returns [`BakeError::InvalidInput`] if scene identifiers, revision hex, or duplicate IDs are invalid.
pub fn evaluate_eligibility(scene: &SceneLightingDecl) -> Result<CoverageRecord, BakeError> {
    validate_identifier(&scene.scene_id)?;
    if ContentHash::from_hex(&scene.lighting_revision).is_none() {
        return Err(BakeError::InvalidInput(
            "scene lighting_revision must be valid hex",
        ));
    }

    let mut source_ids = BTreeSet::new();
    for source in &scene.sources {
        validate_identifier(&source.id)?;
        if !source_ids.insert(source.id.as_str()) {
            return Err(BakeError::InvalidInput("duplicate light source id"));
        }
    }

    let mut receiver_ids = BTreeSet::new();
    for receiver in &scene.receivers {
        validate_identifier(&receiver.id)?;
        if !receiver_ids.insert(receiver.id.as_str()) {
            return Err(BakeError::InvalidInput("duplicate receiver id"));
        }
    }

    let mut deps_by_id: BTreeMap<&str, DependencyStability> = BTreeMap::new();
    for dep in &scene.dependencies {
        validate_identifier(&dep.id)?;
        if deps_by_id.insert(dep.id.as_str(), dep.stability).is_some() {
            return Err(BakeError::InvalidInput("duplicate path dependency id"));
        }
    }

    let mut paths_by_key: BTreeMap<(&str, &str, DiffuseTerm), Vec<&TransportPathDecl>> =
        BTreeMap::new();
    for path in &scene.transport_paths {
        validate_identifier(&path.path_id)?;
        validate_identifier(&path.receiver_id)?;
        validate_identifier(&path.source_id)?;
        paths_by_key
            .entry((
                path.receiver_id.as_str(),
                path.source_id.as_str(),
                path.term,
            ))
            .or_default()
            .push(path);
    }

    let mut sorted_receivers: Vec<&ReceiverDecl> = scene.receivers.iter().collect();
    sorted_receivers.sort_by(|a, b| a.id.cmp(&b.id));

    let mut sorted_sources: Vec<&LightSourceDecl> = scene.sources.iter().collect();
    sorted_sources.sort_by(|a, b| a.id.cmp(&b.id));

    let mut covered = Vec::new();
    let mut exclusions = Vec::new();

    for receiver in &sorted_receivers {
        let receiver_reasons = receiver_exclusion_reasons(receiver);

        for source in &sorted_sources {
            let source_reasons = source_exclusion_reasons(source);

            for term in [DiffuseTerm::DirectDiffuse, DiffuseTerm::IndirectDiffuse] {
                let mut reasons = Vec::new();
                push_mode_reasons(scene.policy, term, &mut reasons);
                reasons.extend(receiver_reasons.iter().cloned());
                reasons.extend(source_reasons.iter().cloned());

                let declared_paths =
                    paths_by_key.get(&(receiver.id.as_str(), source.id.as_str(), term));
                if let Some(paths) = declared_paths {
                    for path in paths {
                        for dep_id in &path.dependency_ids {
                            match deps_by_id.get(dep_id.as_str()).copied() {
                                Some(DependencyStability::Static) => {}
                                Some(DependencyStability::Unknown) | None => {
                                    reasons.push(ExclusionReason::UnknownPathDependency {
                                        dependency_id: dep_id.clone(),
                                    });
                                }
                                Some(stability) => {
                                    reasons.push(ExclusionReason::ChangingPathDependency {
                                        dependency_id: dep_id.clone(),
                                        stability,
                                    });
                                }
                            }
                        }
                    }
                }

                dedup_reasons(&mut reasons);

                if reasons.is_empty() {
                    let transport_paths = match declared_paths {
                        Some(paths) if !paths.is_empty() => {
                            let mut out: Vec<TransportPath> = paths
                                .iter()
                                .map(|p| TransportPath {
                                    path_id: p.path_id.clone(),
                                    kind: p.kind,
                                    dependency_ids: p.dependency_ids.clone(),
                                })
                                .collect();
                            out.sort();
                            out
                        }
                        _ => vec![canonical_default_path(&source.id, &receiver.id, term)],
                    };
                    covered.push(CoveredContribution {
                        receiver_id: receiver.id.clone(),
                        source_id: source.id.clone(),
                        term,
                        transport_paths,
                    });
                } else {
                    exclusions.push(ExcludedContribution {
                        receiver_id: receiver.id.clone(),
                        source_id: source.id.clone(),
                        term: term.into(),
                        reasons,
                    });
                }
            }

            // View-dependent terms are never covered in any mode.
            for view_term in [LightTerm::SpecularHighlight, LightTerm::Reflection] {
                exclusions.push(ExcludedContribution {
                    receiver_id: receiver.id.clone(),
                    source_id: source.id.clone(),
                    term: view_term,
                    reasons: vec![ExclusionReason::ViewDependentSpecular],
                });
            }
        }
    }

    let record = CoverageRecord {
        schema_version: COVERAGE_SCHEMA_VERSION,
        scene_id: scene.scene_id.clone(),
        lighting_revision: scene.lighting_revision.clone(),
        mode: scene.policy.mode,
        direct_diffuse_safe: scene.policy.direct_diffuse_safe,
        covers_specular: false,
        covered,
        exclusions,
    };
    record.validate()?;
    Ok(record)
}

fn push_mode_reasons(
    policy: SceneBakePolicy,
    term: DiffuseTerm,
    reasons: &mut Vec<ExclusionReason>,
) {
    match policy.mode {
        BakeMode::Dynamic => reasons.push(ExclusionReason::DynamicMode),
        BakeMode::Hybrid => {
            if term == DiffuseTerm::DirectDiffuse {
                reasons.push(ExclusionReason::HybridExcludesDirect);
            }
        }
        BakeMode::Baked => {
            if term == DiffuseTerm::DirectDiffuse && !policy.direct_diffuse_safe {
                reasons.push(ExclusionReason::DirectDiffuseNotPermitted);
            }
        }
    }
}

fn receiver_exclusion_reasons(receiver: &ReceiverDecl) -> Vec<ExclusionReason> {
    let mut reasons = Vec::new();
    match receiver.mobility {
        Mobility::Static => {}
        Mobility::Movable => reasons.push(ExclusionReason::MovableReceiver),
        Mobility::Unknown => reasons.push(ExclusionReason::UnknownReceiverMobility),
    }
    if receiver.scripted_change {
        reasons.push(ExclusionReason::ScriptedReceiverChange);
    }
    if receiver.procedural_change {
        reasons.push(ExclusionReason::ProceduralReceiverChange);
    }
    if receiver.breakable {
        reasons.push(ExclusionReason::BreakableReceiver);
    }
    if receiver.term_separation == TermSeparation::CannotSeparate {
        reasons.push(ExclusionReason::NonSeparableReceiver);
    }
    reasons
}

fn source_exclusion_reasons(source: &LightSourceDecl) -> Vec<ExclusionReason> {
    let mut reasons = Vec::new();
    if !source.enabled {
        reasons.push(ExclusionReason::SourceDisabled);
    }
    match source.mobility {
        Mobility::Static => {}
        Mobility::Movable => reasons.push(ExclusionReason::MovableSource),
        Mobility::Unknown => reasons.push(ExclusionReason::UnknownSourceMobility),
    }
    if source.scripted_change {
        reasons.push(ExclusionReason::ScriptedSourceChange);
    }
    if source.procedural_change {
        reasons.push(ExclusionReason::ProceduralSourceChange);
    }
    if source.breakable {
        reasons.push(ExclusionReason::BreakableSource);
    }
    reasons
}

fn canonical_default_path(source_id: &str, receiver_id: &str, term: DiffuseTerm) -> TransportPath {
    match term {
        DiffuseTerm::DirectDiffuse => TransportPath {
            path_id: format!("{source_id}_to_{receiver_id}_direct"),
            kind: PathKind::Direct,
            dependency_ids: Vec::new(),
        },
        DiffuseTerm::IndirectDiffuse => TransportPath {
            path_id: format!("{source_id}_to_{receiver_id}_indirect"),
            kind: PathKind::IndirectBounce,
            dependency_ids: Vec::new(),
        },
    }
}

fn dedup_reasons(reasons: &mut Vec<ExclusionReason>) {
    let mut seen = BTreeSet::new();
    reasons.retain(|r| seen.insert(r.clone()));
}
