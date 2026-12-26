//! A glTF file's own materials: the table its mesh or skin product carries, and the images that
//! become that model's maps.
//!
//! Only the materials its scene uses are read. Each distinct map becomes a texture product named
//! after the model (`meshes/crate#0.colour`), cooked for every profile like any other texture. A
//! map is keyed by its encoded image rather than by the whole file, so editing a model's geometry
//! never encodes its textures again.
//!
//! What Thrum does not draw is reported by name and left out; it never refuses the model. That
//! holds for an image nobody can read too: the cooker settles which maps exist before it writes
//! the geometry that names them.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use thrum_asset::{AlphaMode, ContentHash, ModelMaterial, ModelMaterials, Sampling, Wrap};

use crate::CookError;
use crate::texture::{self, TextureMips};

/// Version of the recipes that turn an image into a map: the BLAKE3 digest of the pinned products
/// `cooker_identity_golden_model_maps` cooks.
pub(crate) const MAP_VERSION: &str =
    "b911ecc8a14312ff29e2de186773aa8aca85e0e0c17526f27eef53fbb81e70bb";

/// What a map means, which decides its colour space, channels and mip filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Role {
    /// sRGB colour. With a cutoff its alpha is kept and tested, against this code in 1–255.
    Colour { cutoff: Option<u8> },
    /// Linear tangent-space normal.
    Normal,
    /// Linear occlusion, roughness and metalness, packed from up to two images.
    Surface { occlusion_strength: f32 },
    /// sRGB emission.
    Emissive,
}

impl Role {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Colour { .. } => "colour",
            Self::Normal => "normal",
            Self::Surface { .. } => "surface",
            Self::Emissive => "emissive",
        }
    }

    pub(crate) fn linear(self) -> bool {
        matches!(self, Self::Normal | Self::Surface { .. })
    }
}

/// Where an image's encoded bytes live, enough to tell when they change.
#[derive(Clone, Debug, PartialEq)]
enum Encoded {
    /// A file beside the model, relative to the source root once resolved.
    File(PathBuf),
    /// Written into the model's JSON, with the hash of its bytes.
    Inline(ContentHash),
    /// A byte range `[offset, length]` of the model file, with the hash of its bytes.
    Embedded(ContentHash, [u64; 2]),
    /// A byte range `[offset, length]` of an external buffer.
    Buffer(PathBuf, [u64; 2]),
}

/// One image of the glTF document.
#[derive(Clone, Debug, PartialEq)]
struct Image {
    index: usize,
    encoded: Encoded,
}

/// One map to cook.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Map {
    /// Appended to the model's manifest name.
    pub(crate) name: String,
    pub(crate) role: Role,
    /// The image, or for a surface map its occlusion then its roughness and metalness.
    images: [Option<Image>; 2],
}

