//! Where a cooked mesh stands: the placement, its builder and the rigid-transform check.

use std::fmt;

use crate::CookedMaterial;

/// Relative tolerance of the rigid-transform check: axis lengths and right angles may differ
/// by this fraction of the scale, which absorbs `f32` rounding in hand-built matrices.
const RIGID_TOLERANCE: f64 = 1e-3;

/// Uniform scales the kit supports: a conservative range in which the model matrix's inverse
/// (uploaded for normals), the mesh's world bounds and shading keep their `f32` precision. It is
/// not where `f32` overflows; the explicit inverse check enforces finiteness.
const SCALE_RANGE: std::ops::RangeInclusive<f32> = 1e-4..=1e4;

/// Furthest the kit supports a placement's origin from the world origin on any axis, in metres:
/// a conservative range, since `f32` world positions lose precision with distance.
const MAX_DISTANCE: f64 = 1e6;

/// A cooked model and where it stands in the world.
///
/// [`MeshPlacement::model`] names a model and draws it as its author made it, with the materials
/// and images in its own glTF file:
///
/// ```
/// use thrum_asset_gpu::MeshPlacement;
///
/// let crate_by_the_door = MeshPlacement::model("meshes/crate").at([2.0, 0.0, 1.0]).on_ground();
/// ```
///
/// [`MeshPlacement::new`] dresses a mesh in textures and factors the caller names instead. Place
/// either with the placement transform methods, which only turn, scale
/// uniformly and move. Finite inputs still have to pass the bounds and rigidity checks below, and
/// a turn that names no rotation is refused by name:
///
/// ```
/// use thrum_asset_gpu::{CookedMaterial, MeshPlacement};
///
/// let stone = MeshPlacement::new("meshes/rock", "textures/white")
///     .rotate_degrees([0.0, 0.0, 1.0], 90.0) // stand the mesh's +X axis upright
///     .yaw_degrees(30.0) // then turn it 30° clockwise seen from above
///     .scale(1.5)
///     .at([4.0, 0.0, -2.0])
///     .on_ground() // its lowest point rests at Y = 0
///     .material(CookedMaterial { base_colour: [0.4, 0.4, 0.36, 1.0], ..Default::default() });
/// ```
///
/// A transform written by hand must be rigid with one uniform positive scale (rotation, scale
/// and translation only), because normals, culling bounds and shadow bounds are transformed by
/// it. Its scale must lie within 0.0001–10000 and its origin within 1,000 km of the world
/// origin on each axis. [`crate::CookedAssets::new`] refuses any other transform with a
/// [`PlacementError`] naming the placement, the cause and the fix.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a choice of its own about one placement"
)]
#[derive(Clone, Debug)]
pub struct MeshPlacement {
    /// Manifest name of the mesh product: its source path under the cooked folder without the
    /// extension, such as `meshes/rock` for `assets/meshes/rock.gltf`.
    pub mesh: String,
    /// Manifest name of its base-colour texture, such as `textures/white` for
    /// `assets/textures/white.png`. Empty on a [`MeshPlacement::model`], which wears its own.
    pub texture: String,
    /// Optional manifest name for the linear RGB detail normal in this mesh's publication.
    /// Supported on rigid placements only; [`crate::CookedAssets::new`] refuses a `detail_normal`
    /// binding on a [`crate::FoliageBatch`] (even at zero relief strength), so remove the
    /// `detail_normal` binding from batch placements.
    pub detail_normal: Option<String>,
    /// World metres covered by one repeat of the detail normal. Ignored without a detail normal.
    pub detail_metres_per_repeat: f32,
    /// Relative strength of the detail normal. Zero keeps geometric shading.
    pub detail_relief_strength: f32,
    /// Material occlusion factor in 0–1, multiplying the occlusion texture: it attenuates
    /// ambient light alone, never direct sunlight or local lights. 1 leaves ambient light whole.
    pub occlusion: f32,
    /// Optional manifest name of a linear 2D occlusion texture, read from its red channel.
    pub occlusion_texture: Option<String>,
    /// Thin translucent transmission amount in 0–1 (0 selects the first closure).
    pub transmission: f32,
    /// Linear thin translucent transmission colour in 0–1, multiplying base colour on the far side.
    pub transmission_colour: [f32; 3],
    /// Column-major object-to-world transform: rotation, one uniform positive scale and
    /// translation, in metres.
    pub transform: [[f32; 4]; 4],
    /// Material factors applied with the cooked texture. On a [`MeshPlacement::model`] they
    /// multiply the factors of each of its own materials, and start at one.
    pub material: CookedMaterial,
    /// Raise or lower the mesh so that its lowest point, after rotation and scale, sits at the
    /// transform's height (the ground when that is zero) instead of its origin. It uses the
    /// cooked mesh's vertices, so it follows edits to the asset; a mesh of more than 65,536
    /// vertices uses its bounding box instead, which can leave a turned mesh slightly raised.
    pub rest_on_ground: bool,
    /// Whether this placement casts direct-light shadows.
    pub casts_shadows: bool,
    /// The model's own materials draw it, rather than `texture` and `material` alone.
    pub(crate) own_materials: bool,
    /// It only makes a model resident for [`crate::ModelInstances`], and stands nowhere itself.
    pub(crate) instanced: bool,
    pub(crate) foliage: Option<crate::FoliageBatch>,
    pub(crate) foliage_detail: Option<crate::FoliageDetailBand>,
    pub(crate) foliage_crossover_px: Option<f32>,
    pub(crate) foliage_dispersion: Option<f32>,
    /// The first turn that named no rotation, kept for [`crate::CookedAssets::new`] to refuse by
    /// name; the transform is left as it was before that turn.
    refused_turn: Option<([f32; 3], f32)>,
}

