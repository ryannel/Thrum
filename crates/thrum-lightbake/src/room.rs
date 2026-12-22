//! Small deterministic CPU reference room with per-lamp direct and indirect diffuse shares.
//!
//! Produces self-contained JSON test data (`tests/fixtures/light-baking/reference-room.json`)
//! that `LIGHTING` can consume without linking `thrum-lightbake`.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thrum_asset::ContentHash;

use crate::BakeError;
use crate::coverage::{BakeMode, CoverageRecord, DependencyStability, DiffuseTerm, PathKind};
use crate::eligibility::{
    LightSourceDecl, Mobility, PathDependencyDecl, ReceiverDecl, SceneBakePolicy,
    SceneLightingDecl, SourceKind, TransportPathDecl, evaluate_eligibility,
};

/// Schema version for [`ReferenceRoomDataset`].
pub const REFERENCE_ROOM_SCHEMA_VERSION: u32 = 1;

/// Solver version tag folded into each reference case's lighting revision.
pub const REFERENCE_ROOM_SOLVER_VERSION: &str = "cpu-patch-radiosity-v1";

/// Number of patch subdivisions per wall axis (`4 x 4 = 16` patches per wall, 96 total).
const PATCHES_PER_AXIS: usize = 4;

/// Static rectangular wall of the reference room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomWall {
    /// Stable receiver identifier (e.g. `"floor"`, `"west_wall"`).
    pub receiver_id: String,
    /// Corner origin of the wall rectangle in meters.
    pub origin: [f64; 3],
    /// Edge vector along the wall's U axis in meters.
    pub u_axis: [f64; 3],
    /// Edge vector along the wall's V axis in meters.
    pub v_axis: [f64; 3],
    /// Unit inward surface normal.
    pub normal: [f64; 3],
    /// Linear RGB diffuse albedo in `[0, 1]`.
    pub diffuse_albedo: [f64; 3],
}

/// Point lamp in the reference room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomLamp {
    /// Stable lamp identifier (e.g. `"fixed_lamp"`, `"moving_lamp"`, `"disabled_lamp"`).
    pub id: String,
    /// Declared mobility of this lamp.
    pub mobility: Mobility,
    /// World-space position in meters.
    pub position: [f64; 3],
    /// Linear RGB radiant flux (watts) emitted isotropically when enabled.
    pub flux_rgb: [f64; 3],
    /// Whether the lamp is currently emitting light.
    pub enabled: bool,
}

/// Fixed evaluation point on a static receiver surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomSamplePoint {
    /// Stable sample point identifier.
    pub id: String,
    /// Receiver surface identifier on which this point lies.
    pub receiver_id: String,
    /// World-space position in meters.
    pub position: [f64; 3],
    /// Unit surface normal at this point.
    pub normal: [f64; 3],
}

/// Axis-aligned movable blocker inside the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomBlocker {
    /// Stable occluder identifier.
    pub id: String,
    /// Declared stability class of the blocker.
    pub stability: DependencyStability,
    /// Minimum AABB corner in meters.
    pub min: [f64; 3],
    /// Maximum AABB corner in meters.
    pub max: [f64; 3],
}

/// Static geometry and sample layout of the small reference room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceRoom {
    /// Logical scene identifier.
    pub scene_id: String,
    /// Room dimensions `[width, height, depth]` in meters.
    pub dimensions_m: [f64; 3],
    /// Static enclosing walls.
    pub walls: Vec<RoomWall>,
    /// Fixed sample points on the walls.
    pub sample_points: Vec<RoomSamplePoint>,
}

/// Direct and indirect diffuse irradiance supplied by one lamp at one sample point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LampContribution {
    /// Lamp identifier.
    pub lamp_id: String,
    /// Direct diffuse irradiance in linear RGB (`W / m^2`).
    pub direct_diffuse: [f64; 3],
    /// Indirect (bounced) diffuse irradiance in linear RGB (`W / m^2`).
    pub indirect_diffuse: [f64; 3],
}

/// Reference lighting breakdown at one fixed sample point for one case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SamplePointReference {
    /// Sample point identifier.
    pub sample_id: String,
    /// Receiver surface identifier.
    pub receiver_id: String,
    /// Per-lamp direct and indirect diffuse contributions, keyed by lamp ID.
    pub per_lamp: BTreeMap<String, LampContribution>,
    /// Sum of direct diffuse irradiance over all lamps.
    pub joint_direct_diffuse: [f64; 3],
    /// Sum of indirect diffuse irradiance over all lamps.
    pub joint_indirect_diffuse: [f64; 3],
    /// Total diffuse irradiance (`joint_direct_diffuse + joint_indirect_diffuse`).
    pub total_diffuse: [f64; 3],
}