impl Map {
    /// Everything the encoded map depends on besides the texture recipe, or `None` when a file
    /// it reads is not in `files`.
    pub(crate) fn identity(&self, files: &BTreeMap<PathBuf, ContentHash>) -> Option<ContentHash> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"model map\0");
        hasher.update(MAP_VERSION.as_bytes());
        hasher.update(self.role.name().as_bytes());
        match self.role {
            Role::Colour { cutoff } => {
                hasher.update(&[u8::from(cutoff.is_some()), cutoff.unwrap_or(0)])
            }
            Role::Surface { occlusion_strength } => {
                hasher.update(&occlusion_strength.to_bits().to_le_bytes())
            }
            Role::Normal | Role::Emissive => &mut hasher,
        };
        for image in &self.images {
            let Some(image) = image else {
                hasher.update(b"-");
                continue;
            };
            let hash = match &image.encoded {
                Encoded::Inline(hash) | Encoded::Embedded(hash, _) => *hash,
                Encoded::File(path) => *files.get(path)?,
                Encoded::Buffer(path, [offset, length]) => {
                    hasher.update(&offset.to_le_bytes());
                    hasher.update(&length.to_le_bytes());
                    *files.get(path)?
                }
            };
            hasher.update(hash.as_bytes());
        }
        Some(ContentHash::from_bytes(*hasher.finalize().as_bytes()))
    }

    /// Image files this map reads besides the model and its buffers.
    pub(crate) fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.images
            .iter()
            .flatten()
            .filter_map(|image| match &image.encoded {
                Encoded::File(path) => Some(path),
                _ => None,
            })
    }

    /// Whether it says how rough and how much metal the surface is.
    pub(crate) fn has_metal(&self) -> bool {
        matches!(self.role, Role::Surface { .. }) && self.images[1].is_some()
    }

    /// Its image as the file has it, of the model at `path` under the source root `root`: for a
    /// surface the roughness and metalness, or else the occlusion.
    pub(crate) fn image(&self, root: &Path, path: &Path) -> Result<image::RgbaImage, CookError> {
        let missing = || CookError::Source("a model map has no image".into());
        let image = self
            .images
            .iter()
            .flatten()
            .next_back()
            .ok_or_else(missing)?;
        image::load_from_memory(&image.read(root, path)?)
            .map(|image| image.to_rgba8())
            .map_err(CookError::ImageImport)
    }

    /// Decode and filter this map of the model at `path`, under the source root `root`. Only the
    /// images' own bytes are read, because a large model cooks many maps at once.
    pub(crate) fn prepare(&self, root: &Path, path: &Path) -> Result<TextureMips, CookError> {
        let decode = |image: &Option<Image>| {
            image
                .as_ref()
                .map(|image| {
                    let bytes = image.read(root, path)?;
                    image::load_from_memory(&bytes)
                        .map(|image| image.to_rgba8())
                        .map_err(CookError::ImageImport)
                })
                .transpose()
        };
        let [first, second] = &self.images;
        let (first, second) = (decode(first)?, decode(second)?);
        match (self.role, first, second) {
            (Role::Surface { occlusion_strength }, occlusion, metal) => {
                pack_surface(occlusion, metal, occlusion_strength)
            }
            (Role::Colour { cutoff }, Some(image), _) => Ok(texture::colour_mips(image, cutoff)),
            (Role::Emissive, Some(image), _) => Ok(texture::colour_mips(image, None)),
            (Role::Normal, Some(image), _) => Ok(texture::normal_mips(&image)),
            (_, None, _) => Err(CookError::Source("a model map has no image".into())),
        }
    }
}

impl Image {
    /// The encoded bytes, for the model at `path`.
    fn read(&self, root: &Path, path: &Path) -> Result<Vec<u8>, CookError> {
        let (bytes, hash) = match &self.encoded {
            Encoded::File(file) => return Ok(crate::fs::read(root.join(file))?),
            Encoded::Buffer(file, range) => return read_range(&root.join(file), *range),
            Encoded::Embedded(hash, range) => (read_range(path, *range)?, hash),
            Encoded::Inline(hash) => {
                let import = |source| CookError::MeshImport {
                    path: Some(path.into()),
                    source,
                };
                let document = crate::document::open(path)?;
                let bytes = image_bytes(&document, self.index, path.parent()).map_err(import)?;
                (bytes, hash)
            }
        };
        if ContentHash::of(&bytes) == *hash {
            Ok(bytes)
        } else {
            Err(CookError::SourceChanged)
        }
    }
}

/// `length` bytes of `file` from `offset`.
fn read_range(file: &Path, [offset, length]: [u64; 2]) -> Result<Vec<u8>, CookError> {
    let mut source = crate::fs::open(file)?;
    source.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    source
        .take(length)
        .read_to_end(&mut bytes)
        .map_err(|error| crate::fs::named(&error, format_args!("read {}", file.display())))?;
    if bytes.len() as u64 == length {
        Ok(bytes)
    } else {
        Err(CookError::Source("it runs past the end of its file".into()))
    }
}

