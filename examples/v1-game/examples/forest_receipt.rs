//! Offline source and product receipt. This never derives its expected sizes from renderer stats.
use std::{collections::BTreeSet, error::Error, fs, mem::size_of, path::Path};

use serde::Deserialize;
use serde_json::{Value, json};
use thrum_asset::{AssetStore, ContentHash, Ktx2, Manifest, MeshProduct, Profile};
use thrum_core::profile::Number;
use thrum_sim3d::{Heightfield, RayMode, Vector3};
use v1_game::ForestValley;

#[derive(Deserialize)]
struct Binding {
    tiles: Vec<Tile>,
    detail_normal: Option<DetailNormal>,
    #[serde(default)]
    bank_kit: Option<BankKit>,
    #[serde(default)]
    river: Option<Value>,
}

#[derive(Deserialize)]
struct BankKit {
    delivery_root: String,
    placements: Vec<BankPlacement>,
}

#[derive(Deserialize)]
struct BankPlacement {
    role: String,
    mesh: String,
    texture: String,
    detail_normal: Option<String>,
    triangles: usize,
}

#[derive(Deserialize)]
struct DetailNormal {
    texture: String,
}

#[derive(Deserialize)]
struct Tile {
    patch: [u32; 2],
    texture: String,
    lods: Vec<Lod>,
}

#[derive(Deserialize)]
struct Lod {
    mesh: String,
    triangles: usize,
}

#[derive(Default)]
struct Account {
    seen: BTreeSet<String>,
    mesh_bytes: usize,
    texture_bytes: u64,
    uploaded_bytes: u64,
    source_bytes: u64,
    meshlet_ranges: usize,
    products: Vec<Value>,
}

#[expect(clippy::print_stdout, reason = "the receipt is the command output")]
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [folder, store] = args.as_slice() else {
        return Err("usage: forest_receipt BINDING_DIRECTORY COOKED_STORE".into());
    };
    let folder = Path::new(folder);
    let source = fs::read_to_string(folder.join("valley.json"))?;
    let ground = fs::read(folder.join("ground.bin"))?;
    let surface = fs::read(folder.join("surface.bin")).ok();
    let river = fs::read(folder.join("river.bin")).ok();
    let valley =
        ForestValley::open_with_extras(&source, &ground, surface.as_deref(), river.as_deref())?;
    let binding: Binding = serde_json::from_str(&source)?;
    let store = AssetStore::new(Path::new(store));
    let head = valley.publication();
    let manifest = store.load_manifest(&head)?;
    let contacts = contacts(&valley, &Heightfield::decode(&ground)?)?;
    let mut landmark_samples = serde_json::Map::new();
    for name in ["soil_slope", "stony_margin"] {
        if let Some([x, z]) = valley.landmark(name)
            && let Some(sample) = valley.ground_sample(x, z)?
        {
            let patch =
                valley.drainage_patch([f64::from(x) - 0.5, f64::from(z) - 0.5], 1.0, [2, 2])?;
            landmark_samples.insert(
                name.into(),
                json!({
                    "position_m": [x, z],
                    "height_m": sample.height_m,
                    "slope": sample.slope,
                    "normal": sample.normal,
                    "ground_class": sample.class.name(),
                    "planting_weight": sample.planting_weight,
                    "relief_m": sample.relief_m,
                    "puddles_patch_heights_m": patch.ground.heights(),
                    "puddles_patch_slopes": patch.slopes,
                    "puddles_patch_relief_m": patch.relief_m,
                }),
            );
        }
    }
    let mut profiles = serde_json::Map::new();
    for profile in Profile::ALL {
        let record = account(&store, &manifest, &binding, profile)?;
        profiles.insert(profile.name().into(), record);
    }
    println!(
        "{}",
        json!({
            "root": head.manifest.to_hex(),
            "generation": head.generation,
            "ground_contacts": contacts,
            "landmarks": landmark_samples,
            "material_samples": material_samples(&binding),
            "profiles": profiles,
        })
    );
    Ok(())
}