/// One solved lighting case of the reference room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceCaseResult {
    /// Stable case identifier (e.g. `"both_lamps_pos_a"`).
    pub case_id: String,
    /// Human-readable description of the case.
    pub description: String,
    /// Deterministic lighting revision for this case.
    pub lighting_revision: String,
    /// Lamp configurations in this case.
    pub lamps: Vec<RoomLamp>,
    /// Optional movable blocker present in this case.
    pub blocker: Option<RoomBlocker>,
    /// Coverage record in baked mode with direct diffuse explicitly permitted.
    pub baked_coverage: CoverageRecord,
    /// Coverage record in hybrid mode (only stable indirect diffuse covered).
    pub hybrid_coverage: CoverageRecord,
    /// Per-sample-point reference lighting breakdown.
    pub samples: Vec<SamplePointReference>,
}

/// Complete tracked reference room dataset reusable by `LIGHTING` without linking `thrum-lightbake`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceRoomDataset {
    /// Schema version.
    pub schema_version: u32,
    /// Solver version used to generate the reference values.
    pub solver_version: String,
    /// Static room geometry and sample points.
    pub room: ReferenceRoom,
    /// Solved cases covering individual lamps, overlap, motion, blocker, and all lights off.
    pub cases: Vec<ReferenceCaseResult>,
}

impl ReferenceRoomDataset {
    /// Serialize the dataset as deterministic pretty-printed JSON.
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] on JSON formatting errors.
    pub fn to_json_pretty(&self) -> Result<String, BakeError> {
        serde_json::to_string_pretty(self).map_err(BakeError::from)
    }

    /// Deserialize a dataset from JSON.
    ///
    /// # Errors
    /// Returns [`BakeError::Serialization`] or [`BakeError::InvalidInput`] if schema or coverage
    /// records are invalid.
    pub fn from_json(json: &str) -> Result<Self, BakeError> {
        let dataset: Self = serde_json::from_str(json)?;
        if dataset.schema_version != REFERENCE_ROOM_SCHEMA_VERSION {
            return Err(BakeError::InvalidInput(
                "unsupported reference room dataset schema_version",
            ));
        }
        for case in &dataset.cases {
            case.baked_coverage.validate()?;
            case.hybrid_coverage.validate()?;
        }
        Ok(dataset)
    }

    /// Look up a case by its `case_id`.
    #[must_use]
    pub fn case(&self, case_id: &str) -> Option<&ReferenceCaseResult> {
        self.cases.iter().find(|c| c.case_id == case_id)
    }
}

impl ReferenceCaseResult {
    /// Look up a sample point result by its `sample_id`.
    #[must_use]
    pub fn sample(&self, sample_id: &str) -> Option<&SamplePointReference> {
        self.samples.iter().find(|s| s.sample_id == sample_id)
    }
}

