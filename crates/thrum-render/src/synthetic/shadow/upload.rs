//! Share the drawing layout and fitted caster matrices with contribution upload.
use super::{
    FitInputs, FittedShadow, HEIGHT_LAYER, MAPS, Mat4, OUTLINE_EXTRA, RenderError,
    SECONDARY_CASCADES, SECONDARY_LAYERS, SHADOW_HEIGHT_SIZE, SHADOW_REFRACTED_SIZE, SIZE,
    SecondaryShadowCascade, ShadowPrepared, SyntheticView, Vec3, drawing_layers, layer_sample,
    outline_count,
};
use crate::contribution::{SunLayerKey, SunLayers};
use crate::shader_constants::{SUN_CASCADE_COUNT, SUN_OUTLINE_SAMPLES};

const MAIN_LAYERS: usize = (SUN_CASCADE_COUNT * SUN_OUTLINE_SAMPLES + 2) as usize;

pub(in crate::synthetic) fn layer_volume(
    slot: Option<usize>,
    index: usize,
    matrix: Mat4,
) -> SecondaryShadowCascade {
    let key = if slot.is_none() && index == HEIGHT_LAYER {
        SunLayerKey::Height
    } else {
        let base = if slot.is_some() {
            SECONDARY_CASCADES as usize
        } else {
            MAPS
        };
        let (cascade, sample) = layer_sample(index, base);
        SunLayerKey::Cascade {
            slot,
            cascade,
            sample,
        }
    };
    SecondaryShadowCascade::for_layer(matrix, key)
}

impl FittedShadow {
    pub(super) fn main_layers(&self, cascades: bool) -> SunLayers<MAIN_LAYERS> {
        let mut layers = SunLayers::default();
        let count = if cascades { self.count } else { 0 };
        let outlines = outline_count(count, self.samples.profile[1]);
        for index in drawing_layers(count, outlines) {
            let index = index as usize;
            layers.push(
                &self.caster_volume(index),
                if index == HEIGHT_LAYER {
                    SHADOW_HEIGHT_SIZE
                } else {
                    SIZE
                },
            );
        }
        if cascades && let Some(view) = self.refracted_volume() {
            layers.push(&view, SHADOW_REFRACTED_SIZE);
        }
        layers
    }
}

impl FitInputs {
    pub(in crate::synthetic) fn for_secondary(
        &self,
        camera: &SyntheticView,
        profile: (u32, f32),
    ) -> Self {
        Self {
            camera: Vec3::from_array(camera.camera_position()),
            profile: Some(profile),
            refraction: None,
            ..*self
        }
    }

    pub(in crate::synthetic) fn local_layers(
        &self,
        slot: usize,
    ) -> Result<SunLayers<{ SECONDARY_LAYERS as usize }>, RenderError> {
        let mut layers = SunLayers::default();
        let (count, reach) = self.profile.expect("secondary profile");
        if count != 0 {
            let fit = self.fit(None)?;
            let end = SECONDARY_CASCADES + outline_count(count, reach) * OUTLINE_EXTRA;
            for index in (0..count).chain(SECONDARY_CASCADES..end) {
                let index = index as usize;
                let view = fit.caster_view(index, SECONDARY_CASCADES as usize);
                let matrix = Mat4::from_cols_array_2d(&view.light_view_proj);
                layers.push(&layer_volume(Some(slot), index, matrix), SIZE);
            }
        }
        Ok(layers)
    }
}

impl ShadowPrepared {
    pub(in crate::synthetic) fn main_layers(&self, cascades: bool) -> SunLayers<MAIN_LAYERS> {
        self.inputs()
            .fit(None)
            .as_ref()
            .unwrap_or(&self.fitted)
            .main_layers(cascades)
    }
}
