//! What a set of cooked content tells the Sun's maps about its casters.

use std::collections::HashMap;

use thrum_render::contribution::{CasterChanges, ShadowBounds};

use super::Bound;

/// Where a rigid caster stands: its matrix and its box, to the bit.
type Stand = ([[u32; 4]; 4], [[u32; 3]; 2]);

/// A rigid caster: its box and its geometry.
type Rigid = (ShadowBounds, [wgpu::Buffer; 2]);

impl Bound {
    /// Every caster that does not stand as the last submitted frame drew it. Rigid content of a
    /// set never moves.
    pub(crate) fn caster_changes(&self, changes: &mut CasterChanges) {
        for skin in &self.skins {
            skin.caster_changes(changes);
        }
        if let Some(copies) = &self.instances {
            copies.caster_changes(changes);
        }
        for batch in &self.foliage {
            batch.caster_changes(changes);
        }
        for batch in &self.impostors {
            batch.caster_changes(changes);
        }
    }

    /// The same for the frame that takes over from `before`.
    pub(crate) fn published_casters(&self, before: Option<&Self>, changes: &mut CasterChanges) {
        let mut stood: HashMap<Stand, Vec<Rigid>> = HashMap::new();
        for (at, caster) in before.into_iter().flat_map(Self::rigid_casters) {
            stood.entry(at).or_default().push(caster);
        }
        for (at, caster) in self.rigid_casters() {
            let same = stood.get_mut(&at).and_then(|there| {
                let at = there.iter().position(|(_, mesh)| *mesh == caster.1)?;
                Some(there.swap_remove(at))
            });
            if same.is_none() {
                changes.replaced(caster.0);
            }
        }
        for bounds in stood
            .into_values()
            .flatten()
            .map(|(bounds, _)| bounds)
            .chain(before.into_iter().flat_map(Self::live_casters))
            .chain(self.live_casters())
        {
            changes.replaced(bounds);
        }
    }

    fn rigid_casters(&self) -> impl Iterator<Item = (Stand, Rigid)> {
        self.meshes
            .iter()
            .filter(|mesh| mesh.view.auxiliary)
            .filter_map(|mesh| {
                let model = mesh
                    .model
                    .to_cols_array_2d()
                    .map(|axis| axis.map(f32::to_bits));
                let bounds = mesh.caster_bounds?;
                let corners = bounds.corners().map(|corner| corner.map(f32::to_bits));
                let geometry = [mesh.vertex[0].clone(), mesh.indices.clone()];
                Some(((model, corners), (bounds, geometry)))
            })
    }

    fn live_casters(&self) -> impl Iterator<Item = ShadowBounds> {
        let skins = self.skins.iter().filter_map(|skin| skin.caster.get());
        let copies = self
            .instances
            .iter()
            .filter_map(|copies| copies.shadow_bounds());
        let plants = self
            .foliage
            .iter()
            .filter_map(super::foliage::Batch::caster_bounds);
        let crowns = self
            .impostors
            .iter()
            .filter_map(super::foliage::impostor::BoundImpostorBatch::caster_bounds);
        skins.chain(copies).chain(plants).chain(crowns)
    }
}