/// Construct the canonical small room (`4 m x 3 m x 4 m`) with 6 static walls and 4 sample points.
#[must_use]
pub fn default_reference_room() -> ReferenceRoom {
    let w = 4.0;
    let h = 3.0;
    let d = 4.0;

    let walls = vec![
        RoomWall {
            receiver_id: "floor".into(),
            origin: [0.0, 0.0, 0.0],
            u_axis: [w, 0.0, 0.0],
            v_axis: [0.0, 0.0, d],
            normal: [0.0, 1.0, 0.0],
            diffuse_albedo: [0.55, 0.55, 0.55],
        },
        RoomWall {
            receiver_id: "ceiling".into(),
            origin: [0.0, h, 0.0],
            u_axis: [w, 0.0, 0.0],
            v_axis: [0.0, 0.0, d],
            normal: [0.0, -1.0, 0.0],
            diffuse_albedo: [0.75, 0.75, 0.75],
        },
        RoomWall {
            receiver_id: "west_wall".into(),
            origin: [0.0, 0.0, 0.0],
            u_axis: [0.0, h, 0.0],
            v_axis: [0.0, 0.0, d],
            normal: [1.0, 0.0, 0.0],
            diffuse_albedo: [0.72, 0.22, 0.18],
        },
        RoomWall {
            receiver_id: "east_wall".into(),
            origin: [w, 0.0, 0.0],
            u_axis: [0.0, h, 0.0],
            v_axis: [0.0, 0.0, d],
            normal: [-1.0, 0.0, 0.0],
            diffuse_albedo: [0.18, 0.42, 0.72],
        },
        RoomWall {
            receiver_id: "north_wall".into(),
            origin: [0.0, 0.0, 0.0],
            u_axis: [w, 0.0, 0.0],
            v_axis: [0.0, h, 0.0],
            normal: [0.0, 0.0, 1.0],
            diffuse_albedo: [0.65, 0.65, 0.65],
        },
        RoomWall {
            receiver_id: "south_wall".into(),
            origin: [0.0, 0.0, d],
            u_axis: [w, 0.0, 0.0],
            v_axis: [0.0, h, 0.0],
            normal: [0.0, 0.0, -1.0],
            diffuse_albedo: [0.65, 0.65, 0.65],
        },
    ];

    let sample_points = vec![
        RoomSamplePoint {
            id: "floor_overlap".into(),
            receiver_id: "floor".into(),
            position: [2.0, 0.0, 2.0],
            normal: [0.0, 1.0, 0.0],
        },
        RoomSamplePoint {
            id: "north_wall_center".into(),
            receiver_id: "north_wall".into(),
            position: [2.0, 1.5, 0.0],
            normal: [0.0, 0.0, 1.0],
        },
        RoomSamplePoint {
            id: "west_wall_center".into(),
            receiver_id: "west_wall".into(),
            position: [0.0, 1.5, 2.0],
            normal: [1.0, 0.0, 0.0],
        },
        RoomSamplePoint {
            id: "east_wall_center".into(),
            receiver_id: "east_wall".into(),
            position: [4.0, 1.5, 2.0],
            normal: [-1.0, 0.0, 0.0],
        },
    ];

    ReferenceRoom {
        scene_id: "reference_small_room".into(),
        dimensions_m: [w, h, d],
        walls,
        sample_points,
    }
}

/// Generate the complete deterministic reference dataset for the canonical small room.
///
/// # Errors
/// Returns [`BakeError`] if eligibility evaluation or revision serialization fails.
pub fn generate_reference_dataset() -> Result<ReferenceRoomDataset, BakeError> {
    let room = default_reference_room();

    let fixed_lamp = |enabled: bool| RoomLamp {
        id: "fixed_lamp".into(),
        mobility: Mobility::Static,
        position: [1.2, 2.2, 1.5],
        flux_rgb: [120.0, 96.0, 72.0],
        enabled,
    };
    let moving_lamp_pos_a = |enabled: bool| RoomLamp {
        id: "moving_lamp".into(),
        mobility: Mobility::Movable,
        position: [2.8, 2.2, 2.5],
        flux_rgb: [72.0, 108.0, 132.0],
        enabled,
    };
    let moving_lamp_pos_b = |enabled: bool| RoomLamp {
        id: "moving_lamp".into(),
        mobility: Mobility::Movable,
        position: [3.4, 1.1, 0.8],
        flux_rgb: [72.0, 108.0, 132.0],
        enabled,
    };
    let disabled_lamp = || RoomLamp {
        id: "disabled_lamp".into(),
        mobility: Mobility::Static,
        position: [2.0, 2.6, 2.0],
        flux_rgb: [90.0, 90.0, 90.0],
        enabled: false,
    };

    // Centered on the midpoint of fixed_lamp (1.2, 2.2, 1.5) -> floor_overlap (2.0, 0.0, 2.0),
    // leaving moving_lamp_pos_a (2.8, 2.2, 2.5) -> floor_overlap completely unobstructed.
    let blocker = RoomBlocker {
        id: "moving_blocker".into(),
        stability: DependencyStability::Movable,
        min: [1.35, 0.95, 1.50],
        max: [1.85, 1.25, 2.00],
    };

    let case_specs = vec![
        (
            "fixed_lamp_alone",
            "Only the fixed static lamp enabled; moving and disabled lamps off.",
            vec![fixed_lamp(true), moving_lamp_pos_a(false), disabled_lamp()],
            None,
        ),
        (
            "moving_lamp_pos_a_alone",
            "Only the movable lamp at position A enabled; fixed and disabled lamps off.",
            vec![fixed_lamp(false), moving_lamp_pos_a(true), disabled_lamp()],
            None,
        ),
        (
            "both_lamps_pos_a",
            "Fixed lamp and movable lamp at position A overlapping, plus disabled lamp.",
            vec![fixed_lamp(true), moving_lamp_pos_a(true), disabled_lamp()],
            None,
        ),
        (
            "both_lamps_pos_b",
            "Fixed lamp and movable lamp moved to position B, plus disabled lamp.",
            vec![fixed_lamp(true), moving_lamp_pos_b(true), disabled_lamp()],
            None,
        ),
        (
            "blocker_on_fixed_lamp",
            "Both lamps at position A with a movable blocker across fixed_lamp's sight line to floor_overlap.",
            vec![fixed_lamp(true), moving_lamp_pos_a(true), disabled_lamp()],
            Some(blocker),
        ),
        (
            "all_lights_off",
            "All lamps disabled; direct and indirect diffuse contributions are exact zero.",
            vec![fixed_lamp(false), moving_lamp_pos_a(false), disabled_lamp()],
            None,
        ),
    ];

    let mut cases = Vec::with_capacity(case_specs.len());
    for (case_id, description, lamps, blocker) in case_specs {
        cases.push(solve_case(&room, case_id, description, lamps, blocker)?);
    }

    Ok(ReferenceRoomDataset {
        schema_version: REFERENCE_ROOM_SCHEMA_VERSION,
        solver_version: REFERENCE_ROOM_SOLVER_VERSION.into(),
        room,
        cases,
    })
}

