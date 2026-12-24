//! Short underwater shadows. The height map leaves most of its layer empty.
//! An independent near view stands beside it without another attachment or texture.

use super::{
    CAST_WIDTH_TEXELS, CascadeFit, DepthStore, FitInputs, FittedShadow, Mat4, Raster, RenderError,
    SHADOW_HEIGHT_SIZE, SHADOW_REFRACTED_SIZE, SIZE, SecondaryShadowCascade, ShadowCascades,
    ShadowPrepared, ShadowView, Vec3, kept,
};
use crate::contribution::SunLayerKey;

const _: () = assert!(SHADOW_HEIGHT_SIZE + SHADOW_REFRACTED_SIZE <= SIZE);
const RADIUS: f32 = 12.0;

impl CascadeFit {
    pub(super) fn metrics(&self, radius: f32, store: DepthStore) -> [f32; 4] {
        [
            radius,
            self.texel,
            self.span.recip(),
            (0.25 * self.texel / self.span).max(store.least_bias()),
        ]
    }
}

impl FitInputs {
    pub(super) fn refracted_direction(&self) -> Option<Vec3> {
        let index = self.refraction?;
        if self.profile.is_some_and(|(count, _)| count == 0) {
            return None;
        }
        let ray = self.rotation.row(2) / index;
        let up = (1.0 - ray.x * ray.x - ray.z * ray.z).max(0.0).sqrt();
        Some(Vec3::new(ray.x, up, ray.z))
    }

    pub(super) fn fit_refracted(&self, samples: &mut ShadowCascades) -> Result<(), RenderError> {
        if let Some(sun) = self.refracted_direction() {
            // The projector is local along the beam as well as across it.
            // A distant bank cannot hide a nearby submerged caster.
            let raster = Raster {
                size: SHADOW_REFRACTED_SIZE,
                upstream: 1.0,
                ..Raster::cascade(0, RADIUS)
            };
            let fit = raster.fit(self.camera, raster.sun(sun), None, self.store)?;
            samples.refracted_view_proj = fit.matrix.to_cols_array_2d();
            samples.refracted_metrics = fit.metrics(RADIUS, self.store);
        }
        Ok(())
    }
}

impl FittedShadow {
    pub(super) fn refracted_view(&self) -> Option<ShadowView> {
        let [radius, texel, ..] = self.samples.refracted_metrics;
        (radius > 0.0).then_some(ShadowView {
            light_view_proj: self.samples.refracted_view_proj,
            // This is a finite segment. Clip triangles at both depth planes.
            minimum_cast_width: [CAST_WIDTH_TEXELS * texel, 0.0, 1.0, 0.0],
            drawn_part: kept::Patch::WHOLE.corners(),
        })
    }

    pub(super) fn refracted_volume(&self) -> Option<SecondaryShadowCascade> {
        let view = self.refracted_view()?;
        Some(SecondaryShadowCascade::for_layer(
            Mat4::from_cols_array_2d(&view.light_view_proj),
            SunLayerKey::Refracted,
        ))
    }
}

impl ShadowPrepared {
    pub(in crate::synthetic) fn has_refracted_view(&self) -> bool {
        self.refracted.is_some()
    }
}
