//! One decision per camera or Sun layer, made before advancing a body.
use super::{ContributionFrame, Mat4, SecondaryViewFrame, ShadowBounds, Vec3, Visible};
use thrum_animation::{Tier, TierState};
use thrum_render::contribution::{SunLayerKey, SunLayers};

const CAMERA_MAIN: u64 = 0;

fn camera_key(slot: usize) -> u64 {
    1 + slot as u64
}

fn shadow_key(key: SunLayerKey) -> u64 {
    match key {
        SunLayerKey::Height => 1 << 32,
        SunLayerKey::Refracted => 3 << 32,
        SunLayerKey::Cascade {
            slot,
            cascade,
            sample,
        } => {
            let slot_id = slot.map_or(0, |s| s + 1) as u64;
            (2 << 32) | (slot_id << 16) | ((cascade as u64) << 8) | (sample as u64)
        }
    }
}

#[derive(Default)]
pub(super) struct Requests {
    committed: TierState,
    committed_tick: Option<u64>,
    tentative: TierState,
    tentative_tick: Option<u64>,
    views: Vec<(u64, f32)>,
    shadows: Vec<SunLayerKey>,
}

fn pixels(matrix: [[f32; 4]; 4], height: f32, centre: Vec3, radius: f32) -> f32 {
    let m = Mat4::from_cols_array_2d(&matrix);
    let depth = m.row(3).dot(centre.extend(1.));
    radius * height * m.row(1).truncate().length() / depth.max(f32::EPSILON)
}

impl Requests {
    pub(super) fn casts(&self, key: SunLayerKey) -> bool {
        self.shadows.contains(&key)
    }

    pub(super) fn casts_any(&self, of: impl Fn(SunLayerKey) -> bool) -> bool {
        self.shadows.iter().any(|&key| of(key))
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
                if !self.shadows.contains(&layer.key) {
                    self.shadows.push(layer.key);
                }
                self.views
                    .push((shadow_key(layer.key), diameter / layer.metres_per_texel));
            }
        }
    }

    fn resolve_tick(&mut self, tick: u64) -> Tier {
        if self.committed_tick == Some(tick) {
            self.tentative.clone_from(&self.committed);
            self.tentative_tick = self.committed_tick;
            return self.committed.sample(self.views.iter().copied());
        }
        if self.committed_tick.is_some_and(|old| tick < old) {
            self.tentative.clear();
        } else {
            self.tentative.clone_from(&self.committed);
        }
        self.tentative_tick = Some(tick);
        self.tentative.advance(self.views.iter().copied())
    }

    #[expect(clippy::cast_precision_loss, reason = "viewport fits exactly in f32")]
    pub(super) fn select(
        &mut self,
        tick: u64,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        visible: Visible,
        centre: Vec3,
        r: f32,
        bounds: Option<ShadowBounds>,
    ) -> Tier {
        self.views.clear();
        self.shadows.clear();
        if visible.main {
            self.views.push((
                CAMERA_MAIN,
                pixels(
                    frame.unjittered_view_proj,
                    frame.render_extent[1] as f32,
                    centre,
                    r,
                ),
            ));
        }
        let mut any = false;
        for view in views {
            if visible.in_view(view.index) {
                self.views.push((
                    camera_key(view.index),
                    pixels(
                        view.record.unjittered_view_proj,
                        view.record.extent[1],
                        centre,
                        r,
                    ),
                ));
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
        self.resolve_tick(tick)
    }

    pub(super) fn submitted(&mut self, advanced: bool) {
        if advanced {
            self.committed.clone_from(&self.tentative);
            self.committed_tick = self.tentative_tick;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn select_views(requests: &mut Requests, tick: u64, views: &[(u64, f32)]) -> Tier {
        requests.views.clear();
        requests.views.extend_from_slice(views);
        requests.resolve_tick(tick)
    }

    #[test]
    fn requests_rollback_on_unsubmitted_frame_reset_on_seek_and_drop_out_of_frustum() {
        let mut requests = Requests::default();

        // Tick 10: Far at 90 px, committed.
        assert_eq!(select_views(&mut requests, 10, &[(0, 90.0)]), Tier::Far);
        requests.submitted(true);

        // Tick 11: tentatively crosses to Mid (110 px), but frame is NOT submitted.
        assert_eq!(select_views(&mut requests, 11, &[(0, 110.0)]), Tier::Mid);
        requests.submitted(false);

        // Tick 11 retried at 100 px (inside Far->Mid hysteresis band): must still be Far
        // because the unsubmitted tick 11 rolled back.
        assert_eq!(select_views(&mut requests, 11, &[(0, 100.0)]), Tier::Far);
        requests.submitted(true);

        // Repeated draw on the same tick 11 at 110 px returns Mid purely without mutating
        // committed state; a second draw on tick 11 at 100 px still sees Far.
        assert_eq!(select_views(&mut requests, 11, &[(0, 110.0)]), Tier::Mid);
        assert_eq!(select_views(&mut requests, 11, &[(0, 100.0)]), Tier::Far);

        // Tick 12: crosses to Near (200 px) and commits.
        assert_eq!(select_views(&mut requests, 12, &[(0, 200.0)]), Tier::Near);
        requests.submitted(true);

        // Tick 13: leaves main frustum (empty views) -> drops back to Far.
        assert_eq!(select_views(&mut requests, 13, &[]), Tier::Far);
        requests.submitted(true);

        // Tick 14: re-enters main frustum at 150 px -> Mid, not stale Near.
        assert_eq!(select_views(&mut requests, 14, &[(0, 150.0)]), Tier::Mid);
        requests.submitted(true);

        // Backward seek to tick 5 at 100 px -> resets hysteresis, so Far (not stale Mid).
        assert_eq!(select_views(&mut requests, 5, &[(0, 100.0)]), Tier::Far);
    }
}