fn solve_case(
    room: &ReferenceRoom,
    case_id: &str,
    description: &str,
    lamps: Vec<RoomLamp>,
    blocker: Option<RoomBlocker>,
) -> Result<ReferenceCaseResult, BakeError> {
    let revision = compute_case_revision(room, case_id, &lamps, blocker.as_ref())?;
    let baked_decl = build_scene_decl(
        room,
        revision,
        SceneBakePolicy {
            mode: BakeMode::Baked,
            direct_diffuse_safe: true,
        },
        &lamps,
        blocker.as_ref(),
    );
    let hybrid_decl = build_scene_decl(
        room,
        revision,
        SceneBakePolicy {
            mode: BakeMode::Hybrid,
            direct_diffuse_safe: true,
        },
        &lamps,
        blocker.as_ref(),
    );

    let baked_coverage = evaluate_eligibility(&baked_decl)?;
    let hybrid_coverage = evaluate_eligibility(&hybrid_decl)?;

    let patches = build_patches(&room.walls);
    let form_factors = build_patch_form_factors(&patches, blocker.as_ref());

    // Solve each lamp independently so linearity holds by construction and per-lamp shares
    // are exact.
    let mut lamp_results: Vec<(&str, Vec<DiffusePair>)> = Vec::with_capacity(lamps.len());
    for lamp in &lamps {
        let per_sample = solve_single_lamp(
            lamp,
            &room.sample_points,
            &patches,
            &form_factors,
            blocker.as_ref(),
        );
        lamp_results.push((lamp.id.as_str(), per_sample));
    }

    let mut samples = Vec::with_capacity(room.sample_points.len());
    for (sample_idx, sp) in room.sample_points.iter().enumerate() {
        let mut per_lamp = BTreeMap::new();
        let mut joint_direct = [0.0_f64; 3];
        let mut joint_indirect = [0.0_f64; 3];

        for (lamp_id, values) in &lamp_results {
            let DiffusePair { direct, indirect } = values[sample_idx];
            joint_direct = add3(joint_direct, direct);
            joint_indirect = add3(joint_indirect, indirect);
            per_lamp.insert(
                (*lamp_id).to_string(),
                LampContribution {
                    lamp_id: (*lamp_id).to_string(),
                    direct_diffuse: direct,
                    indirect_diffuse: indirect,
                },
            );
        }

        samples.push(SamplePointReference {
            sample_id: sp.id.clone(),
            receiver_id: sp.receiver_id.clone(),
            per_lamp,
            joint_direct_diffuse: joint_direct,
            joint_indirect_diffuse: joint_indirect,
            total_diffuse: add3(joint_direct, joint_indirect),
        });
    }

    Ok(ReferenceCaseResult {
        case_id: case_id.into(),
        description: description.into(),
        lighting_revision: revision.to_hex(),
        lamps,
        blocker,
        baked_coverage,
        hybrid_coverage,
        samples,
    })
}

