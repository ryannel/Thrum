//! Coverage records carried by bake products so `LIGHTING` answers each contribution once (C08).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;

use crate::BakeError;
use crate::snapshot::validate_identifier;

/// Current schema version for serialized [`CoverageRecord`] JSON payloads.
pub const COVERAGE_SCHEMA_VERSION: u32 = 1;

/// Lighting mode requested by a scene.
///
/// Defaults to [`BakeMode::Dynamic`] so a scene that says nothing stays wholly dynamic.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum BakeMode {
    /// All direct and indirect lighting stays live. Nothing is covered by a bake product.
    #[default]
    Dynamic,
    /// Stable diffuse terms on static receivers are covered; direct diffuse requires explicit permission.
    Baked,
    /// Direct diffuse stays live even when permitted; only stable indirect diffuse is covered.
    Hybrid,
}

/// Diffuse light contribution term that a bake product may cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffuseTerm {
    /// Direct diffuse illumination from a source to a receiver.
    DirectDiffuse,
    /// Bounced (indirect) diffuse illumination from a source to a receiver.
    IndirectDiffuse,
}

/// Full lighting term classification used in eligibility and exclusion reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightTerm {
    /// Direct diffuse illumination.
    DirectDiffuse,
    /// Indirect (bounced) diffuse illumination.
    IndirectDiffuse,
    /// View-dependent specular highlights (never baked).
    SpecularHighlight,
    /// View-dependent reflections (never baked).
    Reflection,
}

impl From<DiffuseTerm> for LightTerm {
    fn from(term: DiffuseTerm) -> Self {
        match term {
            DiffuseTerm::DirectDiffuse => Self::DirectDiffuse,
            DiffuseTerm::IndirectDiffuse => Self::IndirectDiffuse,
        }
    }
}

/// Stability classification of a geometry/surface dependency along a transport path.
///
/// Defaults to [`DependencyStability::Unknown`], which is treated as dynamic.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DependencyStability {
    /// Geometry and surface response are declared static and unchanging.
    Static,
    /// Occluder can open or close (e.g. a door), even if currently closed.
    Openable,
    /// Occluder or surface can move.
    Movable,
    /// Surface can break or be destroyed, even before it breaks.
    Breakable,
    /// Surface changes procedurally, even before a change occurs.
    Procedural,
    /// Surface or occluder is driven by scripted changes.
    Scripted,
    /// Dependency stability is undeclared or unknown; treated as dynamic.
    #[default]
    Unknown,
}

/// Kind of light transport path recorded in a coverage entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathKind {
    /// Unbounced line-of-sight path from source to receiver.
    Direct,
    /// One or more diffuse bounces between source and receiver.
    IndirectBounce,
}

/// One transport path covered by a bake product.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TransportPath {
    /// Stable identifier of this path within the scene.
    pub path_id: String,
    /// Whether the path is direct or indirect bounce.
    pub kind: PathKind,
    /// Ordered identifiers of static surfaces or occluders the path depends on.
    pub dependency_ids: Vec<String>,
}

/// Structured reason why a `(receiver, source, term)` contribution stays live.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum ExclusionReason {
    /// Scene uses default or explicit dynamic lighting mode.
    DynamicMode,
    /// Hybrid mode keeps direct diffuse live even when direct diffuse is marked safe.
    HybridExcludesDirect,
    /// Scene did not explicitly mark direct diffuse safe to bake.
    DirectDiffuseNotPermitted,
    /// Highlights and reflections depend on the view and always stay live.
    ViewDependentSpecular,
    /// Light source is disabled and emits no light.
    SourceDisabled,
    /// Light source is declared movable (even if currently held still).
    MovableSource,
    /// Light source mobility is undeclared or unknown.
    UnknownSourceMobility,
    /// Light source has scripted changes (e.g. scripted emission or intensity).
    ScriptedSourceChange,
    /// Light source has procedural changes.
    ProceduralSourceChange,
    /// Light source can break.
    BreakableSource,
    /// Receiver is declared movable.
    MovableReceiver,
    /// Receiver mobility is undeclared or unknown.
    UnknownReceiverMobility,
    /// Receiver has scripted changes.
    ScriptedReceiverChange,
    /// Receiver has procedural changes.
    ProceduralReceiverChange,
    /// Receiver can break.
    BreakableReceiver,
    /// Receiver cannot cleanly separate live and baked terms, so it stays wholly dynamic.
    NonSeparableReceiver,
    /// A changing occluder or surface lies on the term's transport path.
    ChangingPathDependency {
        /// Identifier of the non-static dependency.
        dependency_id: String,
        /// Declared stability class that disqualifies the path.
        stability: DependencyStability,
    },
    /// An unknown or undeclared dependency lies on the term's transport path.
    UnknownPathDependency {
        /// Identifier of the unknown dependency.
        dependency_id: String,
    },
}

/// One diffuse contribution covered by a bake product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoveredContribution {
    /// Receiving surface identifier.
    pub receiver_id: String,
    /// Emitting source identifier.
    pub source_id: String,
    /// Covered diffuse term (`direct_diffuse` or `indirect_diffuse`).
    pub term: DiffuseTerm,
    /// Transport paths covered for this contribution.
    pub transport_paths: Vec<TransportPath>,
}

/// One excluded contribution with the reasons it stays live.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcludedContribution {
    /// Receiving surface identifier.
    pub receiver_id: String,
    /// Emitting source identifier.
    pub source_id: String,
    /// Excluded lighting term.
    pub term: LightTerm,
    /// Non-empty list of reasons this term is not covered by the bake.
    pub reasons: Vec<ExclusionReason>,
}