impl MeshPlacement {
    /// The model called `name` as its author made it, at the world origin, unrotated, at scale 1.
    ///
    /// `name` is the glTF file's path under the cooked folder without the extension, such as
    /// `meshes/crate` for `assets/meshes/crate.glb`. Every part of the model wears the material
    /// its file gives it: base colour, metalness, roughness, normal, occlusion and emission with
    /// their images, cut-out alpha and double-sided faces. No texture is named here.
    ///
    /// [`Self::material`], [`Self::occlusion`] and [`Self::transmission`] still apply, multiplying
    /// what the model says, so one model can stand in several tints. A detail normal, an occlusion
    /// texture and a [`crate::FoliageBatch`] belong to [`Self::new`];
    /// [`crate::CookedAssets::new`] refuses them on a model.
    pub fn model(name: impl Into<String>) -> Self {
        Self {
            own_materials: true,
            material: CookedMaterial {
                base_colour: [1.0; 4],
                roughness: 1.0,
                metalness: 1.0,
            },
            ..Self::new(name, "")
        }
    }

    /// The mesh and texture at the world origin, unrotated, at scale 1, with the default
    /// material.
    pub fn new(mesh: impl Into<String>, texture: impl Into<String>) -> Self {
        Self {
            mesh: mesh.into(),
            texture: texture.into(),
            detail_normal: None,
            detail_metres_per_repeat: 1.0,
            detail_relief_strength: 1.0,
            occlusion: 1.0,
            occlusion_texture: None,
            transmission: 0.0,
            transmission_colour: [1.0; 3],
            transform: glam::Mat4::IDENTITY.to_cols_array_2d(),
            material: CookedMaterial::default(),
            rest_on_ground: false,
            casts_shadows: true,
            own_materials: false,
            instanced: false,
            foliage: None,
            foliage_detail: None,
            foliage_crossover_px: None,
            foliage_dispersion: None,
            refused_turn: None,
        }
    }

    /// Bind a named linear 2D RGB detail normal with a full mip chain to the normal slot.
    /// If this product cannot be resolved and prepared, the entire publication is refused.
    /// Source RGB encodes tangent-space direction, with +Y along +V and +Z out of the surface.
    ///
    /// Supported on rigid placements only. [`crate::CookedAssets::new`] refuses any
    /// `detail_normal` binding on a [`crate::FoliageBatch`] (even when `detail_relief_strength`
    /// is zero); remove the `detail_normal` binding from the batch placement while keeping it on
    /// rigid placements.
    #[must_use]
    pub fn detail_normal(mut self, name: impl Into<String>) -> Self {
        self.detail_normal = Some(name.into());
        self
    }

