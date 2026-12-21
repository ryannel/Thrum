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

    /// No participating systems: a contributor that records no work in this pass.
    ///
    /// Acts as the identity element for [`Self::union`], so a non-participating contributor
    /// neither adds a false system nor poisons a fused pass with an unknown owner.
    #[must_use]
    pub fn none() -> Self {
        Self {
            systems: Arc::from([]),
            unknown: false,
        }
    }

    /// The pass recorded only the named systems' work. An empty list is [`Self::none`].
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
        let unknown = unknown || overflow;
        Self {
            systems: Arc::from(names),
            unknown,
        }
    }

    /// The participants of both sets: a fused pass records each one's work.
    /// [`Self::none`] is the identity element.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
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

    /// Whether this set represents no participation (neither named systems nor unknown).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty() && !self.unknown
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
    /// The contribution's casters fused into the Sun shadow and horizon-height passes.
    Shadow,
    /// The contribution's draws fused into the ambient receiver raster pass.
    AmbientReceiver,
    /// The contribution's draws fused into a secondary view's opaque pass.
    SecondaryOpaque,
    /// The contribution's casters fused into a secondary view's Sun shadow pass.
    SecondaryShadow,
    /// The `contribution upload` copy pass.
    Upload,
    /// The `contribution compute` pass.
    Compute,
    /// One simulate pass of its effect graph, by index.
    Effect(usize),
    /// One pass after opaque of its effect graph, by index.
    AfterOpaque(usize),
}

/// Renderer pass whose draws can be shared with inline sky or a scene contribution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FusedPassRole {
    /// Main forward opaque pass (synthetic geometry, optional inline sky, opaque contribution).
    Opaque,
    /// Main Sun shadow cascades and horizon heights (synthetic casters, shadow contribution).
    Shadow,
    /// Ambient receiver raster pass (synthetic geometry, opaque contribution).
    AmbientReceiver,
    /// Secondary view opaque pass (synthetic geometry, secondary-enabled opaque contribution).
    SecondaryOpaque,
    /// Secondary view Sun shadow pass (synthetic casters, secondary-enabled shadow contribution).
    SecondaryShadow,
}

/// Scene-level non-contribution participants present in a prepared graph.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ScenePassContext {
    /// Whether the renderer's own synthetic instances or bucket route draw in this scene.
    pub(crate) has_synthetic_geometry: bool,
    /// Whether the atmosphere draws inline inside `PassKey::Opaque`.
    pub(crate) has_inline_sky: bool,
}

/// The owners of every pass a contribution adds to, or fuses into, a scene's graph, taken once
/// when its effect graph is prepared. Stored behind an optional `Arc` so cloning is `O(1)` and
/// empty scenes keep `ContributionOwners` at pointer size.
#[derive(Clone, Debug, Default)]
pub(crate) struct ContributionOwners(Option<Arc<ContributionOwnersInner>>);