/// Coverage record carried alongside a bake product.
///
/// States, for one scene and lighting revision, which sources' direct and indirect diffuse terms
/// are held by the product for each receiver and along which transport paths, and why excluded
/// terms remain live.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageRecord {
    /// Schema version for forward-compatible deserialization.
    pub schema_version: u32,
    /// Logical scene identifier.
    pub scene_id: String,
    /// Hex-encoded BLAKE3 lighting revision this record binds to.
    pub lighting_revision: String,
    /// Requested bake mode that produced this record.
    pub mode: BakeMode,
    /// Whether the scene explicitly permitted baking direct diffuse light.
    pub direct_diffuse_safe: bool,
    /// Always `false`: baked products never claim highlights or reflections.
    pub covers_specular: bool,
    /// Sorted list of covered diffuse contributions.
    pub covered: Vec<CoveredContribution>,
    /// Sorted list of excluded contributions and their reasons.
    pub exclusions: Vec<ExcludedContribution>,
}

impl CoverageRecord {
    /// Validate invariants of a coverage record (for example after deserialization).
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] if identifiers, revision hex, specular invariant,
    /// or uniqueness of covered entries are violated.
    pub fn validate(&self) -> Result<(), BakeError> {
        if self.schema_version != COVERAGE_SCHEMA_VERSION {
            return Err(BakeError::InvalidInput(
                "unsupported coverage record schema_version",
            ));
        }
        validate_identifier(&self.scene_id)?;
        if ContentHash::from_hex(&self.lighting_revision).is_none() {
            return Err(BakeError::InvalidInput(
                "coverage record lighting_revision is not valid hex",
            ));
        }
        if self.covers_specular {
            return Err(BakeError::InvalidInput(
                "coverage record must never claim specular highlights or reflections",
            ));
        }
        let mut seen = BTreeSet::new();
        for entry in &self.covered {
            validate_identifier(&entry.receiver_id)?;
            validate_identifier(&entry.source_id)?;
            if !seen.insert((&entry.receiver_id, &entry.source_id, entry.term)) {
                return Err(BakeError::InvalidInput(
                    "duplicate covered contribution in coverage record",
                ));
            }
            if entry.transport_paths.is_empty() {
                return Err(BakeError::InvalidInput(
                    "covered contribution must record at least one transport path",
                ));
            }
        }
        for entry in &self.exclusions {
            validate_identifier(&entry.receiver_id)?;
            validate_identifier(&entry.source_id)?;
            if entry.reasons.is_empty() {
                return Err(BakeError::InvalidInput(
                    "excluded contribution must record at least one reason",
                ));
            }
        }
        Ok(())
    }

    /// Serialize this coverage record as deterministic pretty-printed JSON.
    ///
    /// # Errors
    /// Returns [`BakeError::InvalidInput`] if validation fails, or [`BakeError::Serialization`].
    pub fn to_json_pretty(&self) -> Result<String, BakeError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(BakeError::from)
    }

    /// Deserialize and validate a coverage record from JSON.
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] or [`BakeError::InvalidInput`] on invalid records.
    pub fn from_json(json: &str) -> Result<Self, BakeError> {
        let record: Self = serde_json::from_str(json)?;
        record.validate()?;
        Ok(record)
    }

    /// Returns `true` if the product covers the given diffuse term for `(receiver_id, source_id)`.
    #[must_use]
    pub fn covers(&self, receiver_id: &str, source_id: &str, term: DiffuseTerm) -> bool {
        self.covered
            .iter()
            .any(|c| c.receiver_id == receiver_id && c.source_id == source_id && c.term == term)
    }

    /// Returns `true` if the product covers `term` for `(receiver_id, source_id)`.
    ///
    /// Always returns `false` for [`LightTerm::SpecularHighlight`] and [`LightTerm::Reflection`].
    #[must_use]
    pub fn covers_light_term(&self, receiver_id: &str, source_id: &str, term: LightTerm) -> bool {
        match term {
            LightTerm::DirectDiffuse => {
                self.covers(receiver_id, source_id, DiffuseTerm::DirectDiffuse)
            }
            LightTerm::IndirectDiffuse => {
                self.covers(receiver_id, source_id, DiffuseTerm::IndirectDiffuse)
            }
            LightTerm::SpecularHighlight | LightTerm::Reflection => false,
        }
    }

    /// Return the covered contribution record for `(receiver_id, source_id, term)`, if covered.
    #[must_use]
    pub fn covered_entry(
        &self,
        receiver_id: &str,
        source_id: &str,
        term: DiffuseTerm,
    ) -> Option<&CoveredContribution> {
        self.covered
            .iter()
            .find(|c| c.receiver_id == receiver_id && c.source_id == source_id && c.term == term)
    }

    /// Return all covered diffuse contributions for `receiver_id`.
    #[must_use]
    pub fn covered_for_receiver(&self, receiver_id: &str) -> Vec<&CoveredContribution> {
        self.covered
            .iter()
            .filter(|c| c.receiver_id == receiver_id)
            .collect()
    }

    /// Return `true` when `receiver_id` has no covered terms and must stay wholly dynamic.
    #[must_use]
    pub fn receiver_is_wholly_dynamic(&self, receiver_id: &str) -> bool {
        !self.covered.iter().any(|c| c.receiver_id == receiver_id)
    }

    /// Return the recorded exclusion reasons for `(receiver_id, source_id, term)`.
    #[must_use]
    pub fn exclusion_reasons(
        &self,
        receiver_id: &str,
        source_id: &str,
        term: LightTerm,
    ) -> &[ExclusionReason] {
        self.exclusions
            .iter()
            .find(|e| e.receiver_id == receiver_id && e.source_id == source_id && e.term == term)
            .map_or(&[], |e| e.reasons.as_slice())
    }
}
