//! Feed the clock-free quality policy from the frame owner's lifecycle.

use super::{FrameError, FrameHost, FrameSample, FrameWorld, SceneSource};
use crate::{
    contribution::QualityKnob,
    governor::{
        DisplayRecord, FrameCost, GivesWay, Governor, Limit, Order, QualityState, SampleMark,
        TimingSource,
    },
    synthetic::{NativeOutcome, NativeSegment, PreparedSynthetic},
    timing::TimingCategory,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

// Browser validation scopes resolve on a later event-loop turn.
pub(super) type PendingReceiver =
    std::pin::Pin<Box<dyn Future<Output = Result<PreparedSynthetic, FrameError>>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Repreparation {
    Ready,
    Draining,
    Restoring,
}

/// Quality committed for one encoded frame.
#[derive(Clone, Debug)]
pub struct GovernorFrame {
    /// Scale, effect tier and last change.
    pub state: QualityState,
    /// Committed values of the controls governed at this tier.
    pub knobs: Arc<[QualityKnob]>,
    /// The order in which parts give way.
    pub order: Order,
    /// Whether every part that may give way has given all it can.
    pub spent: bool,
    /// Most recently admitted measurement source.
    pub source: Option<TimingSource>,
    /// Budget calculated from the platform's display interval.
    pub budget: Duration,
    /// Display interval and thermal record used to encode the frame.
    pub display: DisplayRecord,
    /// Frame lifecycle mark, retained with a delayed sample.
    pub mark: SampleMark,
    /// Age in submitted frames of the primary aerial lookup used by this frame.
    pub aerial_age: Option<u32>,
    /// Cause of a whole chart update scheduled for this encoded frame.
    pub chart_update: Option<&'static str>,
    /// Active chart refresh's spread and zero-based submission within it.
    pub chart_position: Option<(u32, u32)>,
    /// Input change in tolerances on the submission that chose the refresh's spread.
    pub chart_change: Option<f32>,
}

pub(super) struct GovernorHost {
    policy: Governor,
    display: DisplayRecord,
    preparing: bool,
    frame_transition: (u64, u64),
    first_frame: bool,
    world: WorldCost,
    finished: Finished,
    knobs: GovernorKnobs,
}

/// Updates of the world, and how long they took together.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Updates {
    count: u32,
    took: Duration,
}

/// What the world's updates cost the thread that draws, when both share it.
#[derive(Default)]
struct WorldCost {
    /// The updates that the last picture with any waited for. They hold up every picture beside them.
    last: Updates,
    /// The updates since the last picture was submitted.
    since: Updates,
}

impl WorldCost {
    /// The world made its due updates. A page that shows every second refresh makes some of them
    /// with no picture, and those hold up the next one all the same.
    fn updated(&mut self, count: u32, took: Duration) {
        self.since.count = self.since.count.saturating_add(count);
        self.since.took = self.since.took.saturating_add(took);
    }

    fn submitted(&mut self) {
        if self.since.count > 0 {
            self.last = std::mem::take(&mut self.since);
        }
    }

    /// The updates that held this picture up.
    fn beside(&self, sample: &FrameSample) -> Updates {
        if sample.world_threaded {
            // A world on a thread of its own holds no picture up.
            Updates::default()
        } else if sample.completed_ticks > 0 {
            Updates {
                count: sample.completed_ticks,
                took: sample.tick_cpu,
            }
        } else {
            self.last
        }
    }
}

/// How long after its submission the graphics chip had finished each of the last pictures, in
/// nanoseconds, by the order they were submitted in. Zero until one is finished.
#[derive(Clone, Default)]
pub(super) struct Finished(Arc<[AtomicU64; 8]>);

impl Finished {
    pub(super) fn after(&self, order: u64, elapsed: Duration) {
        let nanoseconds = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        let at = usize::try_from(order % self.0.len() as u64).unwrap_or_default();
        self.0[at].store(nanoseconds.max(1), Ordering::Release);
    }

