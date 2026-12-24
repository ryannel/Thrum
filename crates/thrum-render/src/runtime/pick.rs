//! Which thing drew a pixel, asked of a running host.

use super::{FrameHost, FrameTarget, FrameWorld, PreparedRenderer, SceneSource};
use crate::{
    contribution::SceneContribution,
    error::RenderError,
    extract::SourceTick,
    pick::{
        PickAsk, Picked, Thing, across,
        probe::{Probes, Scratch},
        taken::Taken,
    },
};

/// Pictures that a pick's private textures outlive the last question by.
const KEEP: u32 = 120;

/// Where questions wait, are recorded and come back. It is empty until somebody asks.
#[derive(Default)]
pub(super) struct Desk {
    asked: Option<PickAsk>,
    flying: Option<Box<Taken>>,
    landed: Option<Result<Picked, RenderError>>,
    scratch: Vec<Scratch>,
    generation: u64,
    idle: u32,
}

#[cfg(test)]
impl Desk {
    pub(super) fn is_empty(&self) -> bool {
        self.flying.is_none() && self.landed.is_none() && self.scratch.is_empty()
    }
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Ask what draws a pixel of the next picture. A later question replaces one that no picture
    /// has answered yet.
    pub fn ask_pick(&mut self, ask: PickAsk) {
        self.pick.asked = Some(ask);
    }

    /// The answer to the last question, once it is back from the GPU.
    pub fn take_pick(&mut self) -> Option<Result<Picked, RenderError>> {
        self.land_pick();
        self.pick.landed.take()
    }

    /// The box in pixels that a thing fills on the last picture of its size, if it was drawn.
    #[must_use]
    pub fn thing_box(&self, thing: &Thing, extent: [u32; 2]) -> Option<[f32; 4]> {
        if let Thing::Interface(row) = thing {
            let interface = self.interface.as_ref()?;
            let [across, down] = interface.drawn_extent()?;
            let scale = [
                extent[0] as f32 / across.max(1) as f32,
                extent[1] as f32 / down.max(1) as f32,
            ];
            let found = interface.row_box(*row)?;
            return Some(std::array::from_fn(|side| found[side] * scale[side % 2]));
        }
        match (&self.prepared, &self.slots.first()?.target) {
            (PreparedRenderer::ThreeD(scene), _) => {
                scene.thing_box(self.contribution.as_deref(), thing, extent)
            }
            (PreparedRenderer::TwoD(scene), FrameTarget::TwoD(target)) => {
                scene.thing_box(target, thing)
            }
            _ => None,
        }
    }

    /// Give a finished pick to whoever asked.
    pub(super) fn land_pick(&mut self) {
        let Some(taken) = &mut self.pick.flying else {
            return;
        };
        let Some(bytes) = taken.landing.take() else {
            return;
        };
        let taken = self.pick.flying.take().expect("a pick is on its way");
        let answer = bytes
            .map_err(|()| RenderError::Readback)
            .map(|bytes| taken.answer(&bytes))
            .map(|mut picked| {
                self.box_solids(&mut picked, taken.view_proj);
                picked
            });
        if let Some(answer) = self.source.picked(taken.ask.id, answer) {
            self.pick.landed = Some(answer);
        }
    }

    /// The solid thing of a 3D picture is only known now, so its box is found last.
    fn box_solids(&self, picked: &mut Picked, view_proj: Option<[[f32; 4]; 4]>) {
        if view_proj.is_none() {
            return;
        }
        for index in 0..picked.things.len() {
            if picked.things[index].bounds.is_none() {
                let found = self.thing_box(&picked.things[index].thing, picked.extent);
                picked.things[index].bounds = found;
            }
        }
    }