    /// Author the scale and strength of the bound detail normal independently.
    ///
    /// The repeat must be positive with a finite reciprocal. Strength must be nonnegative and
    /// finite. The placement is checked when the cooked contribution is created.
    #[must_use]
    pub fn detail_relief(mut self, metres_per_repeat: f32, strength: f32) -> Self {
        self.detail_metres_per_repeat = metres_per_repeat;
        self.detail_relief_strength = strength;
        self
    }

    /// Scale ambient light reaching the surface by `factor` (0–1), such as the darkness of
    /// crevices and ground contacts. Unlike darkening the base colour, it leaves direct sunlight
    /// and local lights untouched, so a sunlit contact wears no painted dark ring. The
    /// placement is checked when the cooked contribution is created.
    #[must_use]
    pub fn occlusion(mut self, factor: f32) -> Self {
        self.occlusion = factor;
        self
    }

    /// Bind a named linear 2D occlusion texture with a full mip chain, such as an ordinary
    /// greyscale `*.linear.png` ambient occlusion map. Its red channel multiplies
    /// [`Self::occlusion`]; its other channels are ignored, so roughness and metalness keep
    /// their factors. If this product cannot be resolved and prepared, the entire publication
    /// is refused.
    #[must_use]
    pub fn occlusion_texture(mut self, name: impl Into<String>) -> Self {
        self.occlusion_texture = Some(name.into());
        self
    }

    /// Select the thin translucent closure with `amount` in 0–1 and linear `colour` in 0–1.
    /// Zero leaves the first metallic-roughness closure unchanged. Checked when the cooked
    /// contribution is created.
    #[must_use]
    pub fn transmission(mut self, amount: f32, colour: [f32; 3]) -> Self {
        self.transmission = amount;
        self.transmission_colour = colour;
        self
    }

    pub(crate) fn shades_detail(&self) -> bool {
        self.detail_normal.is_some() && self.detail_relief_strength > 0.0
    }

    /// Put the mesh's origin at `position`, in metres. Rotation and scale are kept.
    #[must_use]
    pub fn at(mut self, position: [f32; 3]) -> Self {
        self.transform[3][..3].copy_from_slice(&position);
        self
    }

    /// Turn the mesh about the world's vertical axis by `degrees`, clockwise seen from above
    /// like the Sun's azimuth: 90 turns its north (-Z) side to face east (+X).
    #[must_use]
    pub fn yaw_degrees(self, degrees: f32) -> Self {
        self.rotate_degrees([0.0, 1.0, 0.0], -degrees)
    }

    /// Turn the mesh about a world `axis` through its origin by `degrees`, counterclockwise
    /// looking down the axis toward the origin (the right-hand rule). Turns apply in call order.
    ///
    /// Any finite, nonzero axis names its turn, however long or short; the turned transform is
    /// then checked like any other. A zero or non-finite axis, or a
    /// non-finite angle (for example one computed from a bad input), names no turn: the
    /// placement keeps its transform and [`crate::CookedAssets::new`] refuses it with a
    /// [`PlacementError`] naming the turn.
    #[must_use]
    pub fn rotate_degrees(mut self, axis: [f32; 3], degrees: f32) -> Self {
        if self.refused_turn.is_some() {
            return self;
        }
        // In f64, where the squared length of any finite f32 axis neither overflows nor
        // underflows to zero, so any finite nonzero axis names its direction.
        let wide_axis = axis.map(f64::from);
        let length = dot(wide_axis, wide_axis).sqrt();
        if !(above(length, 0.0) && length.is_finite() && degrees.is_finite()) {
            self.refused_turn = Some((axis, degrees));
            return self;
        }
        let unit = wide_axis.map(|value| value / length);
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        // Rodrigues' rotation of each linear column: v cos + (u × v) sin + u (u · v)(1 - cos).
        for column in &mut self.transform[..3] {
            let v = [column[0], column[1], column[2]].map(f64::from);
            let across = cross(unit, v);
            let along = dot(unit, v) * (1.0 - cos);
            for row in 0..3 {
                column[row] = narrow(v[row] * cos + across[row] * sin + unit[row] * along);
            }
        }
        self
    }

