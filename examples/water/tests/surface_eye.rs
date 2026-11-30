//! Place the low inspection eye from the depth of the displaced sea mesh.

use serde_json::{Value, json};
use thrum_app::Game;
use thrum_render::runtime::{FrameSample, FrameWorld, SceneSource};

use crate::support::{Fixture, depth::DepthTap, world_at};

pub(super) struct Placement {
    measurement: Measurement,
    probe: FrameSample,
    horizontal: [f32; 2],
}

enum Measurement {
    LowEye {
        top: f32,
        requested: f32,
        bed: Option<f64>,
        lake_section: Vec<[f32; 3]>,
    },
    CrestSection(Vec<[f32; 3]>),
    Vista(Vec<Value>),
}

impl Placement {
    pub(super) fn record(&self, record: &mut Value, eye: [f32; 3], sample: &FrameSample) {
        assert_eq!(sample.tick, self.probe.tick);
        assert_eq!(
            sample.presentation_alpha.to_bits(),
            self.probe.presentation_alpha.to_bits()
        );
        assert_eq!(
            [eye[0], eye[2]].map(f32::to_bits),
            self.horizontal.map(f32::to_bits)
        );
        let tick = u32::try_from(sample.tick).expect("fixed inspection tick");
        let presentation_seconds = (f64::from(tick) - 1.0 + f64::from(sample.presentation_alpha))
            * std::time::Duration::from_secs_f64(1.0 / 60.0).as_secs_f64();
        let Measurement::LowEye {
            top,
            requested,
            bed,
            lake_section,
        } = &self.measurement
        else {
            match &self.measurement {
                Measurement::CrestSection(points) => {
                    record["crest_section"] = json!({
                        "source": "water depth after displaced triangles, before reconstruction",
                        "points_xyz_m": points,
                        "probe_submission": self.probe.submission_order,
                        "presentation_seconds": presentation_seconds
                    });
                }
                Measurement::Vista(bands) => {
                    record["vista_depth"] = json!({
                        "bands": bands,
                        "probe_submission": self.probe.submission_order,
                        "presentation_seconds": presentation_seconds
                    });
                }
                Measurement::LowEye { .. } => unreachable!(),
            }
            return;
        };
        let clearance = eye[1] - top;
        assert!(
            (clearance - requested).abs() < 0.001,
            "eye clearance {clearance} m at tick {} (surface {top} m, requested {requested} m)",
            sample.tick,
        );
        record["surface_relative"] = json!({
            "top_surface_m": top,
            "ground_below_eye_m": bed,
            "eye_height_m": eye[1],
            "clearance_m": clearance,
            "probe_tick": self.probe.tick,
            "probe_alpha": self.probe.presentation_alpha,
            "probe_submission": self.probe.submission_order,
            "presentation_seconds": presentation_seconds,
            "warm_steps": 24
        });
        if !lake_section.is_empty() {
            record["lake_section"] = json!(lake_section);
        }
    }
}

