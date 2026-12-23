//! The original yard sits on the lake bank. Drawn meshes and rain
//! receivers take the same translation. The lake keeps its surveyed bed.
use super::{
    Arc, Bed, Body, BodyKind, Error, Map, MeshPlacement, RainRegion, RainTiles, WetGround,
    rain_yard,
};
use glam::DVec3;
use thrum_rain_model::{
    Drain, Ground, Profile, RainPatch, RainState, RainTerrain, Shelter, ShelterGrid, Tree,
};
use thrum_water_model::{HollowOptics, NO_HOLLOW, Stage};

const LAKE: f64 = 12.0;
const YARD: RainRegion = RainRegion {
    origin: [162.0, 34.0],
    spacing: 0.125,
    size: [80, 64],
};
const BANK: RainRegion = RainRegion {
    origin: [160.0, 24.0],
    spacing: YARD.spacing,
    size: [128, 160],
};
const GRADE: [f32; 3] = [18.0, -4.32, -27.0];
// Move the open roof and its feet over the lip of the shallow depression.
const EAVE: [f32; 3] = [15.75, -4.46, -28.15];

pub(super) fn placements() -> [MeshPlacement; 5] {
    let [paving, track, roof, posts, wall] = rain_yard::placements(true);
    [
        paving.at(GRADE),
        track.at(GRADE),
        roof.at(EAVE),
        posts.at(EAVE),
        wall.at(GRADE),
    ]
}

fn translate(mesh: &[u8], vertices: usize, faces: usize, by: [f32; 3]) -> Vec<[[f64; 3]; 3]> {
    let mut triangles = super::super::mesh_triangles(mesh, 12 * vertices, 12 * faces);
    for p in triangles.iter_mut().flatten() {
        for (x, dx) in p.iter_mut().zip(by) {
            *x += f64::from(dx);
        }
    }
    triangles
}

pub(in crate::island) fn shelters(
    profile: &Profile,
    origin: [f64; 2],
    grade: [f32; 3],
    eave: [f32; 3],
) -> Result<ShelterGrid, Box<dyn Error>> {
    let mut roof = translate(
        include_bytes!("../../../assets/meshes/rain-yard-roof.bin"),
        24,
        12,
        eave,
    );
    roof.extend(translate(
        include_bytes!("../../../assets/meshes/rain-yard-posts.bin"),
        5 * 24,
        5 * 12,
        eave,
    ));
    let wall = translate(
        include_bytes!("../../../assets/meshes/rain-yard-wall.bin"),
        24,
        12,
        grade,
    );
    let solids = [
        Shelter {
            name: "open roof and posts".into(),
            triangles: roof,
            share: 0.0,
        },
        Shelter {
            name: "wall".into(),
            triangles: wall,
            share: 0.0,
        },
    ];
    Ok(ShelterGrid::prepare(origin, [100, 80], &solids, profile)?)
}

fn yard(island: &Bed, shelter: &ShelterGrid, profile: &Profile) -> Result<Tree, Box<dyn Error>> {
    let mut mesh = translate(
        include_bytes!("../../../assets/meshes/rain-yard-paving.bin"),
        201 * 101,
        200 * 100 * 2,
        GRADE,
    );
    mesh.extend(translate(
        include_bytes!("../../../assets/meshes/rain-yard-track.bin"),
        201 * 61,
        200 * 60 * 2,
        GRADE,
    ));
    let paving = Bed::from_triangles(YARD.centre(0), YARD.spacing, YARD.size, f64::MAX, &mesh)
        .map_err(|e| format!("{e:?}"))?;
    let mut heights = paving.heights().to_vec();
    for (i, y) in heights.iter_mut().enumerate() {
        *y = y.max(island.height(YARD.centre(i)).ok_or("yard outside island")?);
    }
    let ground = Ground::new(YARD.origin, YARD.spacing, YARD.size, heights)?;
    Ok(Tree::prepare(&ground, shelter.canopy(), profile)?)
}

