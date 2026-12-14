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