fn compute_case_revision(
    room: &ReferenceRoom,
    case_id: &str,
    lamps: &[RoomLamp],
    blocker: Option<&RoomBlocker>,
) -> Result<ContentHash, BakeError> {
    let payload = serde_json::to_vec(&(
        REFERENCE_ROOM_SOLVER_VERSION,
        &room.scene_id,
        case_id,
        &room.dimensions_m,
        &room.walls,
        &room.sample_points,
        lamps,
        blocker,
    ))?;
    Ok(ContentHash::of(&payload))
}

fn build_scene_decl(
    room: &ReferenceRoom,
    revision: ContentHash,
    policy: SceneBakePolicy,
    lamps: &[RoomLamp],
    blocker: Option<&RoomBlocker>,
) -> SceneLightingDecl {
    let mut decl = SceneLightingDecl::new(room.scene_id.clone(), revision);
    decl.policy = policy;

    for lamp in lamps {
        decl.sources.push(LightSourceDecl {
            id: lamp.id.clone(),
            kind: SourceKind::Lamp,
            mobility: lamp.mobility,
            enabled: lamp.enabled,
            scripted_change: false,
            procedural_change: false,
            breakable: false,
        });
    }

    for wall in &room.walls {
        decl.receivers
            .push(ReceiverDecl::static_receiver(wall.receiver_id.clone()));
    }

    if let Some(b) = blocker {
        decl.dependencies.push(PathDependencyDecl {
            id: b.id.clone(),
            stability: b.stability,
        });

        // Declare the blocker on any direct path whose sample point sight line is occluded by it.
        for sp in &room.sample_points {
            for lamp in lamps {
                if !segment_visible(
                    add3(sp.position, scale3(sp.normal, 1e-4)),
                    lamp.position,
                    Some(b),
                ) {
                    decl.transport_paths.push(TransportPathDecl {
                        path_id: format!("{}_to_{}_direct", lamp.id, sp.receiver_id),
                        receiver_id: sp.receiver_id.clone(),
                        source_id: lamp.id.clone(),
                        term: DiffuseTerm::DirectDiffuse,
                        kind: PathKind::Direct,
                        dependency_ids: vec![b.id.clone()],
                    });
                }
            }
        }
    }

    decl
}

struct Patch {
    center: [f64; 3],
    normal: [f64; 3],
    albedo: [f64; 3],
    area: f64,
}

fn build_patches(walls: &[RoomWall]) -> Vec<Patch> {
    let mut patches = Vec::with_capacity(walls.len() * PATCHES_PER_AXIS * PATCHES_PER_AXIS);
    let step = 1.0 / (PATCHES_PER_AXIS as f64);

    for wall in walls {
        let patch_area = length3(cross3(wall.u_axis, wall.v_axis)) * step * step;
        for iu in 0..PATCHES_PER_AXIS {
            let u = (iu as f64 + 0.5) * step;
            for iv in 0..PATCHES_PER_AXIS {
                let v = (iv as f64 + 0.5) * step;
                let center = add3(
                    wall.origin,
                    add3(scale3(wall.u_axis, u), scale3(wall.v_axis, v)),
                );
                patches.push(Patch {
                    center,
                    normal: wall.normal,
                    albedo: wall.diffuse_albedo,
                    area: patch_area,
                });
            }
        }
    }

    patches
}

fn build_patch_form_factors(patches: &[Patch], blocker: Option<&RoomBlocker>) -> Vec<f64> {
    let n = patches.len();
    let mut ff = vec![0.0_f64; n * n];

    for i in 0..n {
        let pi = &patches[i];
        let origin_i = add3(pi.center, scale3(pi.normal, 1e-4));
        for j in 0..n {
            if i == j {
                continue;
            }
            let pj = &patches[j];
            let dir = sub3(pj.center, pi.center);
            let dist_sq = dot3(dir, dir);
            if dist_sq <= 1e-12 {
                continue;
            }
            let dist = dist_sq.sqrt();
            let omega = scale3(dir, 1.0 / dist);
            let cos_i = dot3(pi.normal, omega);
            let cos_j = dot3(pj.normal, scale3(omega, -1.0));
            if cos_i <= 0.0 || cos_j <= 0.0 {
                continue;
            }
            let target_j = add3(pj.center, scale3(pj.normal, 1e-4));
            if !segment_visible(origin_i, target_j, blocker) {
                continue;
            }
            // Regularized point-to-disk form factor from patch j to patch i.
            ff[i * n + j] = (cos_i * cos_j * pj.area) / (PI * dist_sq + pj.area);
        }
    }

    ff
}

#[derive(Clone, Copy)]
struct DiffusePair {
    direct: [f64; 3],
    indirect: [f64; 3],
}