fn patches(island: &Bed, tree: &Tree) -> Result<Vec<RainPatch>, Box<dyn Error>> {
    let mut ground = Vec::with_capacity(BANK.count()?);
    for i in 0..BANK.count()? {
        let p = BANK.centre(i);
        let mut bed = island.height(p).ok_or("bank outside island")?;
        let mut class = 1;
        let mut drain = Drain::Reservoir(LAKE);
        if let Some(j) = YARD.index(p) {
            // The sides of the paving slope under the bank. Use the same
            // upper surface for the receiver and its material, or the wet
            // grout pattern continues across the exposed grass.
            if p[1] >= YARD.origin[1] + 3.0 && tree.ground().heights()[j] > bed {
                class = 2;
            }
            bed = tree.ground().heights()[j];
            drain = match tree.labels()[j] {
                NO_HOLLOW => Drain::Edge,
                label => Drain::Hollow(label),
            };
        }
        ground.push(RainPatch {
            bed,
            normal: [0.0, 1.0, 0.0],
            class,
            drain,
        });
    }
    for i in 0..ground.len() {
        let p = BANK.centre(i);
        let difference = |axis: usize| {
            let at = |s: f64| {
                let mut q = p;
                q[axis] += s * BANK.spacing;
                BANK.index(q).map_or(ground[i].bed, |j| ground[j].bed)
            };
            (at(-1.0) - at(1.0)) / (2.0 * BANK.spacing)
        };
        ground[i].normal = DVec3::new(difference(0), 1.0, difference(1))
            .normalize()
            .to_array();
    }
    Ok(ground)
}

pub(super) fn prepare(dt: f64) -> Result<(Map, RainTiles, WetGround), Box<dyn Error>> {
    let island = super::super::terrain_bed(include_bytes!("../../../assets/meshes/island.bin"))?;
    let profile = Profile {
        edge_width: 0.12,
        ..Profile::default()
    };
    let shelters = Arc::new(shelters(&profile, YARD.origin, GRADE, EAVE)?);
    let tree = Arc::new(yard(&island, &shelters, &profile)?);
    // Standing water from an earlier shower. The new shower starts dry.
    let mut state = RainState::new(&tree);
    // Let the advancing rain cross both paving and free water under the
    // roof. A full bowl would hide the moving dry edge on the slabs.
    let eave = tree.labels()[YARD.index([168.1, 39.88]).expect("roof over paving")];
    for hollow in 0..u32::try_from(tree.hollow_count())? {
        let fraction = if hollow == eave { 0.23 } else { 0.72 };
        state.pour(&tree, hollow, tree.capacity(hollow) * fraction)?;
    }
    let mut materials = rain_yard::film_classes();
    // The thin finish takes a few micrometres of water before it saturates.
    // Keep the deeper track dry enough to absorb the same short shower.
    materials[1].relief = 0.000_045;
    materials[1].pores = 0.000_004;
    materials[2].relief = 0.00004;
    materials[2].pores = 0.000_009;
    let mut finishes = rain_yard::wet_classes(&materials);
    finishes[1].pattern.elevation = [13.77, 13.84];
    let terrain = RainTerrain {
        weather: super::WEATHER,
        region: BANK,
        ground: patches(&island, &tree)?,
        classes: [2, 0, 1].map(|i| materials[i]).to_vec(),
        shelters: Arc::clone(&shelters),
        tree: Some(Arc::clone(&tree)),
    };
    let tiles = RainTiles::new(terrain, Some(state), dt)?;
    let mut wet = WetGround::new_spatial(&tiles, &finishes).ok_or("bank wetness projection")?;
    if !wet.publish_spatial(&tiles) {
        return Err("unavailable initial bank stores".into());
    }
    let clear = HollowOptics {
        extinction: 1.65,
        scatter: [0.018, 0.024, 0.03],
        bed_tint: [0.92, 0.94, 0.96],
    };
    let hollows = tree
        .water_hollows(tiles.levels())
        .and_then(|h| h.with_optical_types(vec![Some(clear); tree.hollow_count()]))
        .map_err(|e| format!("{e:?}"))?;
    let forcing = super::lake_forcing();
    let mut declarations = super::super::bodies(&forcing, 0.0);
    // Fixed stage, with the short fetch here at the bank.
    declarations[1].stage.max = 0.0;
    declarations[1].fetch = forcing.fetch;
    declarations.push(Body {
        name: "Lake paving".into(),
        kind: BodyKind::Hollows(hollows),
        level: 0.0,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 1.0,
        gains: [0.0; 4],
    });
    let mut settings = super::super::map_profile(false);
    settings.margin_height = 0.15;
    let mut map = Map::prepare(island, declarations, settings).map_err(|e| format!("{e:?}"))?;
    map.set_forcing(&forcing).map_err(|e| format!("{e:?}"))?;
    let bands =
        rain_yard::bands(Arc::new(shelters.canopy().clone())).map_err(|e| format!("{e:?}"))?;
    map.set_rain(Some(bands));
    Ok((map, tiles, wet))
}