    /// Multiply the mesh's size by `factor`, about its origin. Scale is uniform: to stretch one
    /// axis, reshape the mesh in its source file.
    #[must_use]
    pub fn scale(mut self, factor: f32) -> Self {
        for column in &mut self.transform[..3] {
            for value in &mut column[..3] {
                *value *= factor;
            }
        }
        self
    }

    /// Rest the mesh's lowest point at the placement's height; see [`Self::rest_on_ground`].
    #[must_use]
    pub fn on_ground(mut self) -> Self {
        self.rest_on_ground = true;
        self
    }

    /// Set the material factors.
    #[must_use]
    pub fn material(mut self, material: CookedMaterial) -> Self {
        self.material = material;
        self
    }

    /// Draw the mesh as a foliage batch. The roots supply the transforms instead of this
    /// placement's transform. The paired mask is leased automatically by cooked residency.
    ///
    /// Foliage batches do not support [`Self::detail_normal`] (even at zero relief strength);
    /// [`crate::CookedAssets::new`] refuses a batch placement with a `detail_normal` binding, so
    /// remove the `detail_normal` binding from the batch placement.
    #[must_use]
    pub fn foliage(mut self, batch: crate::FoliageBatch) -> Self {
        self.foliage = Some(batch);
        self
    }

    /// Restrict this foliage placement to a projected-size detail band with hysteresis.
    #[must_use]
    pub fn foliage_detail(mut self, band: crate::FoliageDetailBand) -> Self {
        self.foliage_detail = Some(band);
        self
    }

    /// Width in projected pixels of the dissolve between this banded placement and the next
    /// coarser geometry band of the same plants, centred on this band's `min_proj_px`. The
    /// default is [`crate::DEFAULT_CROSSOVER_FRACTION`] of that size. A crossover into a crown
    /// impostor follows the impostor's `transition_band_px` instead. Co-tier placements over the
    /// same plants use the widest width any of them names. A negative or non-finite width is
    /// refused when the cooked contribution is created.
    #[must_use]
    pub fn foliage_crossover_px(mut self, width_px: f32) -> Self {
        self.foliage_crossover_px = Some(width_px);
        self
    }

    /// Spread of this placement's outer cutoff between plants, as a fraction of its band's
    /// `min_proj_px`, when no coarser tier draws the same plants: each plant ID moves its cutoff
    /// by a fixed amount within `±fraction`, so an even stand thins one plant at a time rather
    /// than along a ring. The default is [`crate::DEFAULT_DISPERSION`]; 0 gives every plant the
    /// same cutoff. A fraction outside `[0, 1)` is refused when the cooked contribution is
    /// created.
    #[must_use]
    pub fn foliage_dispersion(mut self, fraction: f32) -> Self {
        self.foliage_dispersion = Some(fraction);
        self
    }

