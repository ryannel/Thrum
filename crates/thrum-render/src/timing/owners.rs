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
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ContributionOwners(Option<Arc<ContributionOwnersInner>>);

#[derive(Debug, PartialEq)]
struct ContributionOwnersInner {
    opaque: Option<PassOwners>,
    shadow: Option<PassOwners>,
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
        let stages = contribution.draw_stages();
        let draws_opaque = stages.contains(&crate::contribution::SceneDrawStage::Opaque);
        // `SceneContext::shadow` calls `draw_main_shadow` on every attached 3D drawing
        // contribution without checking `draw_stages()` (which defaults to `[Opaque]`).
        let draws_shadow = !stages.is_empty() || contribution.shadow_bounds().is_some();
        let secondary = contribution.secondary_views_enabled();
        let opaque = draws_opaque.then(|| contribution.pass_owners(ContributedPass::Opaque));
        let shadow = draws_shadow.then(|| contribution.pass_owners(ContributedPass::Shadow));
        Self(Some(Arc::new(ContributionOwnersInner {
            secondary_opaque: secondary.then(|| opaque.clone()).flatten(),
            secondary_shadow: secondary.then(|| shadow.clone()).flatten(),
            opaque,
            shadow,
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

    /// Resolve a fused pass from its actual active participants in one frame or declaration.
    pub(crate) fn resolve_fused(
        &self,
        role: FusedPassRole,
        has_synthetic: bool,
        has_inline_sky: bool,
        has_contribution: bool,
    ) -> PassOwners {
        let mut participants: Option<PassOwners> = None;
        let mut add = |owners: PassOwners| {
            participants = Some(match participants.take() {
                None => owners,
                Some(existing) => existing.union(&owners),
            });
        };
        if has_synthetic {
            add(PassOwners::system(RENDERER_SYSTEM));
        }
        if role == FusedPassRole::Opaque && has_inline_sky {
            add(PassOwners::system(SKY_SYSTEM));
        }
        if has_contribution && let Some(inner) = self.0.as_deref() {
            let contrib = match role {
                FusedPassRole::Opaque | FusedPassRole::AmbientReceiver => inner.opaque.as_ref(),
                FusedPassRole::Shadow => inner.shadow.as_ref(),
                FusedPassRole::SecondaryOpaque => inner.secondary_opaque.as_ref(),
                FusedPassRole::SecondaryShadow => inner.secondary_shadow.as_ref(),
            };
            if let Some(contrib) = contrib {
                add(contrib.clone());
            }
        }
        participants.unwrap_or_else(|| PassOwners::system(RENDERER_SYSTEM))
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