/// One texture holding occlusion, roughness and metalness, whichever images they came from.
fn pack_surface(
    occlusion: Option<image::RgbaImage>,
    metal: Option<image::RgbaImage>,
    strength: f32,
) -> Result<TextureMips, CookError> {
    let extent = |image: &Option<image::RgbaImage>| {
        image.as_ref().map_or((0, 0), image::RgbaImage::dimensions)
    };
    let (a, b) = (extent(&occlusion), extent(&metal));
    let (width, height) = (a.0.max(b.0), a.1.max(b.1));
    if width == 0 || height == 0 {
        return Err(CookError::Source("a model map has no image".into()));
    }
    let fit = |image: Option<image::RgbaImage>| {
        image.map(|image| {
            if image.dimensions() == (width, height) {
                image
            } else {
                let filter = image::imageops::FilterType::Triangle;
                image::imageops::resize(&image, width, height, filter)
            }
        })
    };
    let (occlusion, metal) = (fit(occlusion), fit(metal));
    let packed = image::RgbaImage::from_fn(width, height, |x, y| {
        let occluded = occlusion.as_ref().map_or(1.0, |image| {
            1.0 + strength * (f32::from(image.get_pixel(x, y)[0]) / 255.0 - 1.0)
        });
        let [_, roughness, metalness, _] = metal
            .as_ref()
            .map_or([255; 4], |image| image.get_pixel(x, y).0);
        image::Rgba([texture::to_u8(occluded), roughness, metalness, 255])
    });
    Ok(texture::data_mips(packed))
}

/// The encoded bytes of image `index`, from the model file, a buffer or a file beside it.
fn image_bytes(
    document: &gltf::Gltf,
    index: usize,
    base: Option<&Path>,
) -> Result<Vec<u8>, gltf::Error> {
    let image = document
        .images()
        .nth(index)
        .ok_or(gltf::Error::MissingBlob)?;
    match image.source() {
        gltf::image::Source::Uri { uri, .. } => {
            gltf::buffer::Data::from_source(gltf::buffer::Source::Uri(uri), base).map(|data| data.0)
        }
        gltf::image::Source::View { view, .. } => {
            let range = view.offset()..view.offset() + view.length();
            let short = gltf::Error::BufferLength {
                buffer: view.buffer().index(),
                expected: range.end,
                actual: 0,
            };
            match view.buffer().source() {
                gltf::buffer::Source::Bin => document
                    .blob
                    .as_ref()
                    .and_then(|blob| blob.get(range))
                    .map(<[u8]>::to_vec)
                    .ok_or(short),
                source @ gltf::buffer::Source::Uri(_) => {
                    let data = gltf::buffer::Data::from_source(source, base)?;
                    data.0.get(range).map(<[u8]>::to_vec).ok_or(short)
                }
            }
        }
    }
}

/// What a glTF file says about its materials, read once for each version of the file.
#[derive(Clone, Debug, Default)]
pub(crate) struct Model {
    /// The files it is made of besides its own, relative to the source root: buffers, what says how
    /// it walks and the motion it borrows.
    pub(crate) buffers: Vec<PathBuf>,
    /// Maps in table order.
    pub(crate) maps: Vec<Map>,
    /// What the file asks for that Thrum leaves out or draws another way, one sentence each.
    pub(crate) notes: Vec<String>,
    /// What it can play, in file order.
    pub(crate) clips: Vec<crate::rig::ClipName>,
    /// Those of `notes` that say why something of its clips is left out.
    pub(crate) clip_notes: Vec<crate::rig::ClipNote>,
    /// What its `.figure.ron` says, when it has one.
    pub(crate) figure: Option<crate::figure::file::FigureFile>,
    /// The files that it borrows clips from.
    pub(crate) motion: Vec<PathBuf>,
    /// The names of its meshes that are cloth, each once.
    pub(crate) cloths: Vec<String>,
    /// What stands where, for a file that is a level.
    pub(crate) level: Option<std::sync::Arc<crate::level::Outline>>,
    /// Names of maps left out because an image is missing or cannot be read.
    left_out: Vec<String>,
    materials: Vec<ModelMaterial>,
    /// Table index and texture-coordinate set of each glTF material, `None` for the default one.
    slots: HashMap<Option<usize>, (u32, u32)>,
}