    /// Refuse a transform that is not rigid with one uniform positive scale.
    pub(crate) fn check(&self, index: usize) -> Result<(), PlacementError> {
        let refuse = |fault| {
            Err(PlacementError {
                index,
                mesh: self.mesh.clone(),
                fault,
            })
        };
        if self.own_materials
            && (self.detail_normal.is_some()
                || self.occlusion_texture.is_some()
                || self.foliage.is_some()
                || !self.texture.is_empty())
        {
            return refuse(PlacementFault::ModelTextures);
        }
        if let Some(texture) = &self.detail_normal {
            if let Some(batch) = &self.foliage {
                return refuse(PlacementFault::FoliageDetailNormal {
                    cutout: batch.cutout,
                    texture: texture.clone(),
                });
            }
            let repeat = self.detail_metres_per_repeat;
            let strength = self.detail_relief_strength;
            if !repeat.is_finite() || !(1.0 / repeat).is_finite() || repeat <= 0.0 {
                return refuse(PlacementFault::DetailRepeat(repeat));
            }
            if !strength.is_finite() || strength < 0.0 {
                return refuse(PlacementFault::DetailStrength(strength));
            }
        }
        if !(0.0..=1.0).contains(&self.occlusion) {
            return refuse(PlacementFault::Occlusion(self.occlusion));
        }
        if !(0.0..=1.0).contains(&self.transmission) {
            return refuse(PlacementFault::Transmission(self.transmission));
        }
        if !self
            .transmission_colour
            .iter()
            .all(|channel| (0.0..=1.0).contains(channel))
        {
            return refuse(PlacementFault::TransmissionColour(self.transmission_colour));
        }
        if let Some(width) = self.foliage_crossover_px
            && !(width.is_finite() && width >= 0.0)
        {
            return refuse(PlacementFault::FoliageCrossover(width));
        }
        if let Some(fraction) = self.foliage_dispersion
            && !(fraction.is_finite() && (0.0..1.0).contains(&fraction))
        {
            return refuse(PlacementFault::FoliageDispersion(fraction));
        }
        if let Some((axis, degrees)) = self.refused_turn {
            return refuse(PlacementFault::NoTurn(axis, degrees));
        }
        let matrix = glam::Mat4::from_cols_array_2d(&self.transform);
        if !matrix.is_finite() {
            return refuse(PlacementFault::NotFinite);
        }
        if matrix.row(3) != glam::Vec4::W {
            return refuse(PlacementFault::Projective);
        }
        // Every product and sum of finite `f32` values is finite in `f64`, so these lengths, dot
        // products and the determinant cannot overflow into infinity or NaN and slip past a
        // comparison. Each test below states what is accepted, so a NaN would be refused.
        let axes = [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(|axis| wide(axis.truncate()));
        let lengths = axes.map(|axis| dot(axis, axis).sqrt());
        let largest = lengths.into_iter().fold(0.0_f64, f64::max);
        let smallest = lengths.into_iter().fold(f64::INFINITY, f64::min);
        let scales = lengths.map(reported);
        if !above(smallest, f64::from(f32::EPSILON)) {
            return refuse(PlacementFault::Flattened(scales));
        }
        if !at_most(largest - smallest, RIGID_TOLERANCE * largest) {
            return refuse(PlacementFault::Stretched(scales));
        }
        let skew = [(0, 1), (0, 2), (1, 2)]
            .into_iter()
            .map(|(a, b)| dot(axes[a], axes[b]).abs())
            .fold(0.0_f64, f64::max);
        if !at_most(skew, RIGID_TOLERANCE * largest * largest) {
            return refuse(PlacementFault::Sheared);
        }
        if !above(dot(cross(axes[0], axes[1]), axes[2]), 0.0) {
            return refuse(PlacementFault::Mirrored);
        }
        // Compared at the precision the scale was written in, so `.scale(1e-4)` is accepted.
        if !SCALE_RANGE.contains(&reported(largest)) {
            return refuse(PlacementFault::ScaleOutOfRange(reported(largest)));
        }
        let origin = matrix.w_axis.truncate();
        if !wide(origin).iter().all(|value| value.abs() <= MAX_DISTANCE) {
            return refuse(PlacementFault::TooFar(origin.to_array()));
        }
        // Within those bounds the inverse is finite; this guards the derived transform itself.
        if !matrix.inverse().is_finite() {
            return refuse(PlacementFault::NotInvertible);
        }
        Ok(())
    }
}

/// A mesh placement cooked meshes cannot draw. Its message names the placement,
/// the cause and the fix.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacementError {
    /// Ordinal in the supplied placement list.
    pub index: usize,
    /// Manifest name of the placed mesh.
    pub mesh: String,
    /// Typed reason the transform was refused.
    pub fault: PlacementFault,
}