fn solve_single_lamp(
    lamp: &RoomLamp,
    sample_points: &[RoomSamplePoint],
    patches: &[Patch],
    form_factors: &[f64],
    blocker: Option<&RoomBlocker>,
) -> Vec<DiffusePair> {
    if !lamp.enabled {
        return vec![
            DiffusePair {
                direct: [0.0; 3],
                indirect: [0.0; 3],
            };
            sample_points.len()
        ];
    }

    let n = patches.len();

    // 1st-bounce exitant radiosity on each wall patch from direct lamp illumination.
    let mut b1 = vec![[0.0_f64; 3]; n];
    for (i, patch) in patches.iter().enumerate() {
        let e0 = direct_irradiance(patch.center, patch.normal, lamp, blocker);
        b1[i] = mul3(patch.albedo, e0);
    }

    // 2nd-bounce exitant radiosity across wall patches.
    let mut b_total = b1.clone();
    for i in 0..n {
        let mut e1 = [0.0_f64; 3];
        let row = i * n;
        for j in 0..n {
            let f = form_factors[row + j];
            if f > 0.0 {
                e1 = add3(e1, scale3(b1[j], f));
            }
        }
        let b2 = mul3(patches[i].albedo, e1);
        b_total[i] = add3(b_total[i], b2);
    }

    // Evaluate direct and indirect diffuse irradiance at each fixed sample point.
    let mut out = Vec::with_capacity(sample_points.len());
    for sp in sample_points {
        let direct = direct_irradiance(sp.position, sp.normal, lamp, blocker);
        let origin = add3(sp.position, scale3(sp.normal, 1e-4));
        let mut indirect = [0.0_f64; 3];

        for (j, patch) in patches.iter().enumerate() {
            let dir = sub3(patch.center, sp.position);
            let dist_sq = dot3(dir, dir);
            if dist_sq <= 1e-12 {
                continue;
            }
            let dist = dist_sq.sqrt();
            let omega = scale3(dir, 1.0 / dist);
            let cos_p = dot3(sp.normal, omega);
            let cos_q = dot3(patch.normal, scale3(omega, -1.0));
            if cos_p <= 0.0 || cos_q <= 0.0 {
                continue;
            }
            let target = add3(patch.center, scale3(patch.normal, 1e-4));
            if !segment_visible(origin, target, blocker) {
                continue;
            }
            let factor = (cos_p * cos_q * patch.area) / (PI * dist_sq + patch.area);
            indirect = add3(indirect, scale3(b_total[j], factor));
        }

        out.push(DiffusePair { direct, indirect });
    }

    out
}

fn direct_irradiance(
    point: [f64; 3],
    normal: [f64; 3],
    lamp: &RoomLamp,
    blocker: Option<&RoomBlocker>,
) -> [f64; 3] {
    if !lamp.enabled {
        return [0.0; 3];
    }
    let dir = sub3(lamp.position, point);
    let dist_sq = dot3(dir, dir);
    if dist_sq <= 1e-12 {
        return [0.0; 3];
    }
    let dist = dist_sq.sqrt();
    let omega = scale3(dir, 1.0 / dist);
    let cos_theta = dot3(normal, omega);
    if cos_theta <= 0.0 {
        return [0.0; 3];
    }
    let origin = add3(point, scale3(normal, 1e-4));
    if !segment_visible(origin, lamp.position, blocker) {
        return [0.0; 3];
    }
    scale3(lamp.flux_rgb, cos_theta / (4.0 * PI * dist_sq))
}

fn segment_visible(a: [f64; 3], b: [f64; 3], blocker: Option<&RoomBlocker>) -> bool {
    let Some(box_occ) = blocker else {
        return true;
    };
    !segment_hits_aabb(a, b, box_occ.min, box_occ.max)
}

fn segment_hits_aabb(a: [f64; 3], b: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    let dir = sub3(b, a);
    let mut t_min = 0.0_f64;
    let mut t_max = 1.0_f64;

    for axis in 0..3 {
        if dir[axis].abs() < 1e-12 {
            if a[axis] < min[axis] || a[axis] > max[axis] {
                return false;
            }
        } else {
            let inv = 1.0 / dir[axis];
            let mut t0 = (min[axis] - a[axis]) * inv;
            let mut t1 = (max[axis] - a[axis]) * inv;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            t_min = t_min.max(t0);
            t_max = t_max.min(t1);
            if t_max < t_min {
                return false;
            }
        }
    }

    true
}

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}