impl Model {
    /// Read the model in `bytes`, which came from `path` under the source root `root`.
    pub(crate) fn read(root: &Path, path: &Path, bytes: &[u8]) -> Result<Self, CookError> {
        let (document, notes) = crate::document::parse(bytes)?;
        let directory = path.parent().unwrap_or(Path::new(""));
        let unknown = notes.iter().map(|why| crate::rig::ClipNote {
            clip: None,
            why: why.clone(),
        });
        let mut model = Self {
            clip_notes: unknown.collect(),
            notes,
            ..Self::default()
        };
        for buffer in document.buffers() {
            if let gltf::buffer::Source::Uri(uri) = buffer.source()
                && !uri.starts_with("data:")
            {
                model.buffers.push(beside(directory, uri).ok_or_else(|| {
                    CookError::Source(format!("glTF buffer outside the source tree: {uri}"))
                })?);
            }
        }
        // A binary glTF is a 12-byte header, the JSON chunk and the binary chunk, each behind an
        // 8-byte header of its own that starts with its length.
        let json = bytes.get(12..16).and_then(|word| word.try_into().ok());
        let mut reader = Reader {
            document: &document,
            blob: json.map_or(0, |json| 28 + u64::from(u32::from_le_bytes(json))),
            directory,
            base: root.join(directory),
            level: crate::level::is_level(path),
            model: &mut model,
        };
        reader.scene();
        reader.extensions();
        if !crate::face::is_source(path) {
            model.notes.extend(crate::rig::resting_shapes(&document));
        }
        if crate::level::is_level(path) {
            let buffers =
                crate::document::buffers(&document, document.blob.clone(), &root.join(path));
            let buffers = buffers.map_err(|source| CookError::MeshImport { path: None, source })?;
            let name = crate::level::stem(path);
            let name = name
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            let level = crate::level::read(&name, &document, &buffers, &model)?;
            model.notes.extend(level.notes.iter().cloned());
            model.level = Some(std::sync::Arc::new(level));
        } else if !crate::face::is_source(path) {
            let mut left_out = Vec::new();
            model.clips = crate::rig::clips(&document, &mut left_out);
            model
                .notes
                .extend(left_out.iter().map(|note| note.why.clone()));
            model.clip_notes.extend(left_out);
            crate::rig::borrowed::borrow(root, path, &document, &mut model)?;
            model.cloths = crate::rig::cloths(&document, &model.clips);
        }
        Ok(model)
    }