fn account(
    store: &AssetStore,
    manifest: &Manifest,
    binding: &Binding,
    profile: Profile,
) -> Result<Value, Box<dyn Error>> {
    let mut expected = Account::default();
    let mut placements = 0;
    let has_river_mirror = binding.river.is_some();
    for tile in &binding.tiles {
        for lod in &tile.lods {
            placements += 1;
            let entry = manifest
                .resolve(&lod.mesh, &[Profile::Portable])
                .ok_or("tile mesh missing")?;
            expected.mesh(store, entry.product, tile.patch, lod, has_river_mirror)?;
        }
        let entry = manifest
            .resolve(&tile.texture, &[profile, Profile::Portable])
            .ok_or("tile texture missing")?;
        expected.texture(store, entry.product, &tile.texture)?;
    }
    if let Some(detail) = &binding.detail_normal {
        // Every tile level shares the one resident detail product.
        let entry = manifest
            .resolve(&detail.texture, &[profile, Profile::Portable])
            .ok_or("detail normal missing")?;
        expected.texture(store, entry.product, &detail.texture)?;
    }
    let mut bank_kit_products = serde_json::Map::new();
    if let Some(kit) = &binding.bank_kit {
        for prop in &kit.placements {
            placements += 1;
            let mesh_entry = manifest
                .resolve(&prop.mesh, &[Profile::Portable])
                .ok_or_else(|| format!("bank kit mesh missing: {}", prop.mesh))?;
            expected.mesh(
                store,
                mesh_entry.product,
                [0, 0],
                &Lod {
                    mesh: prop.mesh.clone(),
                    triangles: prop.triangles,
                },
                has_river_mirror,
            )?;
            let tex_entry = manifest
                .resolve(&prop.texture, &[profile, Profile::Portable])
                .ok_or_else(|| format!("bank kit texture missing: {}", prop.texture))?;
            expected.texture(store, tex_entry.product, &prop.texture)?;
            let normal_entry = if let Some(normal) = &prop.detail_normal {
                let entry = manifest
                    .resolve(normal, &[profile, Profile::Portable])
                    .ok_or_else(|| format!("bank kit detail normal missing: {normal}"))?;
                expected.texture(store, entry.product, normal)?;
                Some((entry.product, entry.profile))
            } else {
                None
            };
            bank_kit_products.entry(prop.role.clone()).or_insert_with(|| {
                json!({
                    "mesh": mesh_entry.product.to_hex(),
                    "base_colour": tex_entry.product.to_hex(),
                    "detail_normal": normal_entry.map(|(h, p)| [h.to_hex(), p.name().to_owned()]),
                    "delivery_root": kit.delivery_root,
                })
            });
        }
    }
    // Direct draw uses one 5×vec4 instance and one 5×vec4 material per placement.
    // The three shared normal/ORM/emissive fallbacks are one RGBA8 texel each.
    let material_bytes = expected.texture_bytes + placements * (80 + 80) + 12;
    let chunk = thrum_asset_gpu::COPY_UNIT;
    let chunks = expected
        .uploaded_bytes
        .div_ceil(chunk)
        .min(thrum_asset_gpu::STAGING_CHUNKS);
    Ok(json!({
        "mesh_bytes": expected.mesh_bytes,
        "material_bytes": material_bytes,
        "staging_bytes": chunk * chunks,
        "uploaded_bytes": expected.uploaded_bytes,
        "source_product_bytes": expected.source_bytes,
        "cpu_meshlet_ranges_bytes": expected.meshlet_ranges,
        "placements": placements,
        "bank_kit_products": bank_kit_products,
        "products": expected.products,
    }))
}

impl Account {
    fn mesh(
        &mut self,
        store: &AssetStore,
        hash: ContentHash,
        patch: [u32; 2],
        lod: &Lod,
        include_meshlet_cull_buffers: bool,
    ) -> Result<(), Box<dyn Error>> {
        if !self.seen.insert(hash.to_hex()) {
            return Ok(());
        }
        let mesh = MeshProduct::open(store.map(&hash)?)?;
        let vertices = mesh.positions().len();
        let indices = mesh.indices().len();
        if indices != lod.triangles * 3 {
            return Err(format!("cooked triangle count differs at {:?}", lod.mesh).into());
        }
        self.source_bytes += u64::try_from(mesh.bytes().len())?;
        let attributes = size_of::<thrum_asset::layout::VertexAttributes>();
        let streams = [vertices * 12, vertices * attributes, indices * 4];
        let meshlet_count = mesh.meshlets().len();
        // When scene_mirror is active on the river, cooked-draw uploads per-meshlet
        // ranges (8 B) and bounds (48 B) alongside the vertex/index streams.
        let cull_bytes = if include_meshlet_cull_buffers && meshlet_count > 0 {
            (meshlet_count * 8).next_multiple_of(4).max(16)
                + (meshlet_count * 48).next_multiple_of(4).max(16)
        } else {
            0
        };
        let cull_upload = if include_meshlet_cull_buffers && meshlet_count > 0 {
            (meshlet_count * 8).next_multiple_of(4) + (meshlet_count * 48).next_multiple_of(4)
        } else {
            0
        };
        self.mesh_bytes += streams
            .iter()
            .map(|bytes| bytes.next_multiple_of(4).max(16))
            .sum::<usize>()
            + cull_bytes;
        self.uploaded_bytes += u64::try_from(
            streams
                .iter()
                .map(|bytes| bytes.next_multiple_of(4))
                .sum::<usize>()
                + cull_upload,
        )?;
        self.meshlet_ranges += meshlet_count * 8;
        self.products.push(json!({
            "mesh": lod.mesh, "patch": patch, "hash": hash.to_hex(),
            "vertices": vertices, "indices": indices, "stream_bytes": streams,
        }));
        Ok(())
    }