    /// Record a pick over the frame that was just submitted, when somebody asked for one.
    pub(super) fn record_pick(&mut self, slot: usize, source: SourceTick, submission: u64) {
        self.land_pick();
        if self.pick.flying.is_some() {
            return;
        }
        let Some(ask) = self.source.pick_asked().or_else(|| self.pick.asked.take()) else {
            self.pick.idle = self.pick.idle.saturating_add(1);
            if self.pick.idle > KEEP {
                self.pick.scratch = Vec::new();
            }
            return;
        };
        self.pick.idle = 0;
        if self.pick.generation != self.generation {
            self.pick.generation = self.generation;
            self.pick.scratch = Vec::new();
        }
        match self.record_ask(slot, ask, source, submission) {
            Ok(taken) => self.pick.flying = Some(Box::new(taken)),
            Err(error) => {
                if let Some(answer) = self.source.picked(ask.id, Err(error)) {
                    self.pick.landed = Some(answer);
                }
            }
        }
    }

    fn record_ask(
        &mut self,
        slot: usize,
        ask: PickAsk,
        source: SourceTick,
        submission: u64,
    ) -> Result<Taken, RenderError> {
        let target = &self.slots[slot].target;
        let extent = match target {
            FrameTarget::TwoD(target) => target.extent,
            FrameTarget::ThreeD(target) => {
                let texture = target.output_view().texture();
                [texture.width(), texture.height()]
            }
        };
        if ask.pixel[0] >= extent[0] || ask.pixel[1] >= extent[1] {
            return Err(RenderError::NoSuchPixel {
                pixel: ask.pixel,
                extent,
            });
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pick"),
            });
        let mut probes = Probes::new(&self.device, &mut encoder, &mut self.pick.scratch);
        let mut cut = false;
        if let Some(interface) = &self.interface
            && let Some(over) = interface.drawn_extent()
        {
            // The interface is painted at the size of the display, which may not be the scene's.
            probes.on(over, across(ask.pixel, extent, over));
            cut |= interface.pick(&mut probes);
        }
        let contribution: Option<&dyn SceneContribution> = self.contribution.as_deref();
        let (solids, view_proj, shaken) = match (&self.prepared, target) {
            (PreparedRenderer::ThreeD(scene), FrameTarget::ThreeD(target)) => {
                let (pick, shaken) = scene.pick(
                    &self.queue,
                    target,
                    contribution,
                    (ask.pixel, extent),
                    &mut probes,
                )?;
                cut |= pick.cut;
                (Some(pick.solids), Some(pick.view_proj), Some(shaken))
            }
            (PreparedRenderer::TwoD(scene), FrameTarget::TwoD(target)) => {
                probes.on(extent, ask.pixel);
                cut |= scene.pick(target, &mut probes);
                (None, None, None)
            }
            _ => return Err(RenderError::StaleTarget),
        };
        let (landing, layers) = probes.finish();
        self.queue.submit([encoder.finish()]);
        if let Some(shaken) = shaken {
            shaken.restore(&self.queue);
        }
        Ok(Taken {
            ask,
            source,
            submission,
            extent,
            layers,
            solids,
            cut,
            view_proj,
            landing,
        })
    }

    /// Tell the source where the things it marks are on the picture that was just submitted.
    pub(super) fn follow_marks(&mut self, slot: usize) {
        let marked = self.source.marked();
        if marked.is_empty() {
            return;
        }
        let extent = match &self.slots[slot].target {
            FrameTarget::TwoD(target) => target.extent,
            FrameTarget::ThreeD(target) => {
                let texture = target.output_view().texture();
                [texture.width(), texture.height()]
            }
        };
        let boxes = marked
            .iter()
            .map(|thing| match (&self.prepared, &self.slots[slot].target) {
                (PreparedRenderer::TwoD(scene), FrameTarget::TwoD(target))
                    if !matches!(thing, Thing::Interface(_)) =>
                {
                    scene.thing_box(target, thing)
                }
                _ => self.thing_box(thing, extent),
            })
            .collect();
        self.source.mark_boxes(extent, boxes);
    }
}