pub(super) fn place(
    fixture: &mut Fixture,
    depth: &DepthTap,
    probe_bed: Option<&thrum_water_model::Map>,
    params: &str,
    time: f64,
) -> Option<Placement> {
    let mut controls: Value = serde_json::from_str(params).expect("checkpoint parameters");
    let eye_height = controls["camera.height"].as_f64().map(f64::to_bits);
    let vista = eye_height == Some(40.0_f64.to_bits());
    let requested = if controls["camera.channel"].as_u64() == Some(8) {
        Some(2.0)
    } else {
        match eye_height? {
            height if height == 1.0_f64.to_bits() => Some(1.0),
            height if height == 10.0_f64.to_bits() || vista => None,
            _ => return None,
        }
    };
    let angle = if controls["camera.channel"].is_number() {
        "camera.nadir"
    } else {
        "camera.pitch"
    };
    let model = fixture.game.controls();
    let angle_id = model.lookup(angle).expect("camera angle");
    let thrum_app::sky::Value::Number(saved_angle) = model.value(angle_id) else {
        panic!("camera angle is numeric");
    };
    let saved_angle = *saved_angle;
    if requested.is_some() {
        controls[angle] = json!(if angle == "camera.nadir" { 1.0 } else { -89.99 });
        controls["camera.vertical_offset"] = json!(8.0);
        fixture.parameters(&controls.to_string());
    }
    let probe = fixture.frame_without_timings(time);
    assert!(
        probe.jitter_phase.is_none(),
        "fixed surface probe uses unjittered depth"
    );
    let frame = fixture
        .host
        .source()
        .frame(
            fixture.host.world().source(),
            probe.presentation_alpha,
            fixture.extent,
            None,
        )
        .expect("probe view");
    let [x, y, z] = frame.view.camera_position();
    let matrix = glam::Mat4::from_cols_array_2d(&frame.view.view_proj_columns());
    let [width, height] = fixture.extent;
    let depths = depth.read(fixture);
    let hit = |pixel: [u32; 2]| {
        let value = depths[(pixel[1] * width + pixel[0]) as usize];
        (value > 0.0).then(|| world_at(matrix, fixture.extent, pixel, value))
    };
    let centre = [width / 2, height / 2];
    let measurement = if let Some(requested) = requested {
        let points = [
            [centre[0] - 1, centre[1]],
            centre,
            [centre[0], centre[1] - 1],
        ];
        let [a, b, c] = points.map(|pixel| hit(pixel).expect("water under the eye"));
        let normal = (b - a).cross(c - a);
        assert!(normal.y.abs() > 1.0e-8);
        // Intersect the plane measured immediately below the camera with the
        // vertical through the eye, accounting for the probe's slight tilt.
        let top = a.y - (normal.x * (x - a.x) + normal.z * (z - a.z)) / normal.y;
        let bed = probe_bed.map(|map| {
            let row = map
                .sample([f64::from(x), f64::from(z)])
                .expect("lake probe bed");
            let bed = row.bed.expect("lake probe on the prepared map");
            assert_eq!(row.body, 1, "probe is over the lake");
            assert!(
                f64::from(top) > bed + 0.05,
                "sampled depth hit is above the lake bed"
            );
            bed
        });
        controls["camera.vertical_offset"] = json!(top + requested - (y - 8.0));
        controls[angle] = json!(saved_angle);
        fixture.parameters(&controls.to_string());
        let lake_section = probe_bed.map_or_else(Vec::new, |map| {
            lake_section(fixture, depth, time, &probe, map)
        });
        Measurement::LowEye {
            top,
            requested,
            bed,
            lake_section,
        }
    } else if vista {
        let mut bands = Vec::new();
        for expected in [1_000.0_f32, 5_000.0, 20_000.0] {
            let mut columns = Vec::new();
            for fraction in 1..10 {
                let column = width * fraction / 10;
                let nearest = (0..height)
                    .filter_map(|row| {
                        let sample = hit([column, row])?;
                        Some((row, (sample.x - x).hypot(sample.z - z)))
                    })
                    .min_by(|a, b| (a.1 - expected).abs().total_cmp(&(b.1 - expected).abs()))
                    .expect("vista lane crosses the sea");
                columns.push(json!({"pixel": [column, nearest.0], "distance_m": nearest.1}));
            }
            bands.push(json!({"nominal_distance_m": expected, "samples": columns}));
        }
        Measurement::Vista(bands)
    } else {
        // Keep the shot's camera so its section follows visible wave faces all
        // the way out from the foot of the frame instead of crossing the trough
        // directly under the eye. Water depth excludes reflected light and foam.
        let points: Vec<_> = (0..height)
            .filter_map(|row| hit([centre[0], row]))
            .filter(|point| (point.x - x).hypot(point.z - z) <= 200.0)
            .map(|point| point.to_array())
            .collect();
        assert!(!points.is_empty(), "the crest section sees water");
        Measurement::CrestSection(points)
    };
    Some(Placement {
        measurement,
        probe,
        horizontal: [x, z],
    })
}

fn lake_section(
    fixture: &mut Fixture,
    depth: &DepthTap,
    time: f64,
    nadir: &FrameSample,
    map: &thrum_water_model::Map,
) -> Vec<[f32; 3]> {
    let view = fixture.frame_without_timings(time);
    assert_eq!(view.tick, nadir.tick);
    assert_eq!(
        view.presentation_alpha.to_bits(),
        nadir.presentation_alpha.to_bits()
    );
    let frame = fixture
        .host
        .source()
        .frame(
            fixture.host.world().source(),
            view.presentation_alpha,
            fixture.extent,
            None,
        )
        .expect("lake section view");
    let matrix = glam::Mat4::from_cols_array_2d(&frame.view.view_proj_columns());
    let [width, height] = fixture.extent;
    let samples = depth.read(fixture);
    (0..height)
        .filter_map(|row| {
            let column = width / 2;
            let reversed = samples[(row * width + column) as usize];
            if reversed <= 0.0 {
                return None;
            }
            let world = world_at(matrix, fixture.extent, [column, row], reversed).to_array();
            let [x, y, z] = world.map(f64::from);
            let lake = map.sample([x, z])?;
            (lake.body == 1
                && lake.bed.is_some_and(|bed| y > bed + 0.05)
                && (y - lake.row.level).abs() < 0.75)
                .then_some(world)
        })
        .collect()
}
