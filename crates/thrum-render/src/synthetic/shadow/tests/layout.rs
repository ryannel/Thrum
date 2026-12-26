use super::*;

fn view(eye: Vec3, target: Vec3, fov: f32, near: f32, far: f32) -> SyntheticView {
    SyntheticView::perspective(
        eye.to_array(),
        target.to_array(),
        Vec3::Y.to_array(),
        fov,
        1.5,
        near,
        far,
    )
    .unwrap()
}

#[test]
fn sun_cascade_layout_is_radial_steps_by_whole_texels_and_measures_upstream() {
    let eye = Vec3::new(61.18, 35.91, -27.8);
    let a = view(eye, eye + Vec3::NEG_Z, 0.7, 0.1, 5000.0);
    let b = view(eye, eye + Vec3::new(5.0, 7.0, 3.0), 1.1, 0.8, 100.0);
    let moved = view(
        eye + Vec3::ONE,
        eye + Vec3::ONE + Vec3::NEG_Z,
        0.7,
        0.1,
        2000.0,
    );
    for degrees in [1.0_f32, 5.0, 35.0, 90.0] {
        let (y, z) = degrees.to_radians().sin_cos();
        let sun = Vec3::new(0.0, y, z);
        let upstream = eye + sun * 7000.0;
        let bounds = ShadowBounds::new(
            (upstream - Vec3::ONE).to_array(),
            (upstream + Vec3::ONE).to_array(),
        )
        .unwrap();
        let fit = |camera: &SyntheticView| {
            fit_inputs(camera, (&[], None), sun)
                .fit(Some(bounds))
                .unwrap()
        };
        let original = fit(&a);
        let turned = fit(&b);
        let translated = fit(&moved);
        assert_eq!(
            original
                .matrices
                .map(|m| m.to_cols_array().map(f32::to_bits)),
            turned.matrices.map(|m| m.to_cols_array().map(f32::to_bits))
        );
        assert_eq!(original.samples.profile[0], SUN_CASCADE_COUNT as f32);
        assert_eq!(original.samples.profile[1], RECEIVER_REACH);
        for (index, &[radius, texel, _, _]) in original.samples.cascade_metrics.iter().enumerate() {
            let matrix = original.matrices[index];
            if index > 0 {
                assert_eq!(radius, 2.0 * original.samples.cascade_metrics[index - 1][0]);
                assert_eq!(texel, 2.0 * original.samples.cascade_metrics[index - 1][1]);
            }
            let half_width = matrix.row(0).truncate().length().recip();
            assert!(
                (half_width
                    - radius
                    - (CASCADE_GUARD_TEXELS + CASCADE_CENTRE_ALLOWANCE_TEXELS) * texel)
                    .abs()
                    < 5e-4
            );
            let centre_in_texels = (matrix.project_point3(eye) * (SIZE as f32 * 0.5)).abs();
            let steps = (translated.matrices[index].w_axis - matrix.w_axis)
                * (SIZE as f32 * 0.5 / CASCADE_STEP_TEXELS as f32);
            for axis in 0..2 {
                assert!(centre_in_texels[axis] <= CASCADE_CENTRE_ALLOWANCE_TEXELS);
                assert!((steps[axis] - steps[axis].round()).abs() < 1e-4, "{steps}");
            }
            // Every receiver, and a blocker as far above it as this map is asked about.
            for along in [-1.0, 0.0, 1.0, 1.0 + 1.7] {
                let depth = matrix.project_point3(eye + sun * along * radius).z;
                assert!((0.0..1.0).contains(&depth), "{along} radii: {depth}");
            }
            let reaches = matrix.project_point3(upstream).z <= 1.0;
            assert_eq!(reaches, 7000.0 < UPSTREAM_RADII * radius || index == 9);
        }
    }
}

