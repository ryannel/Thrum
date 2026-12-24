use std::mem::offset_of;

use super::*;
use crate::{Camera3d, Draw3d, EffectAsset, Game, Light3d, Scene, Spot3d, TestGame};

#[cfg(target_os = "macos")]
mod metal;

#[cfg(target_os = "macos")]
#[test]
fn what_is_drawn_lies_on_a_wall_and_hides_behind_it() -> metal::Outcome {
    metal::wall_and_things()
}

/// What the scene lends, with nothing in it.
const LENT: &str = "
struct EnvironmentAerial { transmission: vec3<f32>, scatter: vec3<f32> }
fn sun_irradiance(at: vec3<f32>) -> vec3<f32> { return at; }
fn environment_sun_direction() -> vec3<f32> { return vec3(0.0, 1.0, 0.0); }
@group(2) @binding(10) var<uniform> environment_exposure: vec4<f32>;
fn environment_storage_scale() -> f32 { return 1.0; }
fn environment_diffuse(normal: vec3<f32>) -> vec3<f32> { return normal; }
fn environment_aerial(at: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial { return EnvironmentAerial(at, vec3(uv, 0.0)); }
";

#[test]
fn the_shaders_read_the_records_as_they_are_written() {
    use wgpu::naga;
    let sun = "fn point_sun_visibility(_at: vec3<f32>) -> f32 { return 1.0; }";
    let module = naga::front::wgsl::parse_str(&gpu::source(LENT, sun, false)).expect("WGSL");
    let mut checked = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    );
    checked.validate(&module).expect("a valid shader");
    let members = |name: &str| {
        let mut types = module.types.iter();
        let found = types.find(|(_, ty)| ty.name.as_deref() == Some(name));
        let naga::TypeInner::Struct { members, span } = &found.expect("a record").1.inner else {
            panic!("{name} is no struct");
        };
        let offsets: Vec<_> = members
            .iter()
            .map(|member| member.offset as usize)
            .collect();
        (offsets, *span as usize)
    };
    macro_rules! layout {
        ($record:ty, $($field:ident),+) => {
            (vec![$(offset_of!($record, $field)),+], size_of::<$record>())
        };
    }
    assert_eq!(
        members("Quad"),
        layout!(Quad, a, wide_a, b, wide_b, colour, light, look, seed, extra)
    );
    assert_eq!(size_of::<Quad>(), 64);
    assert_eq!(
        members("Mark"),
        layout!(
            Mark,
            at,
            alpha,
            right,
            half_width,
            up,
            half_height,
            normal,
            deep,
            light,
            look,
            frame
        )
    );
    assert_eq!(size_of::<Mark>(), 96);
}

#[test]
fn the_strip_of_a_box_shows_its_twelve_triangles_outwards() {
    let corner = |vertex: u32| {
        let part = |bits: u32| f32::from(u8::from(bits & (1 << vertex) != 0)) * 2.0 - 1.0;
        Vec3::new(part(0x287a), part(0x02af), part(0x31e3))
    };
    let mut area = 0.0;
    for first in 0..12 {
        let [a, b, c] = [first, first + 1, first + 2].map(corner);
        let out = (b - a).cross(c - a) * if first % 2 == 0 { 1.0 } else { -1.0 };
        assert!(out.dot(a + b + c) > 0.0, "triangle {first} faces in");
        area += out.length() / 2.0;
    }
    assert!((area - 24.0).abs() < 1e-4, "{area}");
}

#[test]
fn a_half_float_is_within_a_thousandth() {
    let read = |bits: u32| {
        let (exponent, part) = (bits >> 10, bits & 0x3ff);
        f32::from(u16::try_from(1024 + part).unwrap())
            * 2.0_f32.powi(i32::try_from(exponent).unwrap() - 25)
    };
    for value in [1e-3, 0.1, 0.5, 0.999_9, 1.0, 3.7, 1234.0, 65_504.0] {
        let got = read(half(value));
        assert!((got / value - 1.0).abs() < 1e-3, "{value} became {got}");
    }
    assert_eq!([half(0.0), half(-3.0), half(1e-9)], [0; 3]);
    assert_eq!(half(1e9), half(65_504.0));
}

#[test]
fn a_batch_takes_what_reads_the_same_sheet_and_what_reads_none() {
    let mut batches = Vec::new();
    for (index, sheet) in [None, Some(1), None, Some(1), Some(0), None]
        .into_iter()
        .enumerate()
    {
        join(&mut batches, sheet, index);
    }
    let sheets: Vec<_> = batches
        .iter()
        .map(|b| (b.sheet, b.records.clone()))
        .collect();
    assert_eq!(sheets, [(Some(1), 0..4), (Some(0), 4..6)]);
}

