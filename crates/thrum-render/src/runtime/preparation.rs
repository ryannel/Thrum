//! One preparation body for initial and replacement scene resources.

use super::{
    CaptureLimits, DeferredFrameTiming, FrameError, FrameSlot, FrameTimingBatch, IN_FLIGHT,
    SlotState, submitted_capture::validate_capture_budget,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::contribution::ContributionCandidate;
use crate::contribution::SceneContribution;
use crate::{
    capabilities::{DeviceCapabilities, RayStructureSelection},
    contribution::ContributionPasses,
    present::{SurfacePresenter, SurfaceProfile},
    solid::Solid,
    sprite::{PreparedSprites, SpriteTarget, interface::SpriteInputs},
    synthetic::{
        CaptureSource, ForwardObservationRequest, ForwardObservationSelection, FrameLighting,
        OffscreenTarget, PreparedSynthetic, RetainedRayMeshes, SceneTimingLayout, SyntheticScene,
        SyntheticTargetInputs, select_forward_observation_for_capabilities,
    },
    timing::{GpuTimings, TimingRecords},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct PreparedScene<R = PreparedRenderer, S = Vec<FrameSlot>> {
    pub(super) prepared: R,
    pub(super) slots: S,
}

/// Rebuild the contribution against the supplied scene and its exact layouts.
/// A new slot set is needed only when the graph or secondary views changed.
pub(super) fn rebuild_3d_contribution(
    prepared: &mut PreparedRenderer,
    contribution: &mut dyn SceneContribution,
    queue: &wgpu::Queue,
    scene: &SyntheticScene,
    extent: [u32; 2],
    presenter: Option<&SurfacePresenter>,
    attaching: bool,
) -> Result<Option<Vec<FrameSlot>>, FrameError> {
    use crate::contribution::SecondaryViewError;

    // Another contribution's casters, or this one's rebuilt, answer for none that were drawn before.
    if let Some(scene) = prepared.three_d() {
        scene.forget_sun_maps();
    }
    let had_views = prepared.secondary_view_count() != 0;
    let previous_views = prepared.take_secondary();
    let previous_graph = prepared.effect_graph().clone();
    let previous_passes = prepared.contribution_passes();
    let previous_owners = prepared.contribution_owners().clone();
    let result = super::compile_together(|| {
        let declarations = contribution.secondary_view_slots();
        prepared
            .prepare_secondary_views(queue, &declarations, extent, &scene.local_lights)
            .map_err(|error| match error {
                SecondaryViewError::RecordLimit
                | SecondaryViewError::LightingLimit
                | SecondaryViewError::ShaderLimit => {
                    FrameError::gpu("secondary view preparation", error)
                }
                _ => FrameError::SecondaryView(error),
            })?;
        let surface = prepared.scene_surface_with_views(
            queue,
            contribution.secondary_views_enabled(),
            extent,
        );
        if attaching {
            contribution.rebuild_for_attachment(&surface)?;
        } else {
            contribution.rebuild(&surface)?;
        }
        let graph = contribution.effect_graph();
        graph.validate().map_err(FrameError::EffectGraph)?;
        graph
            .validate_draw_targets(prepared.capabilities(), |index| {
                contribution.effect_draw_target(index)
            })
            .map_err(FrameError::EffectGraph)?;
        prepared
            .set_contribution_owners(crate::timing::ContributionOwners::of(contribution, &graph));
        let mut passes = contribution.passes();
        passes.upload |= prepared.secondary_view_count() != 0;
        if !attaching
            && graph == previous_graph
            && passes == previous_passes
            && !had_views
            && prepared.secondary_view_count() == 0
        {
            return Ok(None);
        }
        prepared.set_effect_graph(graph);
        prepared.set_contribution_passes(passes);
        let mut slots = prepare_slots(prepared, queue, extent, presenter.into())?;
        bind_presenter(prepared, &mut slots, presenter)?;
        Ok(Some(slots))
    });
    if result.is_err() {
        prepared.set_contribution_owners(previous_owners);
        prepared.set_effect_graph(previous_graph);
        prepared.set_contribution_passes(previous_passes);
        prepared.restore_secondary(previous_views);
    }
    result
}

pub(super) enum PreparedRenderer {
    ThreeD(Solid<PreparedSynthetic>),
    TwoD(Box<PreparedSprites>),
}

#[cfg(not(target_arch = "wasm32"))]
impl PreparedRenderer {
    pub(super) fn traces(&self) -> bool {
        self.three_d()
            .is_some_and(|scene| scene.ray_structure_selection() == RayStructureSelection::Enabled)
    }
}

pub(super) enum TargetInputs {
    ThreeD(Solid<SyntheticTargetInputs>),
    TwoD(Box<PreparedSprites>),
}

/// What a ring of slots is shown on.
#[derive(Clone, Copy, Default)]
pub(super) struct Destination {
    /// Slots time a pass to a surface.
    surface: bool,
    /// That surface, where it is known.
    profile: Option<SurfaceProfile>,
    /// Pictures are always drawn at the size they are shown.
    whole: bool,
}

impl Destination {
    /// A surface that is not known yet, or none.
    pub(super) fn surface(surface: bool) -> Self {
        Self {
            surface,
            ..Self::default()
        }
    }
}

impl From<&SurfacePresenter> for Destination {
    fn from(presenter: &SurfacePresenter) -> Self {
        Self {
            surface: true,
            profile: Some(presenter.profile()),
            whole: presenter.always_whole(),
        }
    }
}

impl From<Option<&SurfacePresenter>> for Destination {
    fn from(presenter: Option<&SurfacePresenter>) -> Self {
        presenter.map_or_else(Self::default, Self::from)
    }
}

impl<W: super::FrameWorld, V: super::SceneSource<W::Page>> super::FrameHost<W, V> {
    /// What this host's pictures are shown on.
    pub(super) fn destination(&self) -> Destination {
        self.presenter.as_ref().into()
    }
}

pub(super) struct TargetPreparation {
    inputs: TargetInputs,
    capabilities: DeviceCapabilities,
    timing: Option<SceneTimingLayout>,
    // Timed passes of a 2D slot. A 3D slot counts its target's compiled graphs.
    sprite_passes: u32,
    /// Prepare 3D slots that can copy their depth to a capture.
    copy_depth: bool,
    destination: Destination,
}

impl TargetPreparation {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn resize_contribution(
        &mut self,
        extents: Option<&[[u32; 2]]>,
        job: crate::contribution::ExtentResizeJob,
    ) -> Result<
        (
            Option<crate::synthetic::secondary::SecondarySet>,
            crate::contribution::SecondaryResize,
        ),
        FrameError,
    > {
        let TargetInputs::ThreeD(inputs) = &mut self.inputs else {
            unreachable!("secondary views belong to 3D scenes");
        };
        let views = extents.map(|extents| inputs.resize_secondary(extents));
        let replacement = job(views
            .as_ref()
            .map(crate::synthetic::secondary::SecondarySet::handles))?;
        replacement
            .graph
            .validate()
            .map_err(FrameError::EffectGraph)?;
        replacement
            .graph
            .validate_draw_targets(&self.capabilities, |index| {
                replacement.draw_targets.get(&index)
            })
            .map_err(FrameError::EffectGraph)?;
        inputs.effect_graph.clone_from(&replacement.graph);
        Ok((views, replacement))
    }

    pub(super) fn new(prepared: &PreparedRenderer) -> Self {
        let (inputs, timing) = match prepared {
            PreparedRenderer::ThreeD(scene) => (
                TargetInputs::ThreeD(Solid::new(scene.target_inputs())),
                Some(SceneTimingLayout::from(&**scene)),
            ),
            PreparedRenderer::TwoD(scene) => {
                (TargetInputs::TwoD(Box::new(scene.target_inputs())), None)
            }
        };
        Self {
            inputs,
            timing,
            capabilities: prepared.capabilities().clone(),
            sprite_passes: prepared.sprite_pass_count(),
            copy_depth: false,
            destination: Destination::default(),
        }
    }

    /// The same slots, for pictures that are shown there.
    pub(super) fn shown_on(mut self, destination: Destination) -> Self {
        if destination.whole
            && let TargetInputs::ThreeD(inputs) = &mut self.inputs
        {
            inputs.always_whole();
        }
        self.destination = destination;
        self
    }

    /// The same slots, able to copy their depth beside a captured picture.
    pub(super) fn with_depth_copy(mut self, copy_depth: bool) -> Self {
        self.copy_depth = copy_depth;
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn bind_presenter(
        &self,
        slots: &mut [FrameSlot],
        presenter: &SurfacePresenter,
    ) -> Result<(), FrameError> {
        let device = self.capabilities.device();
        for slot in slots {
            slot.presentation =
                Some(
                    match (&self.inputs, &mut slot.target) {
                        (TargetInputs::TwoD(_), FrameTarget::TwoD(target)) => presenter
                            .bind_output(device, self.capabilities.generation(), target.output()),
                        (TargetInputs::ThreeD(inputs), FrameTarget::ThreeD(target)) => {
                            target
                                .bind_surface_graph_with_inputs(inputs, presenter.profile())
                                .map_err(|error| FrameError::gpu("merged surface graph", error))?;
                            presenter.bind_target(device, target)
                        }
                        _ => unreachable!("targets come from the same preparation"),
                    }
                    .map_err(|error| FrameError::gpu("replacement surface binding", error))?,
                );
        }
        Ok(())
    }
}

impl PreparedRenderer {
    pub(super) fn three_d_mut(&mut self) -> Option<&mut PreparedSynthetic> {
        match self {
            Self::ThreeD(scene) => Some(scene),
            Self::TwoD(_) => None,
        }
    }

    pub(super) fn three_d(&self) -> Option<&PreparedSynthetic> {
        match self {
            Self::ThreeD(scene) => Some(scene),
            Self::TwoD(_) => None,
        }
    }

    pub(super) fn capabilities(&self) -> &DeviceCapabilities {
        match self {
            Self::ThreeD(scene) => scene.capabilities(),
            Self::TwoD(scene) => &scene.capabilities,
        }
    }

    // Timed passes of a 2D scene's slot; zero for a 3D scene, whose slots
    // count their targets' compiled graphs.
    fn sprite_pass_count(&self) -> u32 {
        match self {
            Self::ThreeD(_) => 0,
            Self::TwoD(scene) => {
                2 + u32::from(scene.interface_inputs.is_some())
                    + u32::from(scene.is_lit())
                    + u32::from(scene.contribution_passes.compute)
                    + u32::try_from(scene.effects.passes.len()).unwrap_or(u32::MAX - 3)
            }
        }
    }
}

pub(super) enum FrameTarget {
    ThreeD(Solid<OffscreenTarget>),
    TwoD(Box<SpriteTarget>),
}

impl FrameTarget {
    pub(super) fn take_culling_counts_if_3d(&mut self) -> Option<crate::synthetic::CullingCounts> {
        match self {
            Self::ThreeD(target) => target.take_culling_counts(),
            Self::TwoD(_) => None,
        }
    }

    pub(super) fn three_d(&self) -> Option<&OffscreenTarget> {
        match self {
            Self::ThreeD(target) => Some(target),
            Self::TwoD(_) => None,
        }
    }

    pub(super) fn capture_source(&self) -> CaptureSource {
        match self {
            Self::ThreeD(target) => target.capture_source(),
            Self::TwoD(target) => target.capture_source(),
        }
    }

    pub(super) fn capture_extent(&self) -> [u32; 2] {
        match self {
            Self::ThreeD(target) => target.capture_extent(),
            Self::TwoD(target) => target.extent,
        }
    }

    pub(super) fn readback(&self, device: &wgpu::Device) -> crate::synthetic::PixelReadback {
        match self {
            Self::ThreeD(target) => target.readback(device),
            Self::TwoD(target) => target.readback(device),
        }
    }

    pub(super) fn copies_depth(&self) -> bool {
        self.three_d()
            .is_some_and(|target| target.forward_observation_selection().depth)
    }

    pub(super) fn storage_report(&self) -> String {
        match self {
            Self::ThreeD(target) => target.storage_report(),
            Self::TwoD(target) => target.storage_report(),
        }
    }
}

// The private wrappers preserve the 3D-only call sites. The shared paths
// dispatch on the variant before accessing any 3D attachments or state.
macro_rules! three_d_access {
    ($wrapper:ty, $inner:ty) => {
        impl std::ops::Deref for $wrapper {
            type Target = $inner;
            fn deref(&self) -> &Self::Target {
                match self {
                    Self::ThreeD(inner) => inner,
                    Self::TwoD(_) => unreachable!("3D operation on a 2D scene"),
                }
            }
        }
        impl std::ops::DerefMut for $wrapper {
            fn deref_mut(&mut self) -> &mut Self::Target {
                match self {
                    Self::ThreeD(inner) => inner,
                    Self::TwoD(_) => unreachable!("3D operation on a 2D scene"),
                }
            }
        }
    };
}
three_d_access!(PreparedRenderer, PreparedSynthetic);
three_d_access!(FrameTarget, OffscreenTarget);

impl PreparedScene {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn stage_contribution(
        &mut self,
        contribution: &dyn SceneContribution,
        queue: &wgpu::Queue,
        scene: &SyntheticScene,
        extent: [u32; 2],
        presenter: Option<&SurfacePresenter>,
    ) -> Result<ContributionCandidate, FrameError> {
        use crate::contribution::SecondaryViewError;

        self.prepared
            .prepare_secondary_views(
                queue,
                &contribution.secondary_view_slots(),
                extent,
                &scene.local_lights,
            )
            .map_err(|error| match error {
                SecondaryViewError::RecordLimit
                | SecondaryViewError::LightingLimit
                | SecondaryViewError::ShaderLimit => {
                    FrameError::gpu("secondary view preparation", error)
                }
                _ => FrameError::SecondaryView(error),
            })?;
        let surface = self.prepared.scene_surface_with_views(
            queue,
            contribution.secondary_views_enabled(),
            extent,
        );
        let mut candidate = contribution.prepare_candidate(&surface)?;
        candidate
            .graph
            .validate()
            .map_err(FrameError::EffectGraph)?;
        candidate
            .graph
            .validate_draw_targets(self.prepared.capabilities(), |index| {
                candidate.draw_targets.get(&index)
            })
            .map_err(FrameError::EffectGraph)?;
        self.prepared
            .set_contribution_owners(crate::timing::ContributionOwners::of(
                contribution,
                &candidate.graph,
            ));
        self.prepared.set_effect_graph(candidate.graph.clone());
        let mut passes = candidate.passes;
        passes.upload |= self.prepared.secondary_view_count() != 0;
        self.prepared.set_contribution_passes(passes);
        self.slots = prepare_slots(&self.prepared, queue, extent, presenter.into())?;
        self.bind_presenter(presenter)?;
        if !candidate.initialization.is_empty() {
            let submission = queue.submit(std::mem::take(&mut candidate.initialization));
            self.prepared
                .capabilities()
                .device()
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(super::GPU_WAIT),
                })
                .map_err(|error| FrameError::gpu("3D contribution initialization", error))?;
        }
        Ok(candidate)
    }

    pub(super) fn bind_presenter(
        &mut self,
        presenter: Option<&SurfacePresenter>,
    ) -> Result<(), FrameError> {
        bind_presenter(&self.prepared, &mut self.slots, presenter)
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// A scene keeps to the maps while the contribution that refused its rays is attached.
pub(super) fn contribution_admission(
    selection: RayStructureSelection,
    refused: bool,
) -> RayStructureSelection {
    if selection == RayStructureSelection::Enabled && refused {
        RayStructureSelection::UnsupportedContribution
    } else {
        selection
    }
}

/// Who refused a scene that traces rays, and why, for a tool to show.
#[cfg(not(target_arch = "wasm32"))]
fn refusal(contribution: &dyn SceneContribution, error: &FrameError) -> Arc<str> {
    format!(
        "{} refused: {}",
        contribution.name(),
        error.contribution_diagnostic()
    )
    .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn is_candidate_transition(selection: RayStructureSelection) -> bool {
    matches!(
        selection,
        RayStructureSelection::Enabled | RayStructureSelection::PreparationFailed
    )
}

// The same retry decision encloses the initial scene and all render-owner
// transitions. Each attempt returns owned resources for installation.
pub(super) async fn prepare_3d_transition<T>(
    selection: RayStructureSelection,
    failed: impl FnOnce(&FrameError),
    mut attempt: impl AsyncFnMut(RayStructureSelection) -> Result<T, FrameError>,
) -> Result<T, FrameError> {
    match attempt(selection).await {
        Err(error) if selection == RayStructureSelection::Enabled => {
            failed(&error);
            attempt(RayStructureSelection::PreparationFailed).await
        }
        result => result,
    }
}

pub(super) async fn validate_attempt<T>(
    capabilities: &DeviceCapabilities,
    selection: RayStructureSelection,
    attempt: impl AsyncFnOnce() -> Result<T, FrameError>,
) -> Result<T, FrameError> {
    let attempt = async || {
        let pipelines = super::CompileTogether::begin();
        // Boxed, because a preparation's state is kilobytes and this keeps it out of every caller's.
        let prepared = Box::pin(attempt()).await;
        let compiled = pipelines.finish();
        let prepared = prepared?;
        compiled.map_err(FrameError::Render)?;
        Ok(prepared)
    };
    #[cfg(not(target_arch = "wasm32"))]
    if is_candidate_transition(selection) {
        let device = capabilities.device();
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = attempt().await;
        let errors = [validation, memory, internal].map(wgpu::ErrorScopeGuard::pop);
        let [validation, memory, internal] = errors;
        if let Some(error) = validation.await.or(memory.await).or(internal.await) {
            return Err(FrameError::gpu("3D scene preparation", error));
        }
        return result;
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (capabilities, selection);
    attempt().await
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct SceneTransition<
    R = PreparedRenderer,
    S = Vec<FrameSlot>,
    V = crate::synthetic::SyntheticView,
> {
    pub(super) scene: PreparedScene<R, S>,
    view: V,
    pub(super) contribution: Option<Box<ContributionCandidate>>,
    inherit_rows: bool,
    refusal: Option<Arc<str>>,
}

#[cfg(not(target_arch = "wasm32"))]
struct ScenePublicationTarget<'a, R, S, V> {
    prepared: &'a mut R,
    slots: &'a mut S,
    view: &'a mut V,
    contribution: Option<&'a mut dyn SceneContribution>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<R, S, V> SceneTransition<R, S, V> {
    fn commit(
        mut self,
        target: ScenePublicationTarget<'_, R, S, V>,
        current: impl FnOnce() -> bool,
        prepare_install: impl FnOnce(&mut R, &mut R, bool),
    ) -> bool {
        if !current() {
            return false;
        }
        if let Some(member) = self.contribution {
            (*member).commit(target.contribution.expect("prepared contribution owner"));
        }
        prepare_install(target.prepared, &mut self.scene.prepared, self.inherit_rows);
        *target.prepared = self.scene.prepared;
        *target.slots = self.scene.slots;
        *target.view = self.view;
        true
    }
}

pub(super) enum ScenePublication {
    Legacy(PreparedScene, Option<crate::synthetic::SyntheticView>),
    #[cfg(not(target_arch = "wasm32"))]
    Candidate(SceneTransition),
}

impl<W: super::FrameWorld, V: super::SceneSource<W::Page>> super::FrameHost<W, V> {
    /// Install a validated replacement. Returns whether its contribution was already prepared.
    pub(super) fn install_scene_publication(&mut self, publication: ScenePublication) -> bool {
        match publication {
            ScenePublication::Legacy(scene, view) => {
                self.install_prepared_for_display(scene.prepared);
                self.slots = scene.slots;
                if let Some(view) = view {
                    self.scene.view = view;
                }
                false
            }
            #[cfg(not(target_arch = "wasm32"))]
            ScenePublication::Candidate(staged) => {
                let contribution_prepared = staged.contribution.is_some();
                self.commit_3d_transition(staged, || true);
                contribution_prepared
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(super) struct TransitionInputs<'a> {
    pub(super) capabilities: &'a DeviceCapabilities,
    pub(super) queue: &'a wgpu::Queue,
    pub(super) extent: [u32; 2],
    pub(super) presenter: Option<&'a SurfacePresenter>,
    pub(super) frame: &'a super::SceneFrame,
    pub(super) exposure: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl<W: super::FrameWorld, V: super::SceneSource<W::Page>> super::FrameHost<W, V> {
    pub(super) fn stage_attached_3d_transition(
        &mut self,
        selection: RayStructureSelection,
        detached: Option<PreparedScene>,
        inputs: TransitionInputs<'_>,
    ) -> Result<SceneTransition, FrameError> {
        let contribution = self.contribution.take();
        let result = self.stage_3d_transition(selection, detached, inputs, contribution.as_deref());
        self.contribution = contribution;
        result
    }

    pub(super) fn commit_3d_transition(
        &mut self,
        staged: SceneTransition,
        current: impl FnOnce() -> bool,
    ) -> bool {
        let mut contribution = self.contribution.take();
        let committed = self.commit_with(staged, current, contribution.as_deref_mut());
        self.contribution = contribution;
        committed
    }

    /// Commit a transition whose contribution the host does not hold.
    fn commit_with(
        &mut self,
        staged: SceneTransition,
        current: impl FnOnce() -> bool,
        contribution: Option<&mut dyn SceneContribution>,
    ) -> bool {
        let refusal = staged.refusal.clone();
        let committed = staged.commit(
            ScenePublicationTarget {
                prepared: &mut self.prepared,
                slots: &mut self.slots,
                view: &mut self.scene.view,
                contribution,
            },
            current,
            |previous, prepared, inherit_rows| {
                if inherit_rows {
                    prepared.commit_mesh_rows(previous);
                }
                prepared.initialize_display(&self.queue, self.display_headroom);
            },
        );
        if committed {
            // What was said holds while the scene is prepared without the rays that were refused.
            let without = self.prepared.ray_structure_selection()
                == RayStructureSelection::UnsupportedContribution;
            self.ray_refusal = refusal.or(self.ray_refusal.take().filter(|_| without));
        }
        committed
    }

    pub(super) fn stage_3d_transition(
        &mut self,
        selection: RayStructureSelection,
        mut detached: Option<PreparedScene>,
        inputs: TransitionInputs<'_>,
        contribution: Option<&dyn SceneContribution>,
    ) -> Result<SceneTransition, FrameError> {
        let refused = std::cell::RefCell::new(None);
        let refused = &refused;
        pollster::block_on(prepare_3d_transition(
            selection,
            |error| inputs.capabilities.rays_failed(error),
            async |selection| {
                let mut scene = match detached.take() {
                    Some(scene)
                        if scene.prepared.ray_structure_selection() == selection
                            && self.prepared.three_d().is_none_or(|current| {
                                scene.prepared.can_refresh_mesh_rows(current)
                            }) =>
                    {
                        scene
                    }
                    _ => {
                        validate_attempt(inputs.capabilities, selection, async || {
                            let mut scene = self.scene.clone();
                            scene.view = inputs.frame.view;
                            prepare_scene(
                                inputs.capabilities,
                                inputs.queue,
                                &scene,
                                inputs.frame.lighting,
                                inputs.exposure,
                                inputs.extent,
                                inputs.presenter.into(),
                                ContributionPasses::default(),
                                crate::timing::ContributionOwners::default(),
                                crate::contribution::EffectGraph::default(),
                                if selection == RayStructureSelection::Enabled
                                    && **inputs.capabilities.device()
                                        == **self.prepared.capabilities().device()
                                {
                                    self.prepared.retained_ray_meshes()
                                } else {
                                    None
                                },
                                selection,
                                self.interface_inputs(),
                            )
                            .await
                        })
                        .await?
                    }
                };
                let (view, contribution, inherit_rows) =
                    validate_attempt(inputs.capabilities, selection, async || {
                        let member = if let Some(contribution) =
                            contribution.filter(|contribution| {
                                is_candidate_transition(selection)
                                    && contribution.supports_candidate_preparation()
                            }) {
                            let staged = scene.stage_contribution(
                                contribution,
                                inputs.queue,
                                &self.scene,
                                inputs.extent,
                                inputs.presenter,
                            );
                            Some(staged.inspect_err(|error| {
                                *refused.borrow_mut() = Some(refusal(contribution, error));
                            })?)
                        } else {
                            scene.bind_presenter(inputs.presenter)?;
                            None
                        };
                        let (view, inherit_rows) =
                            self.refresh_replacement(&mut scene, inputs.queue, inputs.frame)?;
                        Ok((view, member, inherit_rows))
                    })
                    .await?;
                Ok(SceneTransition {
                    scene,
                    view,
                    contribution: contribution.map(Box::new),
                    inherit_rows,
                    refusal: refused.borrow_mut().take(),
                })
            },
        ))
    }
}

pub(super) fn bind_presenter(
    prepared: &PreparedRenderer,
    slots: &mut [FrameSlot],
    presenter: Option<&SurfacePresenter>,
) -> Result<(), FrameError> {
    let device = prepared.capabilities().device();
    for slot in slots {
        if let FrameTarget::TwoD(target) = &slot.target {
            slot.presentation = presenter
                .map(|presenter| {
                    presenter.bind_output(
                        device,
                        prepared.capabilities().generation(),
                        target.output(),
                    )
                })
                .transpose()
                .map_err(|error| FrameError::gpu("sprite surface binding", error))?;
            continue;
        }
        if let Some(presenter) = presenter {
            slot.target
                .bind_surface_graph(prepared, presenter.profile())
                .map_err(|error| FrameError::gpu("merged surface graph", error))?;
        }
        slot.presentation = presenter
            .map(|presenter| presenter.bind_target(device, &slot.target))
            .transpose()
            .map_err(|error| FrameError::gpu("replacement surface binding", error))?;
    }
    Ok(())
}

/// What a program built for 2D scenes answers when it is asked for a 3D one.
#[cfg(thrum_flat)]
pub(super) const FLAT: &str = "this program was built for 2D scenes and was asked for a 3D one";

#[cfg(thrum_flat)]
#[expect(clippy::unused_async, reason = "it stands for the one that waits")]
pub(super) async fn prepare_scene(
    _: &DeviceCapabilities,
    _: &wgpu::Queue,
    _: &SyntheticScene,
    _: FrameLighting,
    _: f32,
    _: [u32; 2],
    _: Destination,
    _: ContributionPasses,
    _: crate::timing::ContributionOwners,
    _: crate::contribution::EffectGraph,
    _: Option<RetainedRayMeshes>,
    _: RayStructureSelection,
    _: Option<SpriteInputs>,
) -> Result<PreparedScene, FrameError> {
    Err(FrameError::InvalidState(FLAT))
}

#[cfg(not(thrum_flat))]
pub(super) async fn prepare_scene(
    capabilities: &DeviceCapabilities,
    queue: &wgpu::Queue,
    scene: &SyntheticScene,
    lighting: FrameLighting,
    exposure: f32,
    extent: [u32; 2],
    destination: Destination,
    contribution_passes: ContributionPasses,
    contribution_owners: crate::timing::ContributionOwners,
    effect_graph: crate::contribution::EffectGraph,
    retained_ray_meshes: Option<RetainedRayMeshes>,
    selection: RayStructureSelection,
    interface: Option<SpriteInputs>,
) -> Result<PreparedScene, FrameError> {
    let mut prepared = PreparedSynthetic::prepare_host_candidate(
        capabilities,
        queue,
        scene,
        lighting,
        exposure,
        retained_ray_meshes,
        selection,
    )
    .await
    .map_err(|error| FrameError::gpu("scene prepare", error))?;
    prepared.interface_inputs = interface;
    prepared.set_contribution_passes(contribution_passes);
    prepared.set_contribution_owners(contribution_owners);
    prepared.set_effect_graph(effect_graph);
    let prepared = PreparedRenderer::ThreeD(Solid::new(prepared));
    let slots = prepare_capture_slots(&prepared, queue, extent, destination, CaptureSource::Sdr)?;
    Ok(PreparedScene { prepared, slots })
}

pub(super) async fn prepare_sprites(
    capabilities: &DeviceCapabilities,
    queue: &wgpu::Queue,
    scene: crate::sprite::SpriteScene,
    extent: [u32; 2],
    profile: Option<SurfaceProfile>,
    interface: Option<SpriteInputs>,
) -> Result<PreparedScene, FrameError> {
    let pipelines = super::CompileTogether::begin();
    let _only_2d = crate::shaders::For2d::begin();
    let mut scene = PreparedSprites::prepare(capabilities, queue, scene)
        .await
        .map_err(|error| FrameError::gpu("sprite scene prepare", error))?;
    scene.interface_inputs = interface;
    let prepared = PreparedRenderer::TwoD(Box::new(scene));
    let destination = Destination {
        surface: profile.is_some(),
        profile,
        whole: false,
    };
    let slots = prepare_slots(&prepared, queue, extent, destination)?;
    pipelines.finish().map_err(FrameError::Render)?;
    Ok(PreparedScene { prepared, slots })
}

pub(super) fn prepare_slots(
    prepared: &PreparedRenderer,
    queue: &wgpu::Queue,
    extent: [u32; 2],
    destination: Destination,
) -> Result<Vec<FrameSlot>, FrameError> {
    prepare_capture_slots(
        prepared,
        queue,
        extent,
        destination,
        if matches!(prepared, PreparedRenderer::TwoD(_))
            && destination
                .profile
                .is_some_and(|profile| profile.format == wgpu::TextureFormat::Rgba16Float)
        {
            CaptureSource::Edr
        } else {
            CaptureSource::Sdr
        },
    )
}

pub(super) fn prepare_capture_slots(
    prepared: &PreparedRenderer,
    queue: &wgpu::Queue,
    extent: [u32; 2],
    destination: Destination,
    source: CaptureSource,
) -> Result<Vec<FrameSlot>, FrameError> {
    TargetPreparation::new(prepared)
        .shown_on(destination)
        .prepare_slots(queue, extent, source, None, None)
}

impl TargetPreparation {
    pub(super) fn prepare_slots(
        &self,
        queue: &wgpu::Queue,
        extent: [u32; 2],
        source: CaptureSource,
        cancel: Option<&AtomicBool>,
        capture_limits: Option<CaptureLimits>,
    ) -> Result<Vec<FrameSlot>, FrameError> {
        let capabilities = &self.capabilities;
        let mut targets: Vec<(FrameTarget, _, u32)> = Vec::with_capacity(IN_FLIGHT);
        for _ in 0..IN_FLIGHT {
            if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                return Err(FrameError::InvalidState("target preparation cancelled"));
            }
            let (target, timing_layout, passes) = match &self.inputs {
                TargetInputs::ThreeD(prepared) => {
                    let compiled = prepared
                        .compile_graph(extent[0], extent[1], source, None)
                        .map_err(|error| FrameError::gpu("scene target", error))?;
                    if let Some(limits) = capture_limits {
                        validate_capture_budget(compiled.capture_extent(), source, limits)?;
                    }
                    let observed = if self.copy_depth {
                        select_forward_observation_for_capabilities(
                            ForwardObservationRequest::DEPTH,
                            capabilities,
                            true,
                            false,
                        )
                    } else {
                        ForwardObservationSelection::default()
                    };
                    let mut target = OffscreenTarget::from_compiled_graph_with_observation(
                        capabilities.device(),
                        prepared,
                        extent,
                        source,
                        compiled,
                        observed,
                    )
                    .map_err(|error| FrameError::gpu("scene target", error))?;
                    if let Some((first, _, _)) = targets.first() {
                        target.share_view_history(prepared, first);
                    }
                    let timing_layout = self.timing.map(|layout| layout.for_target(&target, false));
                    let tick_passes = u32::try_from(prepared.effect_graph.tick_passes.len())
                        .map_err(|_| {
                            FrameError::Render(crate::error::RenderError::EffectPassCount)
                        })?;
                    let passes = target.timed_pass_count().saturating_add(tick_passes);
                    (
                        FrameTarget::ThreeD(Solid::new(target)),
                        timing_layout,
                        passes,
                    )
                }
                TargetInputs::TwoD(prepared) => {
                    if let Some(limits) = capture_limits {
                        validate_capture_budget(extent, source, limits)?;
                    }
                    let target =
                        SpriteTarget::prepare(prepared, extent, source, self.destination.profile)
                            .map_err(|error| FrameError::gpu("sprite target", error))?;
                    (
                        FrameTarget::TwoD(Box::new(target)),
                        None,
                        self.sprite_passes,
                    )
                }
            };
            targets.push((
                target,
                timing_layout,
                passes + u32::from(self.destination.surface),
            ));
        }
        let timings = GpuTimings::for_slots(
            capabilities,
            queue,
            std::array::from_fn::<_, IN_FLIGHT, _>(|index| targets[index].2),
        )
        .map_err(|error| FrameError::gpu("scene timings", error))?;
        let mut slots = Vec::with_capacity(IN_FLIGHT);
        for ((target, timing_layout, _), timings) in targets.into_iter().zip(timings) {
            let graph_passes = match &target {
                FrameTarget::ThreeD(target) => target.timing_metadata_capacity(),
                FrameTarget::TwoD(target) => target.timing_metadata_capacity(),
            };
            // Governed 3D releases the render slot while a separate batch maps.
            let three_d = matches!(&target, FrameTarget::ThreeD(_));
            let deferred_readback = three_d && timings.is_enabled();
            // The numbered Mac path also queues reports when the device has
            // no query support. Its spare then owns no buffers or metadata.
            let deferred_report = deferred_readback || (three_d && cfg!(target_os = "macos"));
            let metadata = || super::frame_timing::FrameTimingMetadata::new(graph_passes);
            let deferred_timing = if deferred_report {
                let queries = timings.spare_readback(capabilities.device());
                Some(DeferredFrameTiming {
                    batch: FrameTimingBatch {
                        queries,
                        layout: None,
                        metadata: deferred_readback.then(metadata),
                        readback: false,
                        refused_pair: None,
                        refused_pass: None,
                    },
                    sample: None,
                })
            } else {
                None
            };
            let timing_records = if timings.is_enabled() {
                // The host can queue IN_FLIGHT samples while callers hold earlier reports.
                TimingRecords::new(2 * IN_FLIGHT + 1, timings.capacity() as usize, graph_passes)
            } else {
                TimingRecords::new(0, 0, 0)
            };
            let resolved_counters = vec![[0; 2]; timings.capacity() as usize];
            slots.push(FrameSlot {
                target,
                presentation: None,
                timing: FrameTimingBatch {
                    queries: timings,
                    layout: timing_layout,
                    metadata: deferred_readback.then(metadata),
                    readback: false,
                    refused_pair: None,
                    refused_pass: None,
                },
                deferred_timing,
                timing_records,
                resolved_counters,
                render_done: Arc::new(AtomicBool::new(false)),
                state: SlotState::Free,
            });
        }
        Ok(slots)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<W: super::FrameWorld, V: super::SceneSource<W::Page>> super::FrameHost<W, V> {
    pub(super) fn attach_ray_admitted_contribution(
        &mut self,
        mut contribution: Box<dyn SceneContribution>,
    ) -> Result<(), FrameError> {
        let admission = self.scene.ray_admission(self.prepared.capabilities());
        self.prepare_scene_again(admission, Some(contribution.as_mut()))?;
        self.contribution = Some(contribution);
        self.contribution_error = None;
        Ok(())
    }

    /// Prepare the scene again from its current requests with `selection` and the contribution
    /// with it, and draw it from the next frame, with new histories. A contribution that cannot
    /// prepare beside its accepted state is prepared in place, on the scene that traces rays. If it
    /// refuses that scene, the scene is prepared without rays and keeps what the refusal said.
    pub(super) fn prepare_scene_again(
        &mut self,
        selection: RayStructureSelection,
        mut contribution: Option<&mut dyn SceneContribution>,
    ) -> Result<(), FrameError> {
        let capabilities = self.prepared.capabilities().clone();
        let extent = self.render_extent;
        let frame = self.replacement_frame(extent, self.visual_lighting)?;
        let queue = self.queue.clone();
        let presenter = self.presenter.take();
        let staged = self.stage_3d_transition(
            selection,
            None,
            TransitionInputs {
                capabilities: &capabilities,
                queue: &queue,
                extent,
                presenter: presenter.as_ref(),
                frame: &frame,
                exposure: self.prepared.fallback_exposure(),
            },
            contribution.as_deref(),
        );
        self.presenter = presenter;
        let mut staged = staged?;
        if staged.contribution.is_none()
            && let Some(contribution) = contribution.as_deref_mut()
        {
            let rebuilt = rebuild_3d_contribution(
                &mut staged.scene.prepared,
                contribution,
                &queue,
                &self.scene,
                extent,
                self.presenter.as_ref(),
                true,
            );
            match rebuilt {
                Ok(Some(slots)) => staged.scene.slots = slots,
                Ok(None) => {}
                Err(error) if selection == RayStructureSelection::Enabled => {
                    drop(staged);
                    return self.retry_without_rays(contribution, &error);
                }
                Err(error) => return Err(error),
            }
        }
        self.commit_with(staged, || true, contribution);
        self.visual_owner = Arc::new(());
        self.reset_replacement_history();
        if let Some(governor) = &mut self.governor {
            governor.refresh();
        }
        Ok(())
    }

    /// Prepare the scene without the rays that the contribution refused with `error`.
    pub(super) fn retry_without_rays(
        &mut self,
        contribution: &mut dyn SceneContribution,
        error: &FrameError,
    ) -> Result<(), FrameError> {
        let said = refusal(contribution, error);
        self.prepare_scene_again(
            RayStructureSelection::UnsupportedContribution,
            Some(contribution),
        )?;
        self.ray_refusal = Some(said);
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod contribution_preparation;