#[test]
fn sun_cascade_layout_preserves_the_guard_in_every_drawing() {
    let check = |fit: &FittedShadow, eye: Vec3| {
        let layers = drawing_layers(fit.count, outline_count(fit.count, fit.samples.profile[1]));
        for layer in layers.filter(|&layer| layer as usize != HEIGHT_LAYER) {
            let (cascade, sample) = layer_sample(layer as usize, MAPS);
            let radius = f64::from(fit.samples.cascade_metrics[cascade][0]);
            let matrix =
                Mat4::from_cols_array_2d(&fit.caster_view(layer as usize, MAPS).light_view_proj);
            for axis in 0..2 {
                // An orthographic row reaches its two extrema over the receiver
                // ball along that row's normal. Use the actual drawing with no
                // phase correction, including the first sample shaders read.
                let row = matrix.row(axis).as_dvec4();
                let centre = row.dot(eye.as_dvec3().extend(1.0)).abs();
                let edge = centre + radius * row.truncate().length();
                let margin = (1.0 - edge) * (f64::from(SIZE) * 0.5);
                assert!(
                    margin >= f64::from(CASCADE_GUARD_TEXELS),
                    "cascade {cascade}, drawing {sample}, axis {axis}, eye {eye:?}: {margin} texels"
                );
            }
        }
    };
    let input = |eye, sun| {
        fit_inputs(
            &view(eye, eye + Vec3::NEG_Z, 0.7, 0.1, 5000.0),
            (&[], None),
            sun,
        )
    };
    let review_eye = Vec3::new(0.0, 0.0, -0.001_945_409_6);
    check(&input(review_eye, Vec3::Y).fit(None).unwrap(), review_eye);

    for degrees in [1.0_f32, 5.0, 35.0, 90.0] {
        let (y, z) = degrees.to_radians().sin_cos();
        let sun = Vec3::new(0.0, y, z);
        let origin = input(Vec3::ZERO, sun);
        let fit = origin.fit(None).unwrap();
        for [_, texel, _, _] in fit.samples.cascade_metrics {
            // Either side of where a raster steps, in every cascade's own phase.
            for x in [47.99, 48.01, 111.99, 112.01, 127.99, 128.01] {
                for y in [-207.99, -208.01, 15.99, 16.01, 127.99, 128.01] {
                    let eye = origin.rotation.transpose().transform_vector3(Vec3::new(
                        x * texel,
                        y * texel,
                        10.0,
                    ));
                    check(&input(eye, sun).fit(None).unwrap(), eye);
                }
            }
        }
    }
}

#[test]
fn sun_cascade_layout_places_the_four_drawings_on_a_rotated_grid() {
    let camera = view(Vec3::ZERO, Vec3::NEG_Z, 0.7, 0.1, 100.0);
    let fit = fit_inputs(&camera, (&[], None), Vec3::Y).fit(None).unwrap();
    assert_eq!(outline_count(SUN_CASCADE_COUNT, RECEIVER_REACH), 3);
    assert_eq!(outline_count(1, 128.0), 0);
    assert_eq!(outline_count(2, 16.0), 2);

    let expected = [
        [-0.125, -0.375],
        [0.375, -0.125],
        [-0.375, 0.125],
        [0.125, 0.375],
    ];
    for cascade in 0..3 {
        let mut drawings = [0; 4];
        drawings[0] = cascade;
        for (sample, layer) in drawings.iter_mut().enumerate().skip(1) {
            *layer = MAPS + 3 * cascade + sample - 1;
        }
        for (layer, [x, y]) in drawings.into_iter().zip(expected) {
            let draw = fit.caster_view(layer, MAPS);
            let matrix = Mat4::from_cols_array_2d(&draw.light_view_proj);
            let phase = matrix.w_axis * (SIZE as f32 / 2.0);
            let phase = phase - (phase / 16.0).round() * 16.0;
            assert!((-phase.x - x).abs().max((phase.y - y).abs()) < 1e-4);
            assert_eq!(matrix.row(2), fit.matrices[cascade].row(2));
            assert_eq!(
                draw.minimum_cast_width,
                fit.caster_view(cascade, MAPS).minimum_cast_width
            );
        }
    }
}