    /// Every file it is read from besides its own, once each.
    pub(crate) fn files(&self) -> Vec<&PathBuf> {
        let images = self.maps.iter().flat_map(Map::files);
        let mut files: Vec<_> = self.buffers.iter().chain(images).collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    /// The names of its clips.
    pub(crate) fn clip_names(&self) -> Vec<&str> {
        self.clips.iter().map(|clip| &*clip.name).collect()
    }

    /// This model without the maps `lost` gives a reason for, each reported.
    pub(crate) fn without(&self, lost: impl Fn(&Map) -> Option<String>) -> Self {
        let mut model = self.clone();
        let Self {
            maps,
            notes,
            left_out,
            materials,
            ..
        } = &mut model;
        maps.retain(|map| {
            let Some(reason) = lost(map) else {
                return true;
            };
            notes.push(format!("map {} is left out: {reason}", map.name));
            left_out.push(map.name.clone());
            for material in &mut *materials {
                for slot in [
                    &mut material.colour_map,
                    &mut material.normal_map,
                    &mut material.surface_map,
                    &mut material.emissive_map,
                ] {
                    slot.take_if(|name| *name == map.name);
                }
            }
            false
        });
        model
    }

    /// The action key of the geometry product, whose table names only the maps that exist.
    pub(crate) fn geometry_key(&self, key: ContentHash) -> ContentHash {
        if self.left_out.is_empty() {
            return key;
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(key.as_bytes());
        for name in &self.left_out {
            hasher.update(name.as_bytes());
            hasher.update(b"\0");
        }
        ContentHash::from_bytes(*hasher.finalize().as_bytes())
    }

    /// The table index and texture-coordinate set of a primitive's material.
    pub(crate) fn slot(&self, material: &gltf::Material<'_>) -> (u32, u32) {
        self.slots
            .get(&material.index())
            .copied()
            .unwrap_or_default()
    }

    /// What its triangles wear, in table order.
    pub(crate) fn materials(&self) -> &[ModelMaterial] {
        &self.materials
    }

    /// Whether the back of a triangle wearing table entry `material` is visible.
    pub(crate) fn double_sided(&self, material: u32) -> bool {
        self.materials
            .get(material as usize)
            .is_some_and(|material| material.double_sided)
    }

    /// What it says of a part of it that wears only these entries of its table, in their order.
    pub(crate) fn wearing(&self, worn: &std::collections::BTreeSet<u32>) -> Self {
        let own = |slot: &u32| self.materials.get(*slot as usize).cloned();
        Self {
            materials: worn.iter().filter_map(own).collect(),
            slots: self.slots.clone(),
            ..Self::default()
        }
    }

    /// The table for a product whose submesh `i` wears material `submeshes[i]`, or `None` when
    /// the file names no material: a product without a table wears glTF's default throughout.
    pub(crate) fn table(&self, submeshes: Vec<u32>) -> Result<Option<ModelMaterials>, CookError> {
        if self.slots.keys().all(Option::is_none) {
            return Ok(None);
        }
        Ok(Some(ModelMaterials::new(
            self.materials.clone(),
            submeshes,
        )?))
    }
}

/// How a file is made a level, at the end of a note.
const LEVEL: &str = " by a name that ends in .level.glb";

struct Reader<'a> {
    document: &'a gltf::Gltf,
    /// Where a binary model's own buffer starts in its file.
    blob: u64,
    directory: &'a Path,
    base: PathBuf,
    /// Whether the file is a level, whose lamps, cameras and copies are taken.
    level: bool,
    model: &'a mut Model,
}

impl Reader<'_> {
    fn note(&mut self, note: String) {
        if !self.model.notes.contains(&note) {
            self.model.notes.push(note);
        }
    }

