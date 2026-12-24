/// Product family; one logical asset has exactly one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProductKind {
    /// Meshlet mesh container.
    Mesh,
    /// Two-dimensional KTX2 texture with a full mip chain.
    Texture,
    /// Three-dimensional KTX2 texture, such as baked cloud density.
    Volume,
    /// Packed sprite frames and their array texture.
    SpriteSheet,
    /// Font metrics and the pixel sheet for each cooked scale.
    Font,
    /// Interleaved 48 kHz PCM for sound effects.
    Sound,
    /// Compressed 48 kHz music.
    Music,
    /// Ordered skeletal bind hierarchy.
    Skeleton,
    /// Bind geometry with normalized joint influences.
    Skin,
    /// Local skeletal animation.
    AnimationClip,
    /// One skeleton's gaits, turns, contacts, legs and bending joints.
    LocomotionSet,
    /// One navigation tile in its stored form, named by the tile's identity.
    /// It has no source file: a game's cook step writes it from an assembled level.
    NavTile,
    /// One skeleton's ragdoll shapes, masses, limited joints and non-colliding pairs.
    RagdollRig,
    /// One head's joint names, named shape weights, correctives and clip channels.
    FaceRig,
    /// One part of a skin that swings as cloth: its nets, limbs and shapes.
    ClothRig,
}

impl ProductKind {
    /// Manifest code.
    pub fn code(self) -> u8 {
        match self {
            Self::Mesh => 1,
            Self::Texture => 2,
            Self::Volume => 3,
            Self::SpriteSheet => 4,
            Self::Font => 5,
            Self::Sound => 6,
            Self::Music => 7,
            Self::Skeleton => 8,
            Self::Skin => 9,
            Self::AnimationClip => 10,
            Self::LocomotionSet => 11,
            Self::NavTile => 12,
            Self::RagdollRig => 13,
            Self::FaceRig => 14,
            Self::ClothRig => 15,
        }
    }

    /// Decode a manifest code.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Mesh),
            2 => Some(Self::Texture),
            3 => Some(Self::Volume),
            4 => Some(Self::SpriteSheet),
            5 => Some(Self::Font),
            6 => Some(Self::Sound),
            7 => Some(Self::Music),
            8 => Some(Self::Skeleton),
            9 => Some(Self::Skin),
            10 => Some(Self::AnimationClip),
            11 => Some(Self::LocomotionSet),
            12 => Some(Self::NavTile),
            13 => Some(Self::RagdollRig),
            14 => Some(Self::FaceRig),
            15 => Some(Self::ClothRig),
            _ => None,
        }
    }
}

/// Target profile a product was cooked for. The running device picks its preferred profile from
/// its capability record and falls back to [`Profile::Portable`], which every device can load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Profile {
    /// Uncompressed RGBA8/R8 textures and volumes; meshes are profile-independent and use this.
    Portable,
    /// BC7 textures and BC4 sliced-3D volumes (desktop GPUs and Apple Silicon Macs).
    DesktopBc,
    /// ASTC 4×4 textures with R8 volumes (Apple GPUs and Android tile GPUs).
    AppleAstc,
}

impl Profile {
    /// Every profile, in code order.
    pub const ALL: [Self; 3] = [Self::Portable, Self::DesktopBc, Self::AppleAstc];

    /// Manifest code.
    pub fn code(self) -> u8 {
        match self {
            Self::Portable => 0,
            Self::DesktopBc => 1,
            Self::AppleAstc => 2,
        }
    }

    /// Decode a manifest code.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.code() == code)
    }

    /// Stable lower-case name used on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Portable => "portable",
            Self::DesktopBc => "desktop-bc",
            Self::AppleAstc => "apple-astc",
        }
    }

    /// Parse [`Profile::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.name() == name)
    }
}

/// Product preferences from enabled device compression capabilities, portable last.
/// ASTC applies to 2D textures; compressed volumes require both BC and sliced-3D BC.
/// Mesh bytes are profile independent.
pub fn preferred_profiles(
    kind: ProductKind,
    astc: bool,
    bc: bool,
    sliced_bc: bool,
) -> Vec<Profile> {
    let mut order = Vec::new();
    let colour_texture = matches!(kind, ProductKind::Texture | ProductKind::SpriteSheet);
    if colour_texture && astc {
        order.push(Profile::AppleAstc);
    }
    if bc && (colour_texture || kind == ProductKind::Volume && sliced_bc) {
        order.push(Profile::DesktopBc);
    }
    order.push(Profile::Portable);
    order
}

/// The ordered profiles one device generation samples, chosen once from its enabled features and
/// the caller's explicit preference. A download client and the GPU loader take the same choice,
/// so the bytes fetched for a logical name are the bytes the loader binds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileChoice {
    generation: u64,
    textures: Vec<Profile>,
    volumes: Vec<Profile>,
}

impl ProfileChoice {
    /// Choose for device `generation` with these enabled compression families. Without a
    /// preference textures take ASTC, then BC, then Portable, omitting disabled formats. An
    /// explicit preference keeps its supported profiles in its own order, once each, and always
    /// ends with Portable. Volumes keep their existing rule.
    pub fn new(
        generation: u64,
        astc: bool,
        bc: bool,
        sliced_bc: bool,
        preference: Option<&[Profile]>,
    ) -> Self {
        let supported = preferred_profiles(ProductKind::Texture, astc, bc, sliced_bc);
        let textures = preference.map_or_else(
            || supported.clone(),
            |preferred| {
                let mut order = Vec::with_capacity(supported.len());
                for profile in preferred.iter().chain([&Profile::Portable]) {
                    if supported.contains(profile) && !order.contains(profile) {
                        order.push(*profile);
                    }
                }
                order
            },
        );
        Self {
            generation,
            textures,
            volumes: preferred_profiles(ProductKind::Volume, astc, bc, sliced_bc),
        }
    }

    /// Device generation the choice belongs to.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Ordered profiles for 2D colour, detail, sprite-sheet and font products.
    pub fn textures(&self) -> &[Profile] {
        &self.textures
    }

    /// Ordered profiles for volume products.
    pub fn volumes(&self) -> &[Profile] {
        &self.volumes
    }

    /// Ordered profiles to resolve a product of `kind` with. Profile-independent kinds, such as
    /// meshes, use [`Profile::Portable`] alone.
    pub fn profiles(&self, kind: ProductKind) -> &[Profile] {
        match kind {
            ProductKind::Texture | ProductKind::SpriteSheet | ProductKind::Font => &self.textures,
            ProductKind::Volume => &self.volumes,
            _ => &[Profile::Portable],
        }
    }
}
