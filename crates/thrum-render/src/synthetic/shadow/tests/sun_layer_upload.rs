use super::*;
use crate::contribution::{SecondaryViewRequest, SunLayer, SunLayerKey, ViewAir};
use crate::synthetic::secondary::upload_views;

fn camera(x: f32, y: f32) -> SyntheticView {
    SyntheticView::perspective(
        [x, y, 0.0],
        [x, y, -1.0],
        Vec3::Y.to_array(),
        1.0,
        1.0,
        0.1,
        200.0,
    )
    .unwrap()
    .with_history_reset(true)
}

fn inputs(x: f32) -> FitInputs {
    fit_inputs(
        &camera(x, 0.0).with_sun_shadow_profile(2, 32.0).unwrap(),
        (&[], None),
        Vec3::Y,
    )
    .unwrap()
}

fn point(p: Vec3) -> ShadowBounds {
    ShadowBounds::new(p.to_array(), p.to_array()).unwrap()
}

fn compare(
    layer: &SunLayer,
    fit: &FittedShadow,
    slot: Option<usize>,
    index: usize,
    key: SunLayerKey,
) {
    let base = if slot.is_some() {
        SECONDARY_CASCADES as usize
    } else {
        MAPS
    };
    let matrix = Mat4::from_cols_array_2d(&fit.caster_view(index, base).light_view_proj);
    let draw = if slot.is_some() {
        layer_volume(slot, index, matrix)
    } else {
        fit.caster_volume(index)
    };
    assert_eq!(draw.key, key);
    assert_eq!(layer.key, key);
    let size = if key == SunLayerKey::Height {
        SHADOW_HEIGHT_SIZE
    } else {
        SIZE
    } as f32;
    let inverse = matrix.inverse();
    for axis in [Vec3::X, Vec3::Y] {
        let scale = inverse.transform_vector3(axis).length() * 2.0 / size;
        assert!((scale - layer.metres_per_texel).abs() < scale * 1e-5);
        for sign in [-1.0, 1.0] {
            for delta in [-0.125, 0.0, 0.125] {
                let clip = sign * axis * (1.0 + 2.0 * delta / size) + Vec3::Z * 0.5;
                let bounds = point(inverse.project_point3(clip));
                assert_eq!(draw.overlaps(bounds), delta <= 0.0);
                assert_eq!(layer.overlaps(bounds), draw.overlaps(bounds));
            }
        }
    }
    // A caster above the range is held at its end, and one below it shades nothing.
    let upstream = point(inverse.project_point3(Vec3::Z * 2.0));
    assert!(layer.overlaps(upstream) && draw.overlaps(upstream));
    assert!(!draw.overlaps(point(inverse.project_point3(Vec3::NEG_Z))));
}

fn key(slot: Option<usize>, cascade: usize, sample: usize) -> SunLayerKey {
    SunLayerKey::Cascade {
        slot,
        cascade,
        sample,
    }
}

#[test]
fn refracted_layer_follows_the_bent_ray_and_preserves_every_air_layer() {
    let eye = camera(0.0, 0.0);
    for angle in [5.0_f32, 29.0, 89.0] {
        let (y, x) = angle.to_radians().sin_cos();
        let sun = Vec3::new(x, y, 0.0);
        let mut world = fit_inputs(&eye, (&[], None), sun).unwrap();
        let dry = world.fit(None).unwrap();
        world.refraction = Some(1.333);
        let wet = world.fit(None).unwrap();
        assert_eq!(dry.matrices, wet.matrices);
        let layers = wet.main_layers(true);
        let (extra, rest) = layers.as_slice().split_last().unwrap();
        assert_eq!(rest, dry.main_layers(true).as_slice());
        assert_eq!(extra.key, SunLayerKey::Refracted);
        let draw = wet.refracted_volume().unwrap();
        assert_eq!(draw.key, extra.key);
        assert!((extra.metres_per_texel - wet.samples.refracted_metrics[1]).abs() < 1e-6);
        let matrix = Mat4::from_cols_array_2d(&wet.samples.refracted_view_proj);
        let bend = (x / 1.333).asin();
        let ray = Vec3::new(bend.sin(), bend.cos(), 0.0);
        let delta = matrix.transform_vector3(ray);
        // It is drawn along the nearest step of the Sun.
        assert!(delta.truncate().length() < SUN_STEP / 16.0 && delta.z > 0.0);
        let view = eye.raster_projection();
        let volume = SunCasterVolume::new(view, sun).include_direction(ray);
        let upstream = point(Vec3::NEG_Z + ray * 4.0);
        assert!(volume.overlaps(upstream) && extra.overlaps(upstream) && draw.overlaps(upstream));
        assert_eq!(wet.main_layers(false), dry.main_layers(false));
        assert!(
            world
                .for_secondary(&eye, (2, 32.0))
                .fit(None)
                .unwrap()
                .refracted_view()
                .is_none()
        );
    }
}