#[test]
fn sun_cascade_layout_profiles_and_bias() {
    let camera = view(Vec3::ZERO, Vec3::NEG_Z, 0.7, 0.1, 100.0);
    for count in [0, 1, 3, SUN_CASCADE_COUNT] {
        let selected = camera.with_sun_shadow_profile(count, 128.0).unwrap();
        let fit = fit_inputs(&selected, (&[], None), Vec3::Y)
            .fit(None)
            .unwrap();
        assert_eq!(fit.samples.profile[..2], [count as f32, 128.0]);
        for (index, metrics) in fit.samples.cascade_metrics[..count as usize]
            .iter()
            .enumerate()
        {
            let [radius, texel, inverse_depth, bias] = *metrics;
            assert_eq!(
                radius,
                128.0 / (1_u32 << (count as usize - index - 1)) as f32
            );
            // Sixteen bits step well within a quarter of a texel at every scale, so the store never
            // sets the bias.
            assert!(DepthStore::Held.least_bias() < texel * inverse_depth * 0.25);
            assert!((bias - texel * inverse_depth * 0.25).abs() <= bias * 2.0 * f32::EPSILON);
            assert_eq!(
                fit.caster_view(index, MAPS).minimum_cast_width[0],
                texel * CAST_WIDTH_TEXELS
            );
        }
        assert!(
            fit.samples.cascade_metrics[count as usize..]
                .iter()
                .flatten()
                .all(|&value| value.to_bits() == 0)
        );
        assert_eq!(
            fit.caster_view(HEIGHT_LAYER, MAPS).minimum_cast_width[0],
            0.0
        );
    }
    for reach in [0.0, -1.0, f32::INFINITY, f32::NAN] {
        assert!(camera.with_sun_shadow_profile(1, reach).is_err());
    }
    assert!(
        camera
            .with_sun_shadow_profile(SUN_CASCADE_COUNT + 1, 128.0)
            .is_err()
    );
    const { assert!(CAST_WIDTH_TEXELS >= std::f32::consts::SQRT_2) };
}

#[derive(Default)]
pub(super) struct Geometry {
    vertices: Vec<crate::synthetic::SyntheticVertex>,
    indices: Vec<u32>,
}

impl Geometry {
    fn triangle(&mut self, positions: [Vec3; 3]) {
        for position in positions {
            self.indices
                .push(u32::try_from(self.vertices.len()).unwrap());
            self.vertices.push(crate::synthetic::SyntheticVertex {
                position: position.to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                tangent: [1.0, 0.0, 0.0, 1.0],
            });
        }
    }

    fn quad(&mut self, [a, b, c, d]: [Vec3; 4]) {
        self.triangle([a, b, c]);
        self.triangle([a, c, d]);
    }

    pub(super) fn box_at(&mut self, centre: Vec3, size: Vec3) {
        for axis in 0..3 {
            let u = Vec3::AXES[(axis + 1) % 3];
            let v = Vec3::AXES[(axis + 2) % 3];
            for side in [-1.0, 1.0] {
                let n = side * Vec3::AXES[axis];
                let mut face = [n - u - v, n + u - v, n + u + v, n - u + v]
                    .map(|point| centre + 0.5 * size * point);
                if side < 0.0 {
                    face.swap(1, 3);
                }
                self.quad(face);
            }
        }
    }

    fn radial(&mut self, sphere: bool) {
        const SIDES: usize = 24;
        const RINGS: usize = 12;
        let point = |ring: usize, side: usize| {
            let longitude = (side % SIDES) as f32 * std::f32::consts::TAU / SIDES as f32;
            let (z, x) = longitude.sin_cos();
            if sphere {
                if ring == 0 {
                    return Vec3::NEG_Y;
                }
                if ring == RINGS {
                    return Vec3::Y;
                }
                let latitude = (ring as f32 / RINGS as f32 - 0.5) * std::f32::consts::PI;
                let (y, radius) = latitude.sin_cos();
                Vec3::new(radius * x, y, radius * z)
            } else {
                Vec3::new(x, if ring == 0 { -2.0 } else { 2.0 }, z)
            }
        };
        let rings = if sphere { RINGS } else { 1 };
        for ring in 0..rings {
            for side in 0..SIDES {
                self.quad([
                    point(ring, side),
                    point(ring, side + 1),
                    point(ring + 1, side + 1),
                    point(ring + 1, side),
                ]);
                if !sphere {
                    self.triangle([Vec3::NEG_Y * 2.0, point(0, side), point(0, side + 1)]);
                    self.triangle([Vec3::Y * 2.0, point(1, side + 1), point(1, side)]);
                }
            }
        }
    }