    /// The soonest of them. Everything else that runs on the machine can only make the news of a
    /// picture later than the chip was, never sooner.
    fn soonest(&self) -> Option<Duration> {
        let finished = self.0.iter().map(|picture| picture.load(Ordering::Acquire));
        finished
            .filter(|&nanoseconds| nanoseconds != 0)
            .min()
            .map(Duration::from_nanos)
    }
}

struct GovernorKnobs {
    committed: Arc<[QualityKnob]>,
    apply_tier: bool,
    snapshot_dirty: bool,
}

#[derive(Clone, Copy)]
pub(super) struct DisplayTick {
    number: u64,
    presented: bool,
    mark: Option<SampleMark>,
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Re-prepare the attached scene contribution in place, along the path a visual
    /// republication takes, for a change of what it declares, such as a quality preset.
    /// Reconstruction history is reset. A contribution without one is left as it is.
    /// It replaces the frame slots, so it runs only with no submitted frame pending.
    ///
    /// # Errors
    /// Refuses while submitted frames await completion, leaving everything as it was. Reports
    /// why the contribution refused re-preparation; it is then detached, as after any failed
    /// rebuild, and the base scene remains usable.
    pub fn reprepare_scene_contribution(&mut self) -> Result<(), FrameError> {
        #[cfg(target_arch = "wasm32")]
        if let Some(candidate) = &mut self.pending_receiver {
            let mut context = std::task::Context::from_waker(std::task::Waker::noop());
            if let std::task::Poll::Ready(result) = candidate.as_mut().poll(&mut context) {
                self.pending_receiver = None;
                self.install_receiver(result?)?;
                self.restore_contribution()?;
            }
            return Ok(());
        }
        if self.contribution.is_none() {
            return Ok(());
        }
        if self.pending_frames() != 0 {
            return Err(FrameError::InvalidState(
                "re-preparation waits for submitted frames to complete",
            ));
        }
        let mut provider = self.scene.sun_path;
        if let Some(contribution) = &mut self.contribution {
            contribution.stage_reprepare(provider.as_mut());
        }
        if provider != self.scene.sun_path && self.prepared.three_d().is_some() {
            // Adding/removing a field changes both the lighting shader and its
            // layout. Re-admit the scene with exactly the active bindings.
            self.scene.sun_path = provider;
            let candidate = self.prepare_receiver()?;
            #[cfg(not(target_arch = "wasm32"))]
            self.install_receiver(pollster::block_on(candidate)?)?;
            #[cfg(target_arch = "wasm32")]
            {
                self.pending_receiver = Some(candidate);
                self.repreparation = Repreparation::Draining;
                return Ok(());
            }
        }
        self.restore_contribution()
    }

    #[cfg(thrum_flat)]
    fn prepare_receiver(&self) -> Result<PendingReceiver, FrameError> {
        Err(FrameError::InvalidState(super::preparation::FLAT))
    }