#[test]
fn main_before_bounds_tracks_cut_samples_height_and_off_camera_cast() {
    let mut previous = None;
    // The first cascade steps between these two places.
    for x in [2.0, 2.07] {
        let world = inputs(x);
        let early = world.fit(None).unwrap();
        let layers = early.main_layers(true);
        assert_ne!(previous, Some(layers));
        previous = Some(layers);
        let deep = world
            .fit(Some(ShadowBounds::new([-300.0; 3], [500.0; 3]).unwrap()))
            .unwrap();
        // Only the last cascade reaches for the farthest caster.
        assert_eq!(early.matrices[0], deep.matrices[0]);
        assert_ne!(early.matrices[1].row(2), deep.matrices[1].row(2));
        assert_ne!(
            early.matrices[HEIGHT_LAYER].row(2),
            deep.matrices[HEIGHT_LAYER].row(2)
        );
        assert_eq!(layers, deep.main_layers(true));
        let layers = layers.as_slice();
        assert_eq!(layers.len(), 6);
        for (layer, (index, expected)) in layers.iter().zip([
            (0, key(None, 0, 0)),
            (1, key(None, 1, 0)),
            (MAPS, key(None, 0, 1)),
            (MAPS + 1, key(None, 0, 2)),
            (MAPS + 2, key(None, 0, 3)),
            (HEIGHT_LAYER, SunLayerKey::Height),
        ]) {
            compare(layer, &deep, None, index, expected);
        }
        let first = deep.matrices[0];
        let right = point(first.inverse().project_point3(Vec3::new(1.0, 0.0, 0.5)));
        assert!(layers[0].overlaps(right));
        assert!(!layers[3].overlaps(right));
        assert_eq!(early.main_layers(false).as_slice(), &layers[5..]);
        let caster = ShadowBounds::new([x - 0.1, 40.0, -25.0], [x + 0.1, 41.0, -24.0]).unwrap();
        let view = camera(x, 0.0).raster_projection();
        assert!(!caster.overlaps_clip(view.to_cols_array_2d()));
        assert!(SunCasterVolume::new(view, Vec3::Y).overlaps(caster));
        assert!(layers[1].overlaps(caster));
        assert!(
            layers[..5]
                .iter()
                .enumerate()
                .all(|(i, l)| l.overlaps(caster) == (i == 1))
        );
    }
}

#[test]
fn mirror_requests_use_stable_slots_current_reach_and_no_duplicate_height() {
    let world = inputs(0.0);
    let request = |y, count, reach| {
        Some(
            SecondaryViewRequest::new(&camera(0.0, y), [128, 64], None, ViewAir::Camera)
                .unwrap()
                .with_shadows(count, reach)
                .unwrap(),
        )
    };
    let upload = |maps, requests: [Option<SecondaryViewRequest>; 2]| {
        upload_views(requests.into_iter(), maps, |_, _| {
            (crate::contribution::SecondaryViewRecord::default(), None)
        })
        .unwrap()
    };
    let both = [request(-5.0, 1, 128.0), request(-10.0, 2, 16.0)];
    let (disabled, n) = upload(None, both);
    assert_eq!(n, 2);
    assert!(
        disabled[..n]
            .iter()
            .all(|f| f.sun_layers.as_slice().is_empty())
    );
    assert_eq!(upload(Some(&world), [None, None]).1, 0);
    let (single, n) = upload(Some(&world), [None, request(-10.0, 2, 128.0)]);
    assert_eq!(n, 1);
    assert_eq!(single[0].index, 1);
    let old = single[0].sun_layers.as_slice();
    assert_eq!(old.len(), 2);
    assert_eq!(old[0].key, key(Some(1), 0, 0));
    let (frames, n) = upload(Some(&world), both);
    assert_eq!(n, 2);
    assert_eq!(frames[0].sun_layers.as_slice().len(), 1);
    let local = frames[1].sun_layers.as_slice();
    assert_eq!(local.len(), 8);
    assert!((old[0].metres_per_texel - 8.0 * local[0].metres_per_texel).abs() < f32::EPSILON);
    for (slot, frame) in frames[..n].iter().enumerate() {
        let req = both[slot].as_ref().unwrap();
        let fit = world
            .for_secondary(&req.camera, (req.cascades, req.shadow_reach))
            .fit(Some(point(Vec3::Y * 300.0)))
            .unwrap();
        for (index, layer) in frame.sun_layers.as_slice().iter().enumerate() {
            let (cascade, sample) = if index < 2 {
                (index, 0)
            } else {
                ((index - 2) / 3, 1 + (index - 2) % 3)
            };
            compare(
                layer,
                &fit,
                Some(slot),
                index,
                key(Some(slot), cascade, sample),
            );
        }
    }
    let (zero, n) = upload(Some(&world), [request(-5.0, 0, 64.0), None]);
    assert_eq!(n, 1);
    assert_eq!(zero[0].sun_layers.as_slice(), []);
    assert_eq!(
        world.fit(None).unwrap().main_layers(false).as_slice()[0].key,
        SunLayerKey::Height
    );
}
