//! The systems whose work one timed pass records: a bounded set of system names taken from the
//! pass's declaration, kept with the pass's timing slot through completion. A pass whose
//! declaration names no system, or more systems than the bound, carries an unknown participant;
//! a reader charges its time to no system rather than guessing one from its name or bucket.

use std::sync::Arc;

/// The renderer's own frame work: culling, shadows, lighting, temporal and tone stages, the
/// renderer's own scene draws and presentation.
pub const RENDERER_SYSTEM: &str = "renderer";
/// The atmosphere, its charts, the stars and the air's Sun shadow.
pub const SKY_SYSTEM: &str = "sky";
/// The 2D scene's sprite draw and its lights.
pub const SPRITES_SYSTEM: &str = "sprites";
/// The interface stage drawn over the scene.
pub const INTERFACE_SYSTEM: &str = "interface";

/// Most systems one pass names. A declaration naming more keeps the first and marks the set
/// as having an unknown participant, so no participant is silently dropped.
pub const MAX_PASS_OWNERS: usize = 8;

/// The systems that recorded one pass's work.
///
/// Cloning shares the declaration's storage, so a static graph's timing slots take their owners
/// without allocating.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PassOwners {
    /// Distinct system names in ascending order.
    systems: Arc<[Arc<str>]>,
    /// A participant whose system is not named.
    unknown: bool,
}

impl Default for PassOwners {
    fn default() -> Self {
        Self::unknown()
    }
}

impl PassOwners {
    /// A pass whose declaration names no system.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            systems: Arc::from([]),
            unknown: true,
        }
    }

    /// The pass recorded only the named systems' work. An empty list is an unknown owner.
    #[must_use]
    pub fn of<S: AsRef<str>>(systems: impl IntoIterator<Item = S>) -> Self {
        Self::from_parts(systems, false)
    }

    /// One system's pass.
    #[must_use]
    pub fn system(name: &str) -> Self {
        Self::of([name])
    }

    fn from_parts<S: AsRef<str>>(systems: impl IntoIterator<Item = S>, unknown: bool) -> Self {
        let mut names: Vec<Arc<str>> = systems
            .into_iter()
            .map(|name| Arc::from(name.as_ref()))
            .filter(|name: &Arc<str>| !name.is_empty())
            .collect();
        names.sort();
        names.dedup();
        let overflow = names.len() > MAX_PASS_OWNERS;
        names.truncate(MAX_PASS_OWNERS);
        let unknown = unknown || overflow || names.is_empty();
        Self {
            systems: Arc::from(names),
            unknown,
        }
    }

    /// The participants of both sets: a fused pass records each one's work.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        if self.unknown == other.unknown && self.systems == other.systems {
            return self.clone();
        }
        // An unknown participant on either side of a fusion stays unknown.
        Self::from_parts(
            self.systems
                .iter()
                .chain(other.systems.iter())
                .map(AsRef::<str>::as_ref),
            self.unknown || other.unknown,
        )
    }

    /// Named systems, ascending, distinct.
    #[must_use]
    pub fn systems(&self) -> &[Arc<str>] {
        &self.systems
    }

    /// Whether some participant of the pass is not named.
    #[must_use]
    pub fn has_unknown(&self) -> bool {
        self.unknown
    }

    /// Whether this is the same shared set, compared without reading the names.
    pub(crate) fn same_storage(&self, other: &Self) -> bool {
        self.unknown == other.unknown && Arc::ptr_eq(&self.systems, &other.systems)
    }
}

/// A contributed pass, as the renderer asks its contribution who recorded it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContributedPass {
    /// The contribution's draws fused into the forward opaque pass.
    Opaque,
    /// The contribution's casters fused into the Sun shadow passes.
    Shadow,
    /// The `contribution upload` copy pass.
    Upload,
    /// The `contribution compute` pass.
    Compute,
    /// One simulate pass of its effect graph, by index.
    Effect(usize),
    /// One pass after opaque of its effect graph, by index.
    AfterOpaque(usize),
}

/// The owners of every pass a contribution adds to, or fuses into, a scene's graph, taken once
/// when its effect graph is prepared. Stored behind an optional `Arc` so cloning is `O(1)` and
/// empty scenes keep `ContributionOwners` at pointer size.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ContributionOwners(Option<Arc<ContributionOwnersInner>>);

#[derive(Debug, PartialEq)]
struct ContributionOwnersInner {
    opaque: Option<PassOwners>,
    shadow: Option<PassOwners>,
    upload: Option<PassOwners>,
    compute: Option<PassOwners>,
    effects: Vec<PassOwners>,
    after_opaque: Vec<PassOwners>,
}

impl ContributionOwners {
    /// Ask `contribution` for the owners of each pass its prepared `graph` declares.
    pub(crate) fn of(
        contribution: &dyn crate::contribution::SceneContribution,
        graph: &crate::contribution::EffectGraph,
    ) -> Self {
        let stages = contribution.draw_stages();
        let draws = |stage| stages.contains(&stage);
        Self(Some(Arc::new(ContributionOwnersInner {
            opaque: draws(crate::contribution::SceneDrawStage::Opaque)
                .then(|| contribution.pass_owners(ContributedPass::Opaque)),
            shadow: draws(crate::contribution::SceneDrawStage::Shadow)
                .then(|| contribution.pass_owners(ContributedPass::Shadow)),
            upload: Some(contribution.pass_owners(ContributedPass::Upload)),
            compute: Some(contribution.pass_owners(ContributedPass::Compute)),
            effects: (0..graph.passes.len())
                .map(|index| contribution.pass_owners(ContributedPass::Effect(index)))
                .collect(),
            after_opaque: (0..graph.after_opaque.len())
                .map(|index| contribution.pass_owners(ContributedPass::AfterOpaque(index)))
                .collect(),
        })))
    }

    /// The owners of a declared pass: its contribution's for a contributed pass, the renderer's
    /// and its contributors' for a fused draw, and `declared` otherwise.
    pub(crate) fn resolve(
        &self,
        key: crate::pass_key::PassKey,
        declared: &PassOwners,
    ) -> PassOwners {
        let Some(inner) = self.0.as_deref() else {
            return declared.clone();
        };
        if let Some(owners) = inner.contributed(key) {
            return owners;
        }
        let fused = match key.fused_stage() {
            Some(crate::contribution::SceneDrawStage::Opaque) => inner.opaque.as_ref(),
            Some(crate::contribution::SceneDrawStage::Shadow) => inner.shadow.as_ref(),
            None => None,
        };
        fused.map_or_else(|| declared.clone(), |fused| declared.union(fused))
    }
}

impl ContributionOwnersInner {
    /// The owners of a contributed pass by its key, or `None` for a key the renderer owns.
    fn contributed(&self, key: crate::pass_key::PassKey) -> Option<PassOwners> {
        use crate::pass_key::PassKey;
        let indexed = |owners: &[PassOwners], index: u32| {
            usize::try_from(index)
                .ok()
                .and_then(|index| owners.get(index))
                .cloned()
                .unwrap_or_default()
        };
        match key {
            PassKey::ContributionUpload => Some(self.upload.clone().unwrap_or_default()),
            PassKey::ContributionCompute => Some(self.compute.clone().unwrap_or_default()),
            PassKey::Effect(index) => Some(indexed(&self.effects, index)),
            PassKey::AfterOpaque(index) => Some(indexed(&self.after_opaque, index)),
            _ => None,
        }
    }
}