    #[cfg(not(thrum_flat))]
    fn prepare_receiver(&self) -> Result<PendingReceiver, FrameError> {
        let lighting = self
            .replacement_frame(self.render_extent, self.visual_lighting)?
            .lighting;
        let previous = self.prepared.three_d().expect("3D receiver");
        let capabilities = previous.capabilities().clone();
        let selection = previous.ray_structure_selection();
        let exposure = previous.fallback_exposure();
        let queue = self.queue.clone();
        let scene = self.scene.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let retained = previous.retained_ray_meshes();
        #[cfg(target_arch = "wasm32")]
        let retained = None;
        Ok(Box::pin(async move {
            PreparedSynthetic::prepare_host_candidate(
                &capabilities,
                &queue,
                &scene,
                lighting,
                exposure,
                retained,
                selection,
            )
            .await
            .map_err(|error| FrameError::gpu("Sun-path lighting layout", error))
        }))
    }

    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::unnecessary_wraps,
            reason = "native installs can fail while staging ray mesh rows"
        )
    )]
    fn install_receiver(&mut self, mut next: PreparedSynthetic) -> Result<(), FrameError> {
        let previous = self.prepared.three_d_mut().expect("3D receiver");
        next.interface_inputs.clone_from(&previous.interface_inputs);
        next.inherit_submitted_view(previous);
        #[cfg(not(target_arch = "wasm32"))]
        if next
            .stage_mesh_rows(previous, &self.queue)
            .map_err(|error| FrameError::gpu("Sun-path mesh rows", error))?
        {
            next.commit_mesh_rows(previous);
        }
        self.install_prepared_for_display(super::PreparedRenderer::ThreeD(
            crate::solid::Solid::new(next),
        ));
        Ok(())
    }

    fn restore_contribution(&mut self) -> Result<(), FrameError> {
        self.contribution_error = None;
        self.rebuild_contribution();
        self.repreparation = Repreparation::Restoring;
        self.reset_replacement_history();
        if let Some(governor) = &mut self.governor {
            governor.refresh();
        }
        match &self.contribution_error {
            Some(error) => Err(FrameError::Scene(error.clone())),
            None => Ok(()),
        }
    }

    // Decide once per world advance, before either serial path reserves a slot.
    // Tick work continues while submitted views drain or materials validate.
    pub(super) fn advance_repreparation(&mut self) -> Result<(), FrameError> {
        if self
            .contribution
            .as_ref()
            .is_some_and(|entry| entry.wants_reprepare())
        {
            self.repreparation = Repreparation::Draining;
        }
        if self.repreparation == Repreparation::Draining && self.pending_frames() == 0 {
            self.reprepare_scene_contribution()?;
        }
        if self.repreparation == Repreparation::Restoring && self.contribution_restored() {
            self.repreparation = Repreparation::Ready;
        }
        Ok(())
    }

    /// Whether the scene's contribution has back all that a preparation makes again beside the
    /// frames, such as a material that a thread compiles. Until then frames draw a stand-in for it.
    pub fn contribution_restored(&mut self) -> bool {
        self.contribution
            .as_mut()
            .is_none_or(|entry| entry.reprepare_ready())
    }

    /// Report whether the last submitted 3D frame retained view, soft-Sun and ambient histories.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn ray_history_valid_for_probe(&self) -> (bool, bool, bool) {
        self.prepared.three_d().map_or(
            (false, false, false),
            PreparedSynthetic::ray_history_valid_for_probe,
        )
    }

    /// List contribution quality controls with committed values and declared invalidations.
    #[must_use]
    pub fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.knobs_by_part().map(|(_, knob)| knob).collect()
    }

    /// Every quality control beside the part of the picture it belongs to.
    fn knobs_by_part(&self) -> impl Iterator<Item = (GivesWay, QualityKnob)> {
        let own = self
            .contribution
            .as_ref()
            .map_or_else(Vec::new, |entry| entry.quality_knobs());
        let effects = own
            .into_iter()
            .map(|knob| (GivesWay::of_effect(&knob.name), knob));
        effects.chain(self.prepared.three_d().into_iter().flat_map(|scene| {
            [
                (GivesWay::LampShadows, scene.lamp_quality()),
                (GivesWay::BouncedLight, scene.probe_quality()),
                (GivesWay::Contact, scene.sun_penumbra_quality()),
                (GivesWay::Contact, scene.ambient_occlusion_quality()),
                (GivesWay::Reflections, scene.reflection_quality()),
                (GivesWay::Reflections, scene.hit_radiance_quality()),
                (GivesWay::Air, scene.atmosphere_quality()),
            ]
            .into_iter()
            .flat_map(|(part, knobs)| knobs.iter().map(move |knob| (part, knob.clone())))
        }))
    }

    /// The parts of the prepared scene that have something to give.
    fn offered(&self) -> Vec<GivesWay> {
        let mut parts = vec![GivesWay::Size];
        for (part, knob) in self.knobs_by_part() {
            if knob.governor_steps.is_some() && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts
    }

    /// Stage a quality value for the next frame boundary.
    /// # Errors
    /// Refuses an absent contribution, unknown name or out-of-range value.
    pub fn set_quality_knob(
        &mut self,
        name: &str,
        value: u32,
    ) -> Result<(), crate::contribution::QualityError> {
        self.stage_quality_knob(name, value)?;
        if let Some(governor) = &mut self.governor {
            governor.knobs.snapshot_dirty = true;
        }
        Ok(())
    }

    fn stage_quality_knob(
        &mut self,
        name: &str,
        value: u32,
    ) -> Result<(), crate::contribution::QualityError> {
        if let Some(scene) = self.prepared.three_d_mut()
            && let Some(result) = scene
                .set_part_quality(name, value)
                .or_else(|| scene.set_sun_penumbra_quality(name, value))
                .or_else(|| scene.set_ambient_quality(name, value))
        {
            return result;
        }
        // The governor owns the refresh intervals. Other atmosphere controls stand without it.
        let governed = self.governor.is_some();
        if let Some(scene) = self.prepared.three_d_mut()
            && (governed
                || scene
                    .atmosphere_quality()
                    .iter()
                    .any(|knob| knob.name == name && knob.governor_steps.is_none()))
            && let Some(result) = scene.set_atmosphere_quality(name, value)
        {
            return result;
        }
        self.contribution
            .as_mut()
            .ok_or(crate::contribution::QualityError::NoContribution)?
            .set_quality_knob(name, value)
    }
    /// Enable dynamic quality on a prepared 3D scene with render-scale support, giving way in the
    /// standard order. Returns whether the scene admitted it.
    pub fn enable_governor(&mut self, display: DisplayRecord) -> bool {
        self.govern(display, Order::STANDARD)
    }

    /// Enable dynamic quality as [`Self::enable_governor`] does, giving way in this order.
    pub fn govern(&mut self, display: DisplayRecord, order: Order) -> bool {
        if !self
            .prepared
            .three_d()
            .is_some_and(PreparedSynthetic::supports_render_scale)
        {
            return false;
        }
        self.governor = Some(GovernorHost {
            policy: Governor::new(self.render_scale, display).with_order(order, &self.offered()),
            display,
            preparing: false,
            frame_transition: (self.generation, self.presenter_generation),
            first_frame: false,
            world: WorldCost::default(),
            finished: Finished::default(),
            knobs: GovernorKnobs {
                committed: Arc::from([]),
                apply_tier: true,
                snapshot_dirty: true,
            },
        });
        true
    }

    /// Feed current platform facts and whether an extent candidate is being prepared or deferred.
    pub fn governor_display(&mut self, mut display: DisplayRecord, preparing: bool) {
        // What is made up between two pictures takes the chip from the next one.
        if let Some(between) = &self.making_up.by {
            display.interval = display.interval.saturating_sub(between.took());
        }
        if let Some(governor) = &mut self.governor {
            governor.display = display;
            governor.preparing = preparing;
        }
    }

    /// Say what share of the display's size in each direction the picture is shown at, which sets
    /// how far its drawn size may give way.
    pub fn governor_shown_at(&mut self, output_percent: u32) {
        if let Some(governor) = &mut self.governor {
            governor.policy.shown_at(output_percent);
        }
    }

    /// Whether the picture gives way to hold the display's rate.
    #[must_use]
    pub const fn is_governed(&self) -> bool {
        self.governor.is_some()
    }

    /// What the picture gives up now, or `None` when nothing governs it.
    #[must_use]
    pub fn governor_state(&self) -> Option<QualityState> {
        Some(self.governor.as_ref()?.policy.state())
    }

    /// The refresh of the display that the governor works to.
    #[must_use]
    pub fn governor_interval(&self) -> Option<Duration> {
        Some(self.governor.as_ref()?.display.interval)
    }

    /// What keeps frames from the display's rate, as far as the governor can tell.
    #[must_use]
    pub fn governor_limit(&self) -> Limit {
        self.governor
            .as_ref()
            .map_or(Limit::Nothing, |governor| governor.policy.state().limit)
    }

    /// How many refreshes of the display each picture should stay for: one, or two when a fast
    /// display cannot be held and nothing is left to give.
    #[must_use]
    pub fn governor_refreshes(&self) -> u8 {
        self.governor
            .as_ref()
            .map_or(1, |governor| governor.policy.state().refreshes)
    }

    /// A new numbered display-link opportunity. Sequence gaps and opportunities with no
    /// present call are counted as a render-side proxy.
    pub fn governor_display_tick(&mut self, now: Duration, number: u64) {
        if self
            .governor_display_tick
            .is_some_and(|tick| tick.number == number)
        {
            return;
        }
        self.governor_boundary(now);
        let mark = self
            .governor
            .as_ref()
            .map(|governor| governor.policy.mark());
        if let Some(previous) = self.governor_display_tick {
            let gap = number.saturating_sub(previous.number).saturating_sub(1);
            let count = gap + u64::from(!previous.presented);
            self.governor_missed_ticks = self.governor_missed_ticks.saturating_add(count);
            // A gap straddling a build has no reliably attributable observations.
            if let Some(governor) = &mut self.governor
                && let Some(mark) = mark
                && previous.mark == Some(mark)
            {
                // A coalesced callback counts against delivery, but it has no
                // render outcome. It breaks a streak of known render misses.
                if gap == 0 {
                    governor
                        .policy
                        .observe_missed(mark, count, previous.presented);
                } else {
                    governor.policy.interrupt_display_observations(mark);
                }
            }
        }
        self.governor_display_tick = Some(DisplayTick {
            number,
            presented: false,
            mark,
        });
    }

    /// A present call for the current numbered display opportunity.
    pub fn governor_present_called(&mut self) {
        if let Some(tick) = self.governor_display_tick.as_mut() {
            tick.presented = true;
        }
    }

    /// Total observed display-link ticks without a present call, a render-side proxy.
    #[must_use]
    pub fn governor_missed_ticks(&self) -> u64 {
        self.governor_missed_ticks
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn last_governor_order(&self) -> Option<u64> {
        self.governor.as_ref()?.policy.last_observed_order()
    }

    /// Feed an elapsed RAF interval when the browser device cannot report GPU timestamps, how long
    /// the page itself worked in it and how soon the graphics chip had finished its picture, as
    /// [`finished_in`](Self::finished_in) says it.
    pub fn governor_animation_frame(
        &mut self,
        order: u64,
        interval: Duration,
        page: Duration,
        finished: Option<Duration>,
    ) {
        if let Some(governor) = &mut self.governor {
            let mark = governor.policy.mark();
            let cost = FrameCost {
                world: governor.world.last.took.min(page),
                updates: governor.world.last.count,
                ..governor.policy.animation_frame(interval, page, finished)
            };
            governor.policy.observe(order, mark, cost);
        }
    }

    /// How soon after its submission the graphics chip has lately finished a picture. `None` when it
    /// is still at the one before the last, or when nothing governs the picture.
    #[must_use]
    pub fn finished_in(&self) -> Option<Duration> {
        let governor = self.governor.as_ref()?;
        (self.pending_frames() <= 1)
            .then(|| governor.finished.soonest())
            .flatten()
    }

    /// Where a submission's completion tells the governor how long it took.
    pub(super) fn governor_finished(&self) -> Option<Finished> {
        Some(self.governor.as_ref()?.finished.clone())
    }

    pub(super) fn governor_boundary(&mut self, now: Duration) {
        let Some(governor) = &mut self.governor else {
            return;
        };
        let generation = (self.generation, self.presenter_generation);
        if governor.frame_transition != generation {
            governor.frame_transition = generation;
            governor.first_frame = true;
            governor.refresh();
        }
        governor.policy.boundary(
            now,
            governor.display,
            governor.preparing || governor.first_frame,
        );
    }

    pub(super) fn commit_governor(&mut self, now: Duration) -> Result<(), FrameError> {
        let offered = match &self.governor {
            None => return Ok(()),
            Some(governor) => governor.knobs.apply_tier.then(|| self.offered()),
        };
        let Some(governor) = &mut self.governor else {
            return Ok(());
        };
        if let Some(offered) = offered {
            governor.policy.offer(&offered);
        }
        let changed = governor.policy.commit(now);
        let state = governor.policy.state();
        if let Some(tick) = &mut self.governor_display_tick {
            tick.mark = Some(governor.policy.mark());
        }
        self.render_scale = state.scale;
        if governor.policy.mark().held() || !(governor.knobs.apply_tier || changed) {
            return Ok(());
        }
        let staged: Vec<_> = self
            .knobs_by_part()
            .filter_map(|(part, knob)| {
                let steps = knob.governor_steps?;
                let value = steps[usize::from(state.level(part)).min(steps.len() - 1)];
                (value != knob.value).then_some((knob.name, value))
            })
            .collect();
        for (name, value) in staged {
            self.set_quality_knob(&name, value)
                .map_err(|error| FrameError::Scene(error.to_string()))?;
        }
        if let Some(governor) = &mut self.governor {
            governor.knobs.apply_tier = false;
        }
        Ok(())
    }

    pub(super) fn record_committed_governor_knobs(&mut self) {
        if !self
            .governor
            .as_ref()
            .is_some_and(|governor| governor.knobs.snapshot_dirty)
        {
            return;
        }
        let mut knobs = self.quality_knobs();
        knobs.retain(|knob| knob.governor_steps.is_some());
        if let Some(governor) = &mut self.governor {
            governor.knobs.committed = knobs.into();
            governor.knobs.snapshot_dirty = false;
        }
    }

    /// Current governor values, also attached to encoded frames.
    #[must_use]
    pub fn governor_frame(&self) -> Option<GovernorFrame> {
        let governor = self.governor.as_ref()?;
        Some(GovernorFrame {
            state: governor.policy.state(),
            knobs: Arc::clone(&governor.knobs.committed),
            order: governor.policy.order(),
            spent: governor.policy.spent(),
            source: governor.policy.source(),
            budget: governor.policy.budget(),
            display: governor.display,
            mark: governor.policy.mark(),
            aerial_age: self
                .prepared
                .three_d()
                .and_then(PreparedSynthetic::aerial_age),
            chart_update: self
                .prepared
                .three_d()
                .and_then(PreparedSynthetic::pending_chart_update),
            chart_position: self
                .prepared
                .three_d()
                .and_then(PreparedSynthetic::pending_chart_position),
            chart_change: self
                .prepared
                .three_d()
                .and_then(PreparedSynthetic::pending_chart_change),
        })
    }
}

impl GovernorHost {
    pub(super) fn submitted(&mut self) {
        self.first_frame = false;
        self.world.submitted();
    }

    /// The world made this many updates in this time, with or without a picture to follow.
    pub(super) fn updated(&mut self, count: u32, took: Duration) {
        self.world.updated(count, took);
    }

    pub(super) fn refresh(&mut self) {
        self.knobs.apply_tier = true;
        self.knobs.snapshot_dirty = true;
    }

    /// Offer a completed sample's cost to the policy: the cost, and whether the
    /// policy admitted it.
    pub(super) fn observe(&mut self, sample: &FrameSample) -> Option<(FrameCost, bool)> {
        let frame = sample.governor.as_ref()?;
        let gpu = sample.gpu_pass_ns.as_ref().and_then(|timing| {
            let segment = match sample.native_segment.as_ref().map(NativeSegment::outcome) {
                Some(NativeOutcome::Timed([start, end])) => (end - start) * 1e9,
                Some(NativeOutcome::Pending | NativeOutcome::Failed) => return None,
                _ => 0.0,
            };
            let measured = timing.sum() + sample.gpu_present_ns.unwrap_or_default();
            // Passes can overlap. Use the timed output interval when available,
            // with a floor from passes that can outlast the output consumer. It
            // starts at the first pass and ends with the output, so it holds the
            // native segment between the two.
            let span = timing
                .timed_pass_span_nanoseconds()
                .map_or(measured + segment, |span| {
                    timing
                        .passes()
                        .iter()
                        .fold(span, |span, pass| span.max(pass.nanoseconds))
                });
            let scale_work =
                timing.bucket(TimingCategory::Forward) + timing.bucket(TimingCategory::Effects);
            // Discount the scale-dependent share by the same overlap. Gaps
            // and the separately timed native segment stay fixed on recovery.
            let scale_work = if span < measured {
                scale_work * (span / measured)
            } else {
                scale_work
            };
            let ns = |value| Duration::try_from_secs_f64(value * 1e-9).ok();
            Some((ns(span)?, ns(scale_work)?))
        });
        let Updates {
            count: updates,
            took: world,
        } = self.world.beside(sample);
        let processor = sample.render_cpu + world;
        let gpu = gpu.map(|(elapsed, scale_dependent)| FrameCost {
            elapsed,
            scale_dependent,
            processor,
            world,
            updates,
            source: TimingSource::Gpu,
        });
        #[cfg(not(target_arch = "wasm32"))]
        let gpu = gpu.or(Some(FrameCost {
            elapsed: processor,
            scale_dependent: Duration::ZERO,
            processor,
            world,
            updates,
            source: TimingSource::RenderCpu,
        }));
        let cost = gpu?;
        let admitted = self
            .policy
            .observe(sample.submission_order, frame.mark, cost);
        Some((cost, admitted))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Finished, Updates, WorldCost};
    use crate::runtime::tests::sample;

    /// On a page that shows every second refresh, all the updates can fall between two pictures.
    /// What a slow one took must not count after that.
    #[test]
    fn an_update_that_no_picture_was_made_of_holds_up_the_next() {
        let ms = Duration::from_millis;
        let mut world = WorldCost::default();
        let mut picture = sample(1);
        picture.tick_cpu = ms(12);
        world.updated(1, ms(12));
        world.submitted();
        assert_eq!(world.beside(&picture).took, ms(12));
        picture.completed_ticks = 0;
        assert_eq!(world.beside(&picture).took, ms(12));
        for _ in 0..2 {
            world.updated(1, ms(2));
            world.updated(0, ms(0));
            world.submitted();
        }
        let light = Updates {
            count: 1,
            took: ms(2),
        };
        assert_eq!(world.beside(&picture), light);
        // Nothing was due before this one, which stands beside those that waited.
        world.submitted();
        assert_eq!(world.beside(&picture), light);
        picture.world_threaded = true;
        assert_eq!(world.beside(&picture), Updates::default());
    }

    #[test]
    fn late_news_of_a_quick_picture_does_not_speak_against_the_chip() {
        let ms = Duration::from_millis;
        let finished = Finished::default();
        assert_eq!(finished.soonest(), None);
        for (order, elapsed) in (0..).zip([9, 3, 12, 11, 9, 14, 10, 9]) {
            finished.after(order, ms(elapsed));
        }
        assert_eq!(finished.soonest(), Some(ms(3)));
        // Eight slow ones in a row are the chip's own.
        for order in 8..16 {
            finished.after(order, ms(12));
        }
        assert_eq!(finished.soonest(), Some(ms(12)));
    }
}