/// Correction required before a cooked mesh can be placed.
#[derive(Clone, Debug, PartialEq)]
pub enum PlacementFault {
    /// Name the mesh and its textures with [`MeshPlacement::new`], or let
    /// [`MeshPlacement::model`] draw the model's own materials with no texture named.
    ModelTextures,
    /// Supply disjoint, ordered levels and select the direct indexed path.
    InvalidLevels,
    /// Remove the `detail_normal` binding from this `FoliageBatch` placement (detail normals are
    /// supported on rigid placements only).
    FoliageDetailNormal {
        /// Whether the foliage batch draws as cutout (`true`) or solid (`false`).
        cutout: bool,
        /// Manifest name of the unsupported detail normal texture.
        texture: String,
    },
    /// Supply positive, finite metres per repeat with a finite reciprocal.
    DetailRepeat(f32),
    /// Supply finite, nonnegative relief strength.
    DetailStrength(f32),
    /// Supply a finite material occlusion factor within 0–1.
    Occlusion(f32),
    /// Supply a finite thin translucent transmission amount within 0–1.
    Transmission(f32),
    /// Supply finite thin translucent transmission colour channels within 0–1.
    TransmissionColour([f32; 3]),
    /// Supply a finite nonzero rotation axis and finite angle.
    NoTurn([f32; 3], f32),
    /// Supply finite transform elements.
    NotFinite,
    /// Supply an affine transform.
    Projective,
    /// Supply nonzero axis lengths.
    Flattened([f32; 3]),
    /// Use one uniform scale on all axes.
    Stretched([f32; 3]),
    /// Use orthogonal rotation axes.
    Sheared,
    /// Use a positive scale and orientation.
    Mirrored,
    /// Resize the source mesh or use a scale within the supported range.
    ScaleOutOfRange(f32),
    /// Move the placement inside the supported world extent.
    TooFar([f32; 3]),
    /// Name a mask, at least one valid rooted plant, and a finite wind of at most 12 m/s.
    InvalidFoliage,
    /// Supply an invertible rigid transform.
    NotInvertible,
    /// Supply a finite, positive foliage detail scale.
    FoliageDetailScale(f32),
    /// Supply a finite, nonnegative crossover width, or an impostor transition band whose low
    /// edge is finite, nonnegative and at most its high edge.
    FoliageCrossover(f32),
    /// Supply a dispersion fraction within `[0, 1)`.
    FoliageDispersion(f32),
    /// Give every banded geometry placement of this plant ID the same crown height and pivot.
    CrownReference(u64),
}

/// `value > limit`, false for NaN: the check accepts only what it can order.
fn above(value: f64, limit: f64) -> bool {
    value.partial_cmp(&limit) == Some(std::cmp::Ordering::Greater)
}

/// `value <= limit`, false for NaN.
fn at_most(value: f64, limit: f64) -> bool {
    value
        .partial_cmp(&limit)
        .is_some_and(std::cmp::Ordering::is_le)
}

fn wide(v: glam::Vec3) -> [f64; 3] {
    v.to_array().map(f64::from)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A transform value computed in f64, stored at the transform's own precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the cast stores at the transform's f32 precision; a component turned beyond f32's \
              range becomes infinite, and the checked placement refuses it as not finite"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// A length for a message, at the precision the transform was written in.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the lengths of finite f32 axes are reported back in f32, the transform's own precision"
)]
fn reported(length: f64) -> f32 {
    length as f32
}