    fn texture(
        &mut self,
        store: &AssetStore,
        hash: ContentHash,
        name: &str,
    ) -> Result<(), Box<dyn Error>> {
        if !self.seen.insert(hash.to_hex()) {
            return Ok(());
        }
        let source = store.map(&hash)?;
        self.source_bytes += u64::try_from(source.len())?;
        let texture = Ktx2::open(source)?;
        let format = texture.format();
        let mut mips = Vec::new();
        for mip in texture.levels() {
            let bytes = format.level_bytes(mip.width, mip.height, 1);
            let rows = u64::from(mip.rows_per_image(format));
            let row = u64::from(mip.bytes_per_row(format)).next_multiple_of(256);
            self.texture_bytes += bytes;
            self.uploaded_bytes += rows * row;
            mips.push([
                u64::from(mip.width),
                u64::from(mip.height),
                bytes,
                rows * row,
            ]);
        }
        self.products
            .push(json!({"texture": name, "hash": hash.to_hex(),
            "format": format!("{format:?}"), "mips": mips}));
        Ok(())
    }
}

/// Texture samples per fragment of each terrain shading path, read from the cooked shaders.
/// The forward material reads base colour, ORM and emissive. The detail path adds at most one
/// gradient sample per world projection chart, and the Sun depth pass reads no material.
fn material_samples(binding: &Binding) -> Value {
    if binding.detail_normal.is_some() {
        json!({"forward_detail": 3 + 3, "sun_depth": 0})
    } else {
        json!({"forward": 3, "sun_depth": 0})
    }
}

fn contacts(valley: &ForestValley, field: &Heightfield) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut records = Vec::new();
    let mut hits = Vec::new();
    for (name, x, z) in [
        ("riverbed", -24.0, 0.0),
        ("west bank", -39.5, 0.5),
        ("east bank", -7.5, 0.5),
        ("shared tile edge", 0.0, -4.25),
        ("outer row", 512.0, -4.25),
        ("outside valley", 512.25, -4.25),
    ] {
        let query = valley.ground_height(x, z)?;
        let start = Vector3::new(
            Number::literal(x),
            Number::from_i32(600),
            Number::literal(z),
        );
        let motion = Vector3::new(Number::ZERO, Number::from_i32(-700), Number::ZERO);
        valley
            .collision()
            .ray(start, motion, 1, RayMode::First, &mut hits)?;
        let contact = hits
            .first()
            .map(|hit| (f32::from_bits(hit.hit.point.y.to_bits()), hit.id.triangle));
        let independent = triangle_height(field, x, z);
        let matches = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() <= 0.01,
            _ => false,
        };
        if !matches(query, independent) || !matches(contact.map(|(y, _)| y), independent) {
            return Err(format!(
                "contact disagrees at {name}: {query:?} {contact:?} {independent:?}"
            )
            .into());
        }
        records.push(json!({"place":name, "x":x, "z":z, "height":query,
            "ray_contact":contact, "fine_triangle_height":independent}));
    }
    Ok(records)
}

fn triangle_height(field: &Heightfield, x: f32, z: f32) -> Option<f32> {
    for triangle in field.triangles() {
        let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] =
            triangle.map(|p| [p.x, p.y, p.z].map(|v| f32::from_bits(v.to_bits())));
        let u = [bx - ax, bz - az];
        let v = [cx - ax, cz - az];
        let px = x - ax;
        let pz = z - az;
        let denominator = u[0] * v[1] - u[1] * v[0];
        let s = (px * v[1] - pz * v[0]) / denominator;
        let t = (u[0] * pz - u[1] * px) / denominator;
        if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
            return Some(ay + s * (by - ay) + t * (cy - ay));
        }
    }
    None
}