    pub(super) fn mesh(self) -> crate::synthetic::SyntheticMesh {
        crate::synthetic::SyntheticMesh {
            vertices: self.vertices,
            indices: self.indices,
        }
    }

    fn width(&self) -> f32 {
        let bounds = self.vertices.iter().fold(
            [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)],
            |[lo, hi], vertex| {
                let position = Vec3::from_array(vertex.position);
                [lo.min(position), hi.max(position)]
            },
        );
        cast_width::measure(&self.vertices, &self.indices, bounds.map(|p| p.to_array()))
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "The test geometry is bounded to a few grid cells"
    )]
    fn covers_grid_centre(&self, rotation: Mat4, scale: f32, offset: glam::Vec2) -> bool {
        self.indices.as_chunks::<3>().0.iter().any(|triangle| {
            let points = triangle.map(|index| {
                let position = Vec3::from_array(self.vertices[index as usize].position);
                rotation.transform_vector3(position * scale).truncate() + offset
            });
            let min = points[0]
                .min(points[1])
                .min(points[2])
                .ceil()
                .to_array()
                .map(|v| v as i32);
            let max = points[0]
                .max(points[1])
                .max(points[2])
                .floor()
                .to_array()
                .map(|v| v as i32);
            (min[0]..=max[0]).any(|x| {
                (min[1]..=max[1]).any(|y| {
                    let p = glam::Vec2::new(x as f32, y as f32);
                    let [a, b, c] = points;
                    let signs = [
                        (b - a).perp_dot(p - a),
                        (c - b).perp_dot(p - b),
                        (a - c).perp_dot(p - c),
                    ];
                    signs.iter().all(|&sign| sign >= 0.0) || signs.iter().all(|&sign| sign <= 0.0)
                })
            })
        })
    }
}

/// The search passes over a run of triangles whose ball lies out of reach. Here the post that decides the width
/// shares its run with a box far away, and the run nearest its middle is of pebbles beside it.
#[test]
fn sun_cascade_layout_cast_width_reaches_a_triangle_far_from_the_middle_of_its_run() {
    let mut scene = Geometry::default();
    for _ in 0..8 {
        scene.box_at(Vec3::new(1.5, 0.0, 0.0), Vec3::splat(0.25));
    }
    scene.box_at(Vec3::ZERO, Vec3::new(2.0, 10.0, 2.0));
    for z in [20.0, 20.0, -20.0] {
        scene.box_at(Vec3::new(0.0, 0.0, z), Vec3::splat(0.25));
    }
    scene.box_at(Vec3::new(-1.5, 0.0, 0.0), Vec3::splat(0.25));
    let width = scene.width();
    assert!((width - 2.0).abs() < 1e-5, "cast width {width}");
}

/// Two boxes that each lack the face towards -x. The larger one's mouth stands in the middle of both, so the search
/// samples points in the very plane of the opening.
#[test]
fn sun_cascade_layout_cast_width_counts_a_box_whose_mouth_holds_a_sample() {
    let mut boxes = Geometry::default();
    for (centre, size) in [
        (Vec3::ZERO, Vec3::splat(2.0)),
        (Vec3::new(0.5, 2.0, 0.0), Vec3::new(1.0, 3.0, 3.0)),
    ] {
        let start = boxes.indices.len();
        boxes.box_at(centre, size);
        boxes.indices.drain(start..start + 6);
    }
    let width = boxes.width();
    assert!((width - 3.0).abs() < 1e-5, "cast width {width}");
}

/// A closed mesh with thin walls casts by what it holds. A plate holds nothing.
#[test]
fn sun_cascade_layout_cast_width_of_a_vessel_is_what_it_holds_and_not_its_wall() {
    let wall = 0.02;
    let mut crate_ = Geometry::default();
    crate_.box_at(Vec3::Y * (wall / 2.0), Vec3::new(1.0, wall, 1.0));
    for side in [-1.0, 1.0] {
        let out = side * (0.5 - wall / 2.0);
        crate_.box_at(Vec3::new(out, 0.5, 0.0), Vec3::new(wall, 1.0, 1.0));
        crate_.box_at(Vec3::new(0.0, 0.5, out), Vec3::new(1.0, 1.0, wall));
    }
    let width = crate_.width();
    assert!((0.8..=1.0).contains(&width), "crate {width}");

    let mut plate = Geometry::default();
    plate.box_at(Vec3::ZERO, Vec3::new(1.0, wall, 1.0));
    let width = plate.width();
    assert!(width <= wall, "plate {width}");
}

