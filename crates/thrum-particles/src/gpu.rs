//! A pair of skippable passes. The upload is tentative until the consuming
//! encoder is submitted. Preparation does not touch the live birth rings.
mod layout;
mod packing;
mod prepare;

use crate::{Error, History, Kind, Source, Status};
use std::sync::{Arc, Mutex};
use thrum_render::{
    atmosphere::EnvironmentProducts,
    contribution::{
        ContributionFrame, ContributionPasses, EffectGraph, QualityError, QualityInvalidation,
        QualityKnob, QualitySettings, SceneContribution, SceneDrawStage, SceneSurface,
    },
    runtime::FrameError,
};

/// Percentage of each accepted batch drawn. Zero skips the pair of passes.
pub const BUDGET: &str = "particles.budget";

/// Read-only access to the accepted and refused counts after the scene has
/// taken ownership of the contribution.
#[derive(Clone, Default)]
pub struct Report(Arc<Mutex<Status>>);

impl Report {
    /// Counts from the most recent submission, never the tentative encoder.
    pub fn status(&self) -> Status {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The scene attachment for airborne effects. Add to the contribution list
/// after water and before clouds. Kinds are in back-to-front blend order.
pub struct Particles {
    source: Box<dyn Source>,
    history: History,
    report: Report,
    quality: QualitySettings,
    gpu: Option<Prepared>,
}

fn quality(kinds: &[Kind]) -> QualitySettings {
    let knobs = if kinds.is_empty() {
        vec![]
    } else {
        vec![QualityKnob {
            name: BUDGET.into(),
            effect: "Percentage of particles shown from each birth",
            value: 100,
            range: 0..=100,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([100, 60, 30]),
        }]
    };
    QualitySettings::new(knobs).expect("one bounded particle budget")
}

impl Particles {
    /// Prepare a fixed set of kinds and a read-only source of committed causes.
    ///
    /// # Errors
    /// Invalid kinds or a capacity outside the addressable range.
    pub fn new(kinds: &[Kind], source: impl Source + 'static) -> Result<Self, Error> {
        let history = History::new(kinds)?;
        Ok(Self {
            source: Box::new(source),
            history,
            report: Report::default(),
            quality: quality(kinds),
            gpu: None,
        })
    }

    /// Retain this handle before moving the attachment into a scene.
    pub fn report(&self) -> Report {
        self.report.clone()
    }

    /// Submitted and staged births for a host retaining the contribution.
    pub fn history(&self) -> &History {
        &self.history
    }
}

struct Prepared {
    queue: wgpu::Queue,
    environment: EnvironmentProducts,
    place: wgpu::ComputePipeline,
    flight: wgpu::BindGroup,
    draw: wgpu::RenderPipeline,
    coverage: wgpu::BindGroup,
    clock: wgpu::Buffer,
    staging: wgpu::Buffer,
    records: wgpu::Buffer,
    kinds: wgpu::Buffer,
    upload: packing::Upload,
    resident: bool,
    width: u32,
}

impl SceneContribution for Particles {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: !self.history.rings.is_empty(),
            compute: false,
        }
    }
    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        Vec::new()
    }

    fn effect_graph(&self) -> EffectGraph {
        layout::graph(packing::capacity(&self.history))
    }

    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.quality.knobs().to_vec()
    }
    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        self.quality.set(name, value)
    }
    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        self.quality.commit()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let gpu = Prepared::stage(surface, &self.history)?;
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |owner: &mut Self| owner.gpu = gpu,
        ))
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.gpu = Prepared::stage(surface, &self.history)?;
        Ok(())
    }

    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        self.history
            .begin(frame.generation, frame.time, self.source.as_ref());
        let budget = self.quality.knobs()[0].value;
        gpu.upload.pack(&self.history, !gpu.resident, budget);
        if gpu.upload.groups != 0 {
            gpu.queue.write_buffer(
                &gpu.clock,
                0,
                bytemuck::bytes_of(&packing::Clock::from(frame.time)),
            );
            gpu.upload
                .write(&gpu.queue, encoder, &gpu.staging, &gpu.records, &gpu.kinds);
        }
    }

    fn after_opaque_runs(&self, _index: usize, _frame: &ContributionFrame) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.upload.groups != 0)
    }

    fn encode_after_opaque(
        &mut self,
        _index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        let gpu = self.gpu.as_ref().expect("prepared particle dispatch");
        pass.set_pipeline(&gpu.place);
        pass.set_bind_group(2, gpu.environment.group(frame.exposure_side), &[]);
        pass.set_bind_group(3, &gpu.flight, &[]);
        let n = gpu.upload.groups;
        pass.dispatch_workgroups(n.min(gpu.width), n.div_ceil(gpu.width), 1);
    }

    fn draw_after_opaque(
        &self,
        _index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        _frame: &ContributionFrame,
    ) {
        let gpu = self.gpu.as_ref().expect("prepared particle draw");
        pass.set_pipeline(&gpu.draw);
        pass.set_bind_group(2, &gpu.coverage, &[]);
        pass.draw(0..4, 0..gpu.upload.instances);
    }

    fn submitted(&mut self, _history_advanced: bool) {
        if let Some(gpu) = &mut self.gpu {
            gpu.resident = gpu.upload.groups != 0;
            self.history.submitted();
            let status = self.history.status();
            *self
                .report
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = status;
        }
    }
}