    /// Read every material the scene's triangles wear, in glTF order.
    fn scene(&mut self) {
        let document = self.document;
        let scene = document
            .default_scene()
            .or_else(|| document.scenes().next());
        let mut nodes: Vec<_> = scene.into_iter().flat_map(|scene| scene.nodes()).collect();
        let mut used = BTreeMap::new();
        while let Some(node) = nodes.pop() {
            let (role, odd) = crate::solid::role(&node);
            if role == crate::solid::Role::Out {
                continue;
            }
            nodes.extend(node.children());
            if !self.level {
                if let Some(odd) = odd {
                    self.note(odd);
                }
                if node.camera().is_some() {
                    self.note(format!(
                        "its cameras are left out; give the scene a camera instead, or make the \
                         file a level{LEVEL}"
                    ));
                }
            }
            if !role.drawn() {
                continue;
            }
            for primitive in node.mesh().into_iter().flat_map(|mesh| mesh.primitives()) {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    self.note(
                        "its points, lines, strips and fans are left out; export triangles".into(),
                    );
                    continue;
                }
                if primitive.get(&gltf::Semantic::Colors(0)).is_some() {
                    self.note(
                        "vertex colours are ignored; bake them into the base colour texture".into(),
                    );
                }
                let material = primitive.material();
                // The unnamed default material sorts after every authored one.
                used.insert(material.index().unwrap_or(usize::MAX), material);
            }
        }
        for material in used.into_values() {
            let slot = u32::try_from(self.model.materials.len()).unwrap_or(u32::MAX);
            let index = material.index();
            let (material, uv_set) = self.material(&material);
            self.model.materials.push(material);
            self.model.slots.insert(index, (slot, uv_set));
        }
    }

    fn extensions(&mut self) {
        let unsupported: Vec<_> = self
            .document
            .extensions_used()
            .filter_map(|name| {
                let advice = match name {
                    // Drawn, noted where it is used, packing that the file also has unpacked, or
                    // words about the file.
                    "KHR_materials_emissive_strength"
                    | TRANSFORM
                    | "KHR_animation_pointer"
                    | "KHR_draco_mesh_compression"
                    | "EXT_meshopt_compression"
                    | "KHR_texture_basisu"
                    | "EXT_texture_webp"
                    | "EXT_texture_avif"
                    | "MSFT_texture_dds"
                    | "KHR_xmp"
                    | "KHR_xmp_json_ld" => return None,
                    "KHR_materials_transmission" | "KHR_materials_volume" => {
                        ", so the surface is opaque; cut it out with an alpha mask, or leave a hole"
                    }
                    "KHR_materials_unlit" => {
                        ", so the surface is lit; give it an emissive texture to shine by itself"
                    }
                    "KHR_lights_punctual" | "EXT_mesh_gpu_instancing" if self.level => return None,
                    "KHR_lights_punctual" => {
                        ", so its lamps light nothing; place lights in the scene instead, or make \
                         the file a level by a name that ends in .level.glb"
                    }
                    "KHR_materials_variants" => {
                        ", so it wears its first materials; export one file for each variant"
                    }
                    "EXT_mesh_gpu_instancing" => {
                        ", so each mesh stands once; make the file a level by a name that ends in \
                         .level.glb"
                    }
                    name if name.starts_with("KHR_materials_") => {
                        "; the surface keeps its colour, roughness, metalness and normals"
                    }
                    "KHR_node_visibility" => {
                        ", so its hidden nodes show; delete them, or export them on their own"
                    }
                    _ => {
                        ", so what it adds is not there; if you miss it, build it into the meshes, \
                         textures or clips"
                    }
                };
                Some(format!("{name} is ignored{advice}"))
            })
            .collect();
        for note in unsupported {
            self.note(note);
        }
    }

    fn material(&mut self, source: &gltf::Material<'_>) -> (ModelMaterial, u32) {
        let pbr = source.pbr_metallic_roughness();
        let label = source.name().map_or_else(
            || {
                source
                    .index()
                    .map_or_else(|| "default".into(), |index| index.to_string())
            },
            |name| format!("'{name}'"),
        );
        let unit = |value: f32| value.clamp(0.0, 1.0);
        let base_colour = pbr.base_color_factor().map(unit);
        let alpha = match source.alpha_mode() {
            gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => AlphaMode::Mask {
                cutoff: source.alpha_cutoff().unwrap_or(0.5).max(0.0),
            },
            gltf::material::AlphaMode::Blend => {
                // No texel can lift the material's alpha above its factor.
                let hidden = if base_colour[3] < 0.5 {
                    ", and all of it is fainter than that, so it does not show"
                } else {
                    ""
                };
                self.note(format!(
                    "material {label} blends, which Thrum does not draw; it is cut out at half \
                     alpha instead{hidden}"
                ));
                AlphaMode::Blend
            }
        };
        let strength = source
            .extension_value("KHR_materials_emissive_strength")
            .and_then(|value| value.get("emissiveStrength"))
            .and_then(serde_json::Value::as_f64)
            .map_or(1.0, |value| narrow(value).clamp(0.0, MAX_EMISSION));
        let emissive = source
            .emissive_factor()
            .map(|value| (value.clamp(0.0, MAX_EMISSION) * strength).min(MAX_EMISSION));

        let colour = pbr.base_color_texture();
        let surface = pbr.metallic_roughness_texture();
        let glow = source
            .emissive_texture()
            .filter(|_| emissive.iter().any(|channel| *channel > 0.0));
        let normal = source.normal_texture().filter(|map| map.scale() != 0.0);
        let occlusion = source
            .occlusion_texture()
            .filter(|map| map.strength() > 0.0);
        // One set of coordinates and one sampler serve every map: those of the first.
        let info = |map: &gltf::texture::Info<'_>| (map.tex_coord(), sampling(&map.texture()));
        let first = [
            colour.as_ref().map(info),
            normal
                .as_ref()
                .map(|map| (map.tex_coord(), sampling(&map.texture()))),
            surface.as_ref().map(info),
            glow.as_ref().map(info),
            occlusion
                .as_ref()
                .map(|map| (map.tex_coord(), sampling(&map.texture()))),
        ];
        let (uv_set, sampling) = first.into_iter().flatten().next().unwrap_or_default();

        let place = Place {
            label: &label,
            uv_set,
            sampling,
        };
        let transformed =
            |info: &gltf::texture::Info<'_>| info.extension_value(TRANSFORM).is_some();
        let colour_image = colour.and_then(|map| {
            self.image(
                &place,
                "base colour",
                map.tex_coord(),
                transformed(&map),
                &map.texture(),
            )
        });
        let normal_scale = normal
            .as_ref()
            .map_or(1.0, gltf::material::NormalTexture::scale);
        let normal_image = normal.and_then(|map| {
            let moved = map.extension_value(TRANSFORM).is_some();
            self.image(&place, "normal", map.tex_coord(), moved, &map.texture())
        });
        let occlusion_strength = occlusion.as_ref().map_or(1.0, |map| unit(map.strength()));
        let occlusion_image = occlusion.and_then(|map| {
            let moved = map.extension_value(TRANSFORM).is_some();
            self.image(&place, "occlusion", map.tex_coord(), moved, &map.texture())
        });
        let surface_image = surface.and_then(|map| {
            self.image(
                &place,
                "metallic-roughness",
                map.tex_coord(),
                transformed(&map),
                &map.texture(),
            )
        });
        let emissive_image = glow.and_then(|map| {
            self.image(
                &place,
                "emissive",
                map.tex_coord(),
                transformed(&map),
                &map.texture(),
            )
        });

        let number = source.index().unwrap_or_default();
        let cutoff = alpha
            .cutoff()
            .map(|cutoff| texture::to_u8(cutoff / base_colour[3].max(1e-6)).max(1));
        let material = ModelMaterial {
            name: source.name().unwrap_or_default().to_owned(),
            base_colour,
            metalness: unit(pbr.metallic_factor()),
            roughness: unit(pbr.roughness_factor()),
            normal_scale,
            occlusion_strength,
            emissive,
            alpha,
            double_sided: source.double_sided(),
            sampling,
            colour_map: self.map(number, Role::Colour { cutoff }, [colour_image, None]),
            normal_map: self.map(number, Role::Normal, [normal_image, None]),
            surface_map: self.map(
                number,
                Role::Surface {
                    occlusion_strength: if occlusion_image.is_some() {
                        occlusion_strength
                    } else {
                        1.0
                    },
                },
                [occlusion_image, surface_image],
            ),
            emissive_map: self.map(number, Role::Emissive, [emissive_image, None]),
        };
        (material, uv_set)
    }

    /// The name of the map made from `images`, shared with an earlier material that wants the
    /// same one.
    fn map(&mut self, material: usize, role: Role, images: [Option<Image>; 2]) -> Option<String> {
        if images.iter().all(Option::is_none) {
            return None;
        }
        let maps = &mut self.model.maps;
        let known = maps
            .iter()
            .find(|map| map.role == role && map.images == images)
            .map(|map| map.name.clone());
        Some(known.unwrap_or_else(|| {
            let name = format!("#{material}.{}", role.name());
            maps.push(Map {
                name: name.clone(),
                role,
                images,
            });
            name
        }))
    }

    /// The image of one texture reference, or `None` with a note when it cannot be drawn.
    fn image(
        &mut self,
        place: &Place<'_>,
        what: &str,
        uv_set: u32,
        transformed: bool,
        texture: &gltf::Texture<'_>,
    ) -> Option<Image> {
        let Place {
            label,
            uv_set: chosen,
            sampling: shared,
        } = *place;
        if uv_set != chosen {
            self.note(format!(
                "material {label}: the {what} map is left out: it uses texture coordinates \
                 {uv_set} where the material's other maps use {chosen}"
            ));
            return None;
        }
        if transformed {
            self.note(format!(
                "material {label}: the {what} map ignores {TRANSFORM}; it is drawn untransformed"
            ));
        }
        if sampling(texture) != shared {
            self.note(format!(
                "material {label}: the {what} map wraps and filters as the material's other maps \
                 do, not as its own sampler asks"
            ));
        }
        let source = texture.source();
        let encoded = match self.encoded(&source) {
            Ok(encoded) => encoded,
            Err(reason) => {
                self.note(format!(
                    "material {label}: the {what} map is left out: {reason}"
                ));
                return None;
            }
        };
        Some(Image {
            index: source.index(),
            encoded,
        })
    }

    fn encoded(&self, image: &gltf::Image<'_>) -> Result<Encoded, String> {
        match image.source() {
            gltf::image::Source::Uri { uri, .. } if !uri.starts_with("data:") => {
                beside(self.directory, uri)
                    .map(Encoded::File)
                    .ok_or_else(|| {
                        format!("{uri} is outside the source tree; put it in the game's `assets`")
                    })
            }
            gltf::image::Source::View { view, .. }
                if let gltf::buffer::Source::Uri(uri) = view.buffer().source()
                    && !uri.starts_with("data:") =>
            {
                let range = [view.offset() as u64, view.length() as u64];
                beside(self.directory, uri)
                    .map(|path| Encoded::Buffer(path, range))
                    .ok_or_else(|| {
                        format!("{uri} is outside the source tree; put it in the game's `assets`")
                    })
            }
            source => {
                let bytes = image_bytes(self.document, image.index(), Some(&self.base))
                    .map_err(|error| error.to_string())?;
                match image::guess_format(&bytes) {
                    Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg) => {
                        let hash = ContentHash::of(&bytes);
                        Ok(match source {
                            gltf::image::Source::View { view, .. }
                                if matches!(view.buffer().source(), gltf::buffer::Source::Bin) =>
                            {
                                let start = self.blob + view.offset() as u64;
                                Encoded::Embedded(hash, [start, view.length() as u64])
                            }
                            _ => Encoded::Inline(hash),
                        })
                    }
                    Ok(other) => Err(format!("{other:?} images are not supported")),
                    Err(_) => Err("its image is neither PNG nor JPEG".into()),
                }
            }
        }
    }
}

