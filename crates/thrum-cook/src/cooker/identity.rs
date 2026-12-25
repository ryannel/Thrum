//! The cooker identity in each action key and the version of each product's recipe.

use std::path::PathBuf;

use thrum_asset::{ContentHash, ProductKind, Profile, layout::CONTAINER_FORMAT};

use crate::{face, mesh, texture::Quality};

#[derive(Clone, Copy)]
struct KindVersions {
    mesh: &'static str,
    texture: &'static str,
    volume: &'static str,
    sprite_sheet: &'static str,
    font: &'static str,
    sound: &'static str,
    music: &'static str,
    skeleton: &'static str,
    skin: &'static str,
    animation_clip: &'static str,
    locomotion_set: &'static str,
    ragdoll_rig: &'static str,
    /// Covers all three products of a head source.
    face_rig: &'static str,
}

impl KindVersions {
    fn get(self, kind: ProductKind) -> &'static str {
        match kind {
            ProductKind::Mesh => self.mesh,
            ProductKind::Texture => self.texture,
            ProductKind::Volume => self.volume,
            ProductKind::SpriteSheet => self.sprite_sheet,
            ProductKind::Font => self.font,
            ProductKind::Sound => self.sound,
            ProductKind::Music => self.music,
            ProductKind::Skeleton => self.skeleton,
            ProductKind::Skin => self.skin,
            ProductKind::AnimationClip => self.animation_clip,
            ProductKind::LocomotionSet => self.locomotion_set,
            ProductKind::RagdollRig => self.ragdoll_rig,
            ProductKind::FaceRig => self.face_rig,
            // Cooked only with the rig it is part of, whose version and its own are in the key.
            ProductKind::ClothRig => "cloth-by-rig",
            // No source action. The tile identity already includes the builder version.
            ProductKind::NavTile => "nav-tile-by-identity",
        }
    }
}

struct CookerIdentity<'a> {
    libraries: &'a str,
    container_format: u32,
    versions: KindVersions,
}

const COOKER_IDENTITY: CookerIdentity<'static> = CookerIdentity {
    libraries: env!("THRUM_COOK_LIBRARIES"),
    container_format: CONTAINER_FORMAT,
    // Each recipe version is the BLAKE3 digest of its ordered golden hashes in hex.
    versions: KindVersions {
        mesh: "66ab97eb7f29b48ed2e5b25e9469f7dee3962948540f514c04a0181af5486ca2",
        texture: "227a403b0f28b94bcac17676af7a170e4b4362dc7d5c497c7b5b01e963bb7f6b",
        volume: "573cd485bf5de0f145293b46defd7abf20a171304614eaf7e724737a737894ad",
        sprite_sheet: "78c45321fbcf37bad3661039ced5c9ce3c55a2ff7d4a8078f03c051624cd08de",
        font: "be6170c90b217af76685ee8c2576a5152acbf13494ca19d2a3301cffaf855a08",
        sound: "98b181acc44f3976b6bbf501206021f91dffd22a7fb5114d50d88a11f35c96d8",
        music: "7021c16cc0b460f9cc88c487f22a7d27caca8e2593687e9fc7ebe30f981a87e7",
        skeleton: "36e9edc42f0b2b8c9911136e77f59c4721e864aecf2e8d734441ebd958f9347b",
        skin: "5559ba16f4c9fa0c56aa1535c7610748f755ad27a9df57f2f92065908c092e00",
        animation_clip: "7368b27f5eb8155b9556357b321c72e6e874b23068410895e0b2eb6e49f08a91",
        locomotion_set: "3c1dfd5965824c8f7e09c7dbe358b82cd371210c8f2b878a1dc85730d39f917e",
        ragdoll_rig: "1a2b708ee0da7b69baba7749a1ce53193c5d87f4a239fd096b2b4a11510dd484",
        face_rig: "5d657d8294b6ac8464460fda86aba70158d41d2871393726c92eb958ac6d2757",
    },
};

impl CookerIdentity<'_> {
    fn key(
        &self,
        kind: ProductKind,
        profile: Profile,
        quality: Quality,
        linear: bool,
        inputs: &[(PathBuf, ContentHash)],
    ) -> ContentHash {
        let mut hasher = blake3::Hasher::new();
        // A separate domain deliberately misses every action written by the old cooker.
        hasher.update(b"thrum-cook action v2\0");
        hasher.update(self.libraries.as_bytes());
        hasher.update(b"\0");
        hasher.update(&self.container_format.to_le_bytes());
        hasher.update(self.versions.get(kind).as_bytes());
        // A head's skeleton and skin come from its importer, not the `.thanim` one.
        if inputs
            .first()
            .is_some_and(|(path, _)| face::is_source(path))
        {
            hasher.update(self.versions.face_rig.as_bytes());
        }
        if kind == ProductKind::Mesh {
            hasher.update(&(mesh::MESHLET_VERTICES as u64).to_le_bytes());
            hasher.update(&(mesh::MESHLET_TRIANGLES as u64).to_le_bytes());
            hasher.update(&mesh::CONE_WEIGHT.to_bits().to_le_bytes());
        }
        hasher.update(&[
            kind.code(),
            profile.code(),
            u8::from(quality == Quality::Final),
            u8::from(linear),
        ]);
        for (path, hash) in inputs {
            let text = path.to_string_lossy();
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
            hasher.update(hash.as_bytes());
        }
        ContentHash::from_bytes(*hasher.finalize().as_bytes())
    }
}

pub(super) fn action_key(
    kind: ProductKind,
    profile: Profile,
    quality: Quality,
    linear: bool,
    inputs: &[(PathBuf, ContentHash)],
) -> ContentHash {
    COOKER_IDENTITY.key(kind, profile, quality, linear, inputs)
}

pub(super) fn action_key_sdk_sheet_group(
    profile: Profile,
    quality: Quality,
    group_name: &str,
    inputs: &[(PathBuf, ContentHash)],
) -> ContentHash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"thrum-cook sdk sheet group v1\0");
    hasher.update(COOKER_IDENTITY.libraries.as_bytes());
    hasher.update(b"\0");
    hasher.update(&COOKER_IDENTITY.container_format.to_le_bytes());
    hasher.update(
        COOKER_IDENTITY
            .versions
            .get(ProductKind::SpriteSheet)
            .as_bytes(),
    );
    hasher.update(&[
        ProductKind::SpriteSheet.code(),
        profile.code(),
        u8::from(quality == Quality::Final),
    ]);
    hasher.update(&(group_name.len() as u64).to_le_bytes());
    hasher.update(group_name.as_bytes());
    for (path, hash) in inputs {
        let text = path.to_string_lossy();
        hasher.update(&(text.len() as u64).to_le_bytes());
        hasher.update(text.as_bytes());
        hasher.update(hash.as_bytes());
    }
    ContentHash::from_bytes(*hasher.finalize().as_bytes())
}

/// Recipe version hash for a cooked product kind, from the cooker's action identity.
pub(crate) fn recipe_version(kind: ProductKind) -> &'static str {
    COOKER_IDENTITY.versions.get(kind)
}

/// Cooked container binary format version.
pub(crate) const fn container_format() -> u32 {
    COOKER_IDENTITY.container_format
}

/// Locked cooker library versions baked into action keys.
pub(crate) const fn libraries() -> &'static str {
    COOKER_IDENTITY.libraries
}

#[cfg(test)]
mod tests;