#[test]
fn sun_cascade_layout_cast_width_uses_triangles_and_covers_texel_centres() {
    let mut box_mesh = Geometry::default();
    box_mesh.box_at(Vec3::ZERO, Vec3::new(4.0, 2.0, 3.0));
    let mut post = Geometry::default();
    post.box_at(Vec3::ZERO, Vec3::new(2.0, 10.0, 2.0));
    for side in [-1.0, 1.0] {
        post.box_at(Vec3::new(2.0 * side, 2.5, 0.0), Vec3::new(3.0, 1.0, 1.0));
    }
    let mut sphere = Geometry::default();
    sphere.radial(true);
    let mut cylinder = Geometry::default();
    cylinder.radial(false);
    let mut sheet = Geometry::default();
    sheet.quad([
        Vec3::new(-2.0, 0.0, -1.0),
        Vec3::new(-2.0, 0.0, 1.0),
        Vec3::new(2.0, 0.0, 1.0),
        Vec3::new(2.0, 0.0, -1.0),
    ]);
    for (name, geometry) in [
        ("box", &box_mesh),
        ("sphere", &sphere),
        ("cylinder", &cylinder),
        ("post with arms", &post),
        ("sheet", &sheet),
    ] {
        let width = geometry.width();
        assert!((1.5..=2.0).contains(&width), "{name} cast width {width}");
    }
    // One vertex a rounding step out of place leaves a crack, and a cup has no
    // lid at all. Both still cast like the solid they stand for.
    let mut cracked = Geometry::default();
    cracked.radial(true);
    let corner = &mut cracked.vertices[cracked.indices[40] as usize].position[0];
    *corner = corner.next_up();
    let mut cup = Geometry::default();
    cup.box_at(Vec3::ZERO, Vec3::splat(2.0));
    cup.indices.truncate(30);
    assert_eq!(cracked.width(), sphere.width());
    assert!((cup.width() - 2.0).abs() < 1e-5, "cup {}", cup.width());
    // A bent sheet and a bent strip hold no ball: the sheet is as wide as its
    // face, the strip as its breadth.
    for (breadth, expected) in [(3.0, 3.0), (0.05, 0.05)] {
        let mut bent = Geometry::default();
        bent.quad(
            [[-2.0, 0.0], [-2.0, 1.0], [0.0, 1.0], [0.0, 0.0]]
                .map(|[x, z]| Vec3::new(x, 0.0, z * breadth)),
        );
        bent.quad(
            [[0.0, 0.0], [0.0, 1.0], [2.0, 1.0], [2.0, 0.0]]
                .map(|[x, z]| Vec3::new(x, x * 0.02, z * breadth)),
        );
        let width = bent.width();
        assert!((width - expected).abs() < 1e-5, "bent sheet {width}");
    }
    for geometry in [&box_mesh, &sphere, &post] {
        let scale = CAST_WIDTH_TEXELS / geometry.width();
        for elevation in [10.0_f32, 35.0, 60.0] {
            let (y, z) = elevation.to_radians().sin_cos();
            let rotation = light_rotation(Vec3::new(0.0, y, z));
            for x in 0..12 {
                for y in 0..12 {
                    let offset = glam::Vec2::new(x as f32, y as f32) / 12.0;
                    assert!(
                        geometry.covers_grid_centre(rotation, scale, offset),
                        "elevation {elevation}, grid offset {offset}"
                    );
                }
            }
        }
    }
}

/// Locate the production predicate's expression so Naga can evaluate it
/// as a constant on the CPU with the width and the fitted threshold.
fn width_rejection_expression() -> &'static str {
    use wgpu::naga::Statement;
    let source = concat!(
        crate::shaders::wgsl!("records/instance.wgsl"),
        crate::shaders::wgsl!("records/shadow_view.wgsl"),
    );
    let module = wgpu::naga::front::wgsl::parse_str(source).unwrap();
    let (_, test) = module
        .functions
        .iter()
        .find(|(_, function)| function.name.as_deref() == Some("shadow_rejects_width"))
        .unwrap();
    let Some(Statement::Return {
        value: Some(result),
    }) = test.body.last()
    else {
        panic!("the width predicate must return a comparison");
    };
    &source[test.expressions.get_span(*result).to_range().unwrap()]
}