#[derive(Debug)]
struct ContributionOwnersInner {
    opaque: Option<PassOwners>,
    shadow: Option<PassOwners>,
    ambient_receiver: Option<PassOwners>,
    secondary_opaque: Option<PassOwners>,
    secondary_shadow: Option<PassOwners>,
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
        let non_empty = |owners: PassOwners| (!owners.is_empty()).then_some(owners);
        let secondary = contribution.secondary_views_enabled();
        Self(Some(Arc::new(ContributionOwnersInner {
            opaque: non_empty(contribution.pass_owners(ContributedPass::Opaque)),
            shadow: non_empty(contribution.pass_owners(ContributedPass::Shadow)),
            ambient_receiver: non_empty(contribution.pass_owners(ContributedPass::AmbientReceiver)),
            secondary_opaque: secondary
                .then(|| contribution.pass_owners(ContributedPass::SecondaryOpaque))
                .and_then(non_empty),
            secondary_shadow: secondary
                .then(|| contribution.pass_owners(ContributedPass::SecondaryShadow))
                .and_then(non_empty),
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

    /// The owners of a declared pass: its contribution's for a contributed pass, the actual
    /// participating systems for a fused draw, and `declared` otherwise.
    pub(crate) fn resolve(
        &self,
        key: crate::pass_key::PassKey,
        declared: &PassOwners,
        scene: ScenePassContext,
    ) -> PassOwners {
        if let Some(inner) = self.0.as_deref()
            && let Some(owners) = inner.contributed(key)
        {
            return owners;
        }
        // The identity continuation records contributed draws alone.
        let scene = if key == crate::pass_key::PassKey::ForwardIdentity {
            ScenePassContext::default()
        } else {
            scene
        };
        if let Some(role) = key.fused_role() {
            return self.resolve_fused(
                role,
                scene.has_synthetic_geometry,
                scene.has_inline_sky,
                true,
            );
        }
        declared.clone()
    }

    /// Whether both are the same prepared set, compared without reading the names.
    fn same_storage(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        }
    }

    /// Resolve a fused pass from its actual active participants in one frame or declaration.
    pub(crate) fn resolve_fused(
        &self,
        role: FusedPassRole,
        has_synthetic: bool,
        has_inline_sky: bool,
        has_contribution: bool,
    ) -> PassOwners {
        let contrib = if has_contribution {
            self.0.as_deref().and_then(|inner| match role {
                FusedPassRole::Opaque => inner.opaque.as_ref(),
                FusedPassRole::Shadow => inner.shadow.as_ref(),
                FusedPassRole::AmbientReceiver => inner.ambient_receiver.as_ref(),
                FusedPassRole::SecondaryOpaque => inner.secondary_opaque.as_ref(),
                FusedPassRole::SecondaryShadow => inner.secondary_shadow.as_ref(),
            })
        } else {
            None
        };
        Self::combine_fused(role, has_synthetic, has_inline_sky, contrib)
    }

    /// Resolve a fused pass using a live per-frame contributor owner set (for example shadow
    /// passes filtered to members whose `shadow_bounds()` is `Some` on this frame).
    pub(crate) fn resolve_fused_live(
        role: FusedPassRole,
        has_synthetic: bool,
        has_inline_sky: bool,
        live_contrib: Option<&PassOwners>,
    ) -> PassOwners {
        let contrib = live_contrib.filter(|owners| !owners.is_empty());
        Self::combine_fused(role, has_synthetic, has_inline_sky, contrib)
    }

    fn combine_fused(
        role: FusedPassRole,
        has_synthetic: bool,
        has_inline_sky: bool,
        contrib: Option<&PassOwners>,
    ) -> PassOwners {
        let mut participants = PassOwners::none();
        if has_synthetic {
            participants = participants.union(&PassOwners::system(RENDERER_SYSTEM));
        }
        if role == FusedPassRole::Opaque && has_inline_sky {
            participants = participants.union(&PassOwners::system(SKY_SYSTEM));
        }
        if let Some(contrib) = contrib {
            participants = participants.union(contrib);
        }
        if participants.is_empty() {
            PassOwners::system(RENDERER_SYSTEM)
        } else {
            participants
        }
    }
}

/// The systems of each pass a timing batch reserves, resolved from the pass's key and the scene
/// being recorded. The compiled graph holds none of this. Each key resolves once for a scene, so
/// a static scene reserves its slots without allocating.
#[derive(Debug, Default)]
pub(crate) struct TimedOwners {
    contribution: ContributionOwners,
    scene: ScenePassContext,
    /// Resolved passes in ascending key order.
    resolved: Vec<(crate::pass_key::PassKey, PassOwners)>,
    unknown: PassOwners,
}

impl TimedOwners {
    /// Take the scene whose passes are reserved next, dropping another scene's owners.
    pub(crate) fn time_scene(
        &mut self,
        contribution: &ContributionOwners,
        scene: ScenePassContext,
    ) {
        if self.scene != scene || !self.contribution.same_storage(contribution) {
            self.contribution = contribution.clone();
            self.scene = scene;
            self.resolved.clear();
        }
    }

    /// The systems that record the pass declared with `key`; unknown for a pass without one.
    pub(crate) fn of(&mut self, key: Option<crate::pass_key::PassKey>) -> &PassOwners {
        let Some(key) = key else {
            return &self.unknown;
        };
        let index = match self.resolved.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => index,
            Err(index) => {
                let owners = self.contribution.resolve(key, &key.owners(), self.scene);
                self.resolved.insert(index, (key, owners));
                index
            }
        };
        &self.resolved[index].1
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
