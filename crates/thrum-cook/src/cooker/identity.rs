//! The cooker identity in each action key and the version of each product's recipe.

use std::path::PathBuf;

use thrum_asset::{ContentHash, ProductKind, Profile, layout::CONTAINER_FORMAT};

use crate::{mesh, texture::Quality};

#[derive(Clone, Copy)]
struct KindVersions {
    mesh: u32,
    texture: u32,
    volume: u32,
    sprite_sheet: u32,
    font: u32,
    sound: u32,
    music: u32,
    skeleton: u32,
    skin: u32,
    animation_clip: u32,
    locomotion_set: u32,
}

impl KindVersions {
    fn get(self, kind: ProductKind) -> u32 {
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
    // Advance the kind's recipe version and append its golden hash together.
    versions: KindVersions {
        mesh: 1,
        texture: 1,
        volume: 1,
        sprite_sheet: 1,
        font: 1,
        sound: 1,
        music: 1,
        skeleton: 1,
        skin: 1,
        animation_clip: 1,
        locomotion_set: 1,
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
        hasher.update(&self.versions.get(kind).to_le_bytes());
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

#[cfg(test)]
mod tests;