fn rejects_width(expression: &str, width: f32, minimum: f32) -> bool {
    use wgpu::naga::{Expression, Literal};
    let module = wgpu::naga::front::wgsl::parse_str(&format!(
        "const width: f32 = {width:?}; const minimum: f32 = {minimum:?};
         const rejected: bool = {expression};"
    ))
    .unwrap();
    let (_, rejected) = module
        .constants
        .iter()
        .find(|(_, value)| value.name.as_deref() == Some("rejected"))
        .unwrap();
    let Expression::Literal(Literal::Bool(rejected)) = module.global_expressions[rejected.init]
    else {
        panic!("the width predicate must evaluate to a boolean");
    };
    rejected
}

pub(super) fn review_cactus() -> Geometry {
    let mut geometry = Geometry::default();
    // A 1,024 m inner span leaves 2,014 texels after the two guards and centre allowance.
    let texel = 1024.0 / 2014.0;
    let arm_offset = 0.04 + 0.30 * texel;
    geometry.box_at(Vec3::new(0.0, 0.4, 0.0), Vec3::new(0.375, 0.8, 0.375));
    geometry.box_at(
        Vec3::new(0.0, 0.4 - arm_offset, 0.0),
        Vec3::new(1.86 * texel, 0.08, 0.10),
    );
    geometry.box_at(
        Vec3::new(0.0, 0.4 + arm_offset, 0.0),
        Vec3::new(0.10, 0.08, 4.06 * texel),
    );
    geometry
}

#[test]
fn sun_cascade_layout_membership_uses_smallest_axis_instead_of_bounds() {
    use crate::synthetic::buckets::{BucketKey, PipelineClass, Segment};
    use crate::synthetic::mesh_arena::ArenaLimits;
    use crate::synthetic::mesh_route::{admit_meshes, grounded_caster_draws};
    use crate::synthetic::{SyntheticMeshChoice, SyntheticMeshes, SyntheticScene};
    let camera = view(Vec3::ZERO, Vec3::NEG_Z, 0.7, 0.1, 5000.0);
    let mut instance = InstanceRecord::identity(0, 0);
    instance.current = Mat4::from_scale_rotation_translation(
        Vec3::new(1.7, 0.926, 2.4),
        glam::Quat::from_rotation_y(0.7),
        Vec3::ZERO,
    )
    .to_cols_array_2d();
    assert!((CasterBox::world_cast_width(0.324, &instance) - 0.3).abs() < 0.001);

    let mut scene = SyntheticScene::grid(2).unwrap();
    let meshes = Arc::new(SyntheticMeshes {
        meshes: vec![review_cactus().mesh()],
        updates: None,
        slots: vec![SyntheticMeshChoice::Mesh(0), SyntheticMeshChoice::Cube],
    });
    scene.meshes = Some(Arc::clone(&meshes));
    scene.aloft_mesh_rows = vec![0];
    let (arena, selection) = admit_meshes(&scene, ArenaLimits::for_binding(1 << 20)).unwrap();
    let selection = selection.unwrap();
    let caster = CasterBox::from_mesh(arena.row(selection.slots[0]).unwrap());
    let width = CasterBox::world_cast_width(caster.cast_width, &InstanceRecord::identity(0, 0));
    let fit = fit_inputs(&camera, (&[], None), Vec3::Y).fit(None).unwrap();
    let rejected = 7;
    let texel = fit.samples.cascade_metrics[rejected][1];
    let view = Mat4::from_cols_array_2d(&fit.caster_view(rejected, MAPS).light_view_proj);
    let (low, high) = meshes.meshes[0].vertices.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(low, high), vertex| {
            let p = view.transform_point3(Vec3::from_array(vertex.position));
            (low.min(p), high.max(p))
        },
    );
    let span = (high - low) * (SIZE as f32 * 0.5);
    assert!(
        (span.x - 1.86).abs() < 0.002 && (span.y - 4.06).abs() < 0.002,
        "{span:?}"
    );
    assert!((width / texel - 0.6).abs() < 0.002, "cast width {width}");
    assert!(low.x > -1.0 && high.x < 1.0 && low.y > -1.0 && high.y < 1.0);
    let expression = width_rejection_expression();
    let outlines = outline_count(fit.count, RECEIVER_REACH);
    let drawings: Vec<_> = drawing_layers(fit.count, outlines).collect();
    let segments: Vec<_> = selection
        .slots
        .iter()
        .map(|&mesh| Segment {
            key: BucketKey {
                mesh,
                class: PipelineClass::Ordinary,
            },
            start: 0,
            len: 1,
            capacity: 256,
        })
        .collect();
    let draws = [0, 1].map(|bucket| CasterDraw {
        bucket,
        member_offset: 0,
        indices: 0..3,
        base_vertex: 0,
        instances: 1,
    });
    let grounded: Vec<_> = grounded_caster_draws(&draws, &segments, &selection.aloft)
        .map(|draw| draw.bucket)
        .collect();
    assert_eq!(
        grounded,
        [1],
        "the aloft cactus is absent from height draws"
    );
    for layer in (0..fit.count).chain(std::iter::once(SHADOW_HEIGHT_LAYER)) {
        assert!(
            drawings.contains(&layer),
            "missing contribution draw {layer}"
        );
    }
    for drawing in drawings {
        let layer = drawing as usize;
        let (cascade, _) = layer_sample(layer, MAPS);
        let [minimum, ..] = fit.caster_view(layer, MAPS).minimum_cast_width;
        assert!(
            !rejects_width(expression, minimum, minimum),
            "the threshold is inclusive"
        );
        assert_eq!(
            rejects_width(expression, width, minimum),
            cascade >= rejected - 1 && layer != HEIGHT_LAYER,
            "drawing {drawing}, cascade {cascade}, width {width}, minimum {minimum}",
        );
    }
}

