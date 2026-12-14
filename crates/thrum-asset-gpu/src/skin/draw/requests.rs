//! One decision per camera or Sun layer, made before advancing a body.
use super::{ContributionFrame, Mat4, SecondaryViewFrame, ShadowBounds, Vec3, Visible};
use thrum_animation::Tier;
use thrum_render::contribution::{SunLayerKey, SunLayers};

#[derive(Default)]
pub(super) struct Requests {
    cameras: [Tier; 5],
    shadows: Vec<(SunLayerKey, Tier)>,
    pending: Vec<(SunLayerKey, Tier)>,
}

fn pixels(matrix: [[f32; 4]; 4], height: f32, centre: Vec3, radius: f32) -> f32 {
    let m = Mat4::from_cols_array_2d(&matrix);
    let depth = m.row(3).dot(centre.extend(1.));
    radius * height * m.row(1).truncate().length() / depth.max(f32::EPSILON)
}

impl Requests {
    pub(super) fn casts(&self, key: SunLayerKey) -> bool {
        self.shadows.iter().any(|&(k, _)| k == key)
    }

    fn layers<const N: usize>(
        &mut self,
        layers: &SunLayers<N>,
        bounds: ShadowBounds,
        diameter: f32,
        local: bool,
        any: bool,
    ) {
        for layer in layers.as_slice() {
            let reaches = if layer.key == SunLayerKey::Height {
                any
            } else {
                local
            };
            if reaches && layer.overlaps(bounds) {
                let previous = self
                    .shadows
                    .iter()
                    .find(|&&(k, _)| k == layer.key)
                    .map_or(Tier::Far, |&(_, t)| t);
                self.pending.push((
                    layer.key,
                    previous.select(diameter / layer.metres_per_texel),
                ));
            }
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "viewport fits exactly in f32")]
    pub(super) fn select(
        &mut self,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        visible: Visible,
        centre: Vec3,
        r: f32,
        bounds: Option<ShadowBounds>,
    ) -> Tier {
        let mut richest = Tier::Far;
        if visible.main {
            self.cameras[0] = self.cameras[0].select(pixels(
                frame.unjittered_view_proj,
                frame.render_extent[1] as f32,
                centre,
                r,
            ));
            richest = self.cameras[0];
        }
        let mut any = false;
        for view in views {
            if visible.in_view(view.index) {
                let t = &mut self.cameras[1 + view.index];
                *t = t.select(pixels(
                    view.record.unjittered_view_proj,
                    view.record.extent[1],
                    centre,
                    r,
                ));
                richest = richest.max(*t);
            }
            if let Some(b) = bounds {
                let local = view.sun_casters.is_some_and(|v| v.overlaps(b));
                any |= local;
                self.layers(&view.sun_layers, b, 2. * r, local, local);
            }
        }
        if let Some(b) = bounds {
            let local = frame.sun_casters.is_some_and(|v| v.overlaps(b));
            self.layers(&frame.sun_layers, b, 2. * r, local, local || any);
        }
        std::mem::swap(&mut self.shadows, &mut self.pending);
        self.pending.clear();
        self.shadows.iter().fold(richest, |t, &(_, s)| t.max(s))
    }

    pub(super) fn has_shadow(&self) -> bool {
        !self.shadows.is_empty()
    }
}

impl super::Moved {
    pub(super) fn phase(
        &mut self,
        source: &super::super::Locomoted,
        rig: &thrum_animation::Locomotion,
        base: Mat4,
        frame: &ContributionFrame,
    ) -> thrum_animation::ClipPhase {
        let (tick, alpha) = super::presented(source, frame);
        let dt = frame.time.tick_duration.as_secs_f32();
        let end = tick + 1;
        if self
            .playback
            .as_ref()
            .is_some_and(|(at, bits, _)| *at > end || *bits != dt.to_bits())
        {
            self.playback = None;
        }
        let (at, _, playback) = self.playback.get_or_insert_with(|| {
            let start = source.start;
            (
                start,
                dt.to_bits(),
                thrum_animation::Playback::new(
                    rig,
                    source.entity,
                    base,
                    dt,
                    start,
                    (source.committed)(start),
                ),
            )
        });
        while *at < end {
            *at += 1;
            playback.advance(rig, (source.committed)(*at));
        }
        playback.sample(rig, alpha)
    }
}