/// What a product stores of its materials' texture coordinates: nothing when they are the
/// vertices' `own`.
pub(crate) fn stored_uvs(
    own: impl Iterator<Item = [f32; 2]>,
    material: Vec<[f32; 2]>,
) -> Vec<[f32; 2]> {
    if own.eq(material.iter().copied()) {
        Vec::new()
    } else {
        material
    }
}

/// The glTF extension that moves, turns or scales one map's texture coordinates.
const TRANSFORM: &str = "KHR_texture_transform";

/// The brightest emission a material keeps, as a multiple of white: the largest value a
/// half-float picture holds.
const MAX_EMISSION: f32 = 65_504.0;

/// The material a texture reference belongs to, and the coordinates and sampler its maps share.
struct Place<'a> {
    label: &'a str,
    uv_set: u32,
    sampling: Sampling,
}

/// How a glTF texture asks to be sampled.
fn sampling(texture: &gltf::Texture<'_>) -> Sampling {
    use gltf::texture::{MagFilter, WrappingMode};
    let sampler = texture.sampler();
    Sampling {
        wrap: [sampler.wrap_s(), sampler.wrap_t()].map(|wrap| match wrap {
            WrappingMode::Repeat => Wrap::Repeat,
            WrappingMode::MirroredRepeat => Wrap::Mirror,
            WrappingMode::ClampToEdge => Wrap::Clamp,
        }),
        hard_texels: sampler.mag_filter() == Some(MagFilter::Nearest),
    }
}

/// The file a glTF URI names from `directory`, relative to the source root, or `None` when it
/// leaves the root.
pub(crate) fn beside(directory: &Path, uri: &str) -> Option<PathBuf> {
    let mut path = directory.to_path_buf();
    for component in Path::new(&decoded(uri)).components() {
        match component {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}

/// `uri` with its `%xx` escapes decoded; a malformed escape stays as written.
fn decoded(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| uri.get(at + 1..at + 3))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| uri.to_owned())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a strength is stored at the record's own precision"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}