impl fmt::Display for PlacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { index, mesh, fault } = self;
        write!(f, "mesh placement {index} ({mesh:?}) ")?;
        match fault {
            PlacementFault::ModelTextures => {
                return f.write_str(
                    "is a model that wears its own materials, and also names a texture, a detail \
                     normal, an occlusion texture or a foliage batch; remove that binding, or \
                     place the mesh with MeshPlacement::new",
                );
            }
            PlacementFault::InvalidLevels => {
                f.write_str("has invalid or overlapping direct mesh levels")
            }
            PlacementFault::FoliageDetailNormal { cutout, texture } => {
                let mode = if *cutout { "cutout" } else { "solid" };
                return write!(
                    f,
                    "binds detail_normal {texture:?} on a {mode} FoliageBatch, which does not \
                     support detail normals; remove the detail_normal binding from this batch \
                     placement"
                );
            }
            PlacementFault::DetailRepeat(value) => {
                return write!(
                    f,
                    "has detail repeat {value} m; supply positive, finite metres per repeat with a finite reciprocal"
                );
            }
            PlacementFault::DetailStrength(value) => {
                return write!(
                    f,
                    "has detail relief strength {value}; supply a finite, nonnegative strength"
                );
            }
            PlacementFault::Occlusion(value) => {
                return write!(
                    f,
                    "has material occlusion {value}; supply a finite factor within 0–1"
                );
            }
            PlacementFault::Transmission(value) => {
                return write!(
                    f,
                    "has transmission amount {value}; supply a finite amount within 0–1"
                );
            }
            PlacementFault::TransmissionColour(value) => {
                return write!(
                    f,
                    "has transmission colour {value:?}; supply finite channels within 0–1"
                );
            }
            PlacementFault::NoTurn(axis, degrees) => {
                return write!(
                    f,
                    "turns {degrees}° about the axis {axis:?}, which names no rotation; give \
                     rotate_degrees a nonzero, finite axis and a finite angle (yaw_degrees a \
                     finite angle)"
                );
            }
            PlacementFault::NotFinite => f.write_str("has a NaN or infinite transform value"),
            PlacementFault::Projective => {
                f.write_str("has a bottom transform row other than 0, 0, 0, 1")
            }
            PlacementFault::Flattened([x, y, z]) => {
                write!(f, "scales its axes to zero ({x}, {y}, {z})")
            }
            PlacementFault::Stretched([x, y, z]) => {
                write!(f, "scales its axes unevenly (X {x}, Y {y}, Z {z})")
            }
            PlacementFault::Sheared => f.write_str("shears: its axes are not at right angles"),
            PlacementFault::Mirrored => f.write_str("mirrors the mesh (a negative scale)"),
            PlacementFault::ScaleOutOfRange(scale) => {
                return write!(
                    f,
                    "scales the mesh by {scale}, outside the supported {}–{}; resize the mesh \
                     in its source file so that its scale stays in that range",
                    SCALE_RANGE.start(),
                    SCALE_RANGE.end()
                );
            }
            PlacementFault::TooFar([x, y, z]) => {
                return write!(
                    f,
                    "places its origin at ({x}, {y}, {z}), more than {MAX_DISTANCE} m from the \
                     world origin on an axis, beyond the supported range; move the scene nearer \
                     the origin, where positions keep their precision"
                );
            }
            PlacementFault::InvalidFoliage => {
                f.write_str("needs a wind mask, valid roots and wind of at most 12 m/s")
            }
            PlacementFault::NotInvertible => {
                f.write_str("has a transform with no representable inverse")
            }
            PlacementFault::FoliageDetailScale(scale) => {
                return write!(
                    f,
                    "is drawn with foliage detail scale {scale}; supply a finite, positive scale"
                );
            }
            PlacementFault::FoliageCrossover(value) => {
                return write!(
                    f,
                    "has foliage crossover {value} px; supply a finite, nonnegative width, and an \
                     impostor transition band whose low edge is finite, nonnegative and at most \
                     its high edge"
                );
            }
            PlacementFault::FoliageDispersion(value) => {
                return write!(
                    f,
                    "has foliage dispersion {value}; supply a fraction within [0, 1)"
                );
            }
            PlacementFault::CrownReference(id) => {
                return write!(
                    f,
                    "bands plant {id} with a crown height or pivot another banded placement of \
                     the same plant does not share; give every detail band of one plant the same \
                     crown reference"
                );
            }
        }?;
        f.write_str(
            "; cooked meshes need a rigid transform with one uniform positive scale, because \
             normals and bounds are transformed by it. Build it with MeshPlacement::new(..)\
             .rotate_degrees/.yaw_degrees/.scale/.at, and reshape or mirror the mesh in its \
             source file instead",
        )
    }
}

impl std::error::Error for PlacementError {}

/// The placement's model matrix, lifted or lowered onto the ground when it asks to rest there.
/// `rest_points` are the mesh's own vertices, or its bounding-box corners for a large mesh.
pub(crate) fn placed_model(placement: &MeshPlacement, rest_points: &[glam::Vec3]) -> glam::Mat4 {
    let mut model = glam::Mat4::from_cols_array_2d(&placement.transform);
    if placement.rest_on_ground {
        let lowest = rest_points
            .iter()
            .map(|&point| model.transform_point3(point).y)
            .fold(f32::INFINITY, f32::min);
        if lowest.is_finite() {
            model.w_axis.y += model.w_axis.y - lowest;
        }
    }
    model
}

#[cfg(test)]
mod tests;