#[test]
fn pieces_of_a_line_share_their_edge_and_keep_their_width_round_a_bend() {
    let joint = |at| Joint {
        at,
        up: None,
        fade: 1.0,
    };
    let joints = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]].map(joint);
    let edges = edges(&joints, Vec3::new(1.0, 0.0, 50.0));
    let (side, wider) = edges[1];
    // Halfway round a right angle, a line is wider by the root of two.
    assert!((wider - 2.0_f32.sqrt()).abs() < 1e-3, "{wider}");
    assert!(
        side.dot(Vec3::new(1.0, -1.0, 0.0).normalize()).abs() > 0.999,
        "{side}"
    );
    assert!(side.dot(edges[0].0) > 0.0 && side.dot(edges[2].0) > 0.0);
}

fn show(mut draw: Draw3d<'_>) {
    const DUST: EffectAsset = EffectAsset::new("effects/dust");
    for far in [2.0, 6.0, 4.0] {
        draw.burst(DUST, [0.0, 0.0, -far])
            .lasting(crate::seconds(9));
    }
    draw.burst(DUST, [0.0, 0.0, 5.0]);
    draw.light(
        Light3d::point(crate::Color::rgb(1.0, 0.0, 0.0), 5),
        [0.0, 0.0, -2.0],
    );
    draw.line([0.0, 0.0, -3.0], Spot3d::from([0.0, 1.0, -3.0]));
}

#[test]
fn a_picture_is_written_from_far_to_near_with_nothing_from_behind_the_eye() {
    let mut game = Game::new("Lab")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0; 3], [0.0, 0.0, -1.0]));
            scene.each_frame(show);
        })
        .test()
        .expect("a game");
    game.hosted = true;
    game.draw_sample(0.0, None, Some([320.0, 180.0]))
        .expect("a picture");
    let shared = Arc::new(Shared::default());
    let writer = Writer::new(Arc::clone(&shared), None, 64);
    let catalog = Assets::read("[]", None).expect("no assets");
    writer.write(&game, &catalog);
    let picture = shared.picture();
    let far: Vec<_> = picture.quads.iter().map(|quad| -quad.a[2]).collect();
    assert_eq!(far, [6.0, 4.0, 3.0, 2.0]);
    assert_eq!(picture.quads[2].look, look::RIBBON | look::sky(1.0));
    assert_eq!(
        picture.batches,
        [Batch {
            sheet: None,
            records: 0..4
        }]
    );
    // The red light stands in the near dust, and lights the far dust less.
    let red = |quad: &Quad| quad.light[0] & 0xffff;
    assert!(red(&picture.quads[3]) > red(&picture.quads[1]));
    assert_eq!(picture.quads[3].light[0] >> 16, 0);
    assert!(uses(&game).is_some());
}

#[test]
fn a_saved_effect_file_changes_the_particles_that_already_fly() -> crate::Result<()> {
    let folder = std::env::temp_dir().join(format!("thrum-saved-effect-{}", std::process::id()));
    let save = |size: f32| {
        std::fs::create_dir_all(&folder).expect("a folder");
        let text = format!(
            "Effect3d(look: Puff, count: 3, life: (9.0, 9.0), speed: (0.0, 0.0), size: [(0.0, {size:?})])"
        );
        std::fs::write(folder.join("dust.effect.ron"), text).expect("a file");
        let read = crate::frame::particle::load_effects_from_dir(&folder);
        std::fs::remove_dir_all(&folder).expect("the folder goes");
        read
    };
    let mut game = Game::new("Lab")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0; 3], [0.0, 0.0, -1.0]));
            let mut thrown = false;
            scene.each_frame(move |mut draw: Draw3d<'_>| {
                if !std::mem::replace(&mut thrown, true) {
                    draw.burst(EffectAsset::new("dust"), [0.0, 0.0, -4.0]);
                }
            });
        })
        .test()?;
    game.install_effects(save(0.5)?);
    let sizes = |game: &mut TestGame| {
        game.screen().advance(crate::seconds(0.1))?;
        let drawn = game.screen().particles3d();
        Ok::<_, crate::Error>(drawn.iter().map(|one| one.size).collect::<Vec<_>>())
    };
    assert_eq!(sizes(&mut game)?, [0.5; 3]);
    game.install_effects(save(0.125)?);
    assert_eq!(sizes(&mut game)?, [0.125; 3]);
    Ok(())
}
