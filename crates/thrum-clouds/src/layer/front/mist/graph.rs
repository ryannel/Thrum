use super::super::graph::{access, compute};
use super::{MEDIUM, Mist, SUN};
use thrum_render::{
    contribution::{EffectAccess, EffectGraph, ViewVolumeResources},
    graph::{AccessKind as A, ResourceDescriptor as D, ResourceScope as S},
};

impl Mist {
    pub(in super::super) fn declare(
        &self,
        graph: &mut EffectGraph,
        epoch: u64,
        cloud: EffectAccess,
        projection: EffectAccess,
    ) {
        let surface = graph.resources.len();
        graph.resources.push((
            D::of_texture(&self.field.surface),
            S::Imported { initialized: true },
        ));
        let mut own = |desc, initialized| {
            let index = graph.resources.len();
            graph.resources.push((
                desc,
                S::Persistent {
                    owner: index as u64,
                    epoch,
                    initialized,
                },
            ));
            index
        };
        let band = own(crate::shade::graph::volume_texture(&self.band), false);
        let coefficients = own(D::of_texture(&self.target.coefficients), false);
        let describe = |b: &wgpu::Buffer| D::Buffer {
            bytes: b.size(),
            usage: b.usage(),
        };
        let ambient = own(describe(&self.ambient), true);
        let mut input = |b: &wgpu::Buffer, kind| {
            let index = graph.resources.len();
            graph
                .resources
                .push((describe(b), S::Imported { initialized: true }));
            access(index, kind, b.size())
        };
        let common = [
            cloud,
            projection,
            access(surface, A::SampledRead, 1),
            input(&self.field.frame, A::UniformRead),
            input(&self.field.rows, A::StorageRead),
            input(&self.window, A::UniformRead),
            input(&self.settings, A::UniformRead),
        ];
        graph.passes.push(compute(
            SUN,
            common
                .iter()
                .cloned()
                .chain([access(band, A::StorageWrite, 1)])
                .collect(),
        ));
        let read = access(band, A::SampledRead, 1);
        let medium = common.into_iter().chain([
            read.clone(),
            input(&self.phases.buffer, A::StorageRead),
            input(&self.target.observer, A::UniformRead),
            input(&self.target.history, A::UniformRead),
            access(ambient, A::StorageReadWrite, self.ambient.size()),
            access(
                coefficients,
                A::StorageWrite,
                u64::from(self.target.coefficients.depth_or_array_layers()),
            ),
        ]);
        graph.passes.push(compute(MEDIUM, medium.collect()));
        graph.opaque_reads.push(read);
        graph.view_volume_media.push(ViewVolumeResources {
            coefficients,
            ground_band: Some(band),
        });
    }

    pub(in super::super) fn resources(&self) -> [(String, u64); 4] {
        let bytes = |t: &wgpu::Texture| {
            u64::from(t.width()) * u64::from(t.height()) * u64::from(t.depth_or_array_layers())
        };
        [
            ("mist surface".into(), 16 * bytes(&self.field.surface)),
            (
                "mist state and optics".into(),
                self.field.frame.size()
                    + self.field.rows.size()
                    + self.phases.buffer.size()
                    + self.settings.size()
                    + self.ambient.size(),
            ),
            (
                "mist Sun path".into(),
                8 * bytes(&self.band) + self.window.size(),
            ),
            (
                "mist coefficients".into(),
                8 * bytes(&self.target.coefficients),
            ),
        ]
    }
}