#[test]
fn sun_cascade_layout_packs_height_support_and_solar_lower_limb() {
    let camera = view(Vec3::ZERO, Vec3::NEG_Z, 0.7, 0.1, 100.0);
    let direction = Vec3::ONE.normalize();
    let bounds = ShadowBounds::new([-100.0; 3], [100.0, 2000.0, 100.0]).unwrap();
    let fit = fit_inputs(&camera, (&[], None), direction)
        .fit(Some(bounds))
        .unwrap();
    let [height, lower, up_the_light, _] = fit.samples.height_support;
    assert_eq!(height, 2000.0);
    let farthest = Vec3::new(100.0, 2000.0, 100.0).dot(direction);
    assert!((up_the_light - farthest).abs() < 0.01);
    assert!(lower > 0.0 && lower < direction.y);
    let tangent = direction.cross(Vec3::Y).normalize();
    let bitangent = direction.cross(tangent);
    for i in 0..32 {
        let phase = i as f32 * std::f32::consts::TAU / 32.0;
        let ray = direction * SUN_ANGULAR_RADIUS.cos()
            + (tangent * phase.cos() + bitangent * phase.sin()) * SUN_ANGULAR_RADIUS.sin();
        assert!(ray.y >= lower - f32::EPSILON);
    }
}

#[test]
fn caster_command_skips_empty_direct_draws_and_keeps_indirect_submissions() {
    let empty = CasterDraw {
        bucket: 2,
        member_offset: 16,
        indices: 0..36,
        base_vertex: 4,
        instances: 0,
    };
    let populated = CasterDraw {
        instances: 3,
        ..empty.clone()
    };
    assert_eq!(caster_command(&empty, false), None);
    assert_eq!(
        caster_command(&populated, false),
        Some(CasterCommand::Direct {
            member_offset: 16,
            index_start: 0,
            index_end: 36,
            base_vertex: 4,
            instances: 3,
        })
    );
    let expected_indirect = Some(CasterCommand::Indirect {
        member_offset: 16,
        args_offset: 2 * crate::visibility::ARGS_BYTES,
    });
    assert_eq!(caster_command(&empty, true), expected_indirect);
    assert_eq!(caster_command(&populated, true), expected_indirect);
}
