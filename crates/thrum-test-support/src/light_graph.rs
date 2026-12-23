use std::fmt::Write as _;
#[cfg(feature = "render-registry")]
use thrum_render::graph::AttachmentStorage;
use thrum_render::graph::{CompiledGraph, Lifetime, ResourceId};

const RESOURCE: &str = "ResourceId { index: ";

fn index(resource: &ResourceId) -> usize {
    format!("{resource:?}")
        .strip_prefix(RESOURCE)
        .and_then(|rest| rest.split_once(','))
        .expect("resource index in the historical snapshot format")
        .0
        .parse()
        .expect("numeric graph resource index")
}

/// Project the split atmosphere light buffers back onto the single imported
/// resource used by the historical graph fixtures.
pub struct BeforeLightSplit {
    environment: usize,
}

impl BeforeLightSplit {
    /// Find the buffer written by the diffuse pass. Its whole 160-byte range
    /// distinguishes the environment buffer from that pass's texture hazards.
    /// # Panics
    /// Panics if the fixture lacks a live diffuse pass or its environment buffer.
    pub fn new(graph: &CompiledGraph) -> Self {
        let diffuse = graph
            .pass_names()
            .position(|name| name == "atmosphere diffuse irradiance")
            .expect("atmosphere in the historical fixture");
        let mut outputs = graph
            .hazards
            .iter()
            .filter(|hazard| hazard.before == graph.pass_order[diffuse] && hazard.range == (0..160))
            .map(|hazard| &hazard.resource);
        let environment = outputs.next().expect("the diffuse output is read");
        assert!(outputs.all(|resource| resource == environment));
        Self {
            environment: index(environment),
        }
    }

    /// Replace the two imported light lifetimes with their historical union.
    /// Preserve the relative order and every field of the other lifetimes.
    /// # Panics
    /// Panics if the two expected imported light lifetimes are absent or transient.
    pub fn lifetimes(&self, graph: &CompiledGraph) -> Vec<Lifetime> {
        // The directional record is declared before the view and view-aux
        // uniforms. The split added the environment record after those two.
        let directional = self.environment - 3;
        let find = |id| {
            graph
                .lifetimes
                .iter()
                .find(|life| index(&life.resource) == id)
                .expect("imported light lifetime")
        };
        let mut light = find(directional).clone();
        let environment = find(self.environment);
        assert_eq!(light.transient_slot, None);
        assert_eq!(environment.transient_slot, None);
        light.first = light.first.min(environment.first);
        light.last = light.last.max(environment.last);
        let mut lifetimes: Vec<_> = graph
            .lifetimes
            .iter()
            .filter(|life| {
                let id = index(&life.resource);
                id != directional && id != self.environment
            })
            .cloned()
            .collect();
        let insertion = lifetimes.partition_point(|life| {
            (life.first, index(&life.resource)) < (light.first, directional)
        });
        lifetimes.insert(insertion, light);
        lifetimes
    }

    /// Rebase debug-formatted resource indices by removing the extra declaration.
    /// All other snapshot bytes are copied verbatim.
    /// # Panics
    /// Panics for malformed indices or a remaining reference to the extra buffer.
    pub fn resource_indices(&self, record: &str) -> String {
        without_resource_indices(record, &[self.environment])
    }
}

fn without_resource_indices(record: &str, removed: &[usize]) -> String {
    let mut parts = record.split(RESOURCE);
    let mut historical = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (id, rest) = part.split_once(',').expect("resource index separator");
        let id: usize = id.parse().expect("graph resource index");
        assert!(!removed.contains(&id));
        let historical_id = id - removed.partition_point(|&removed| removed < id);
        write!(historical, "{RESOURCE}{historical_id},{rest}").expect("snapshot string");
    }
    historical
}

/// Projection for graph fixtures captured before the atmosphere kept its chart inputs and its
/// reflection chain.
#[cfg(feature = "render-registry")]
pub struct BeforeChartSnapshot<'a> {
    later: Vec<&'a ResourceId>,
}

#[cfg(feature = "render-registry")]
impl<'a> BeforeChartSnapshot<'a> {
    /// Find those resources by graph ownership.
    pub fn new(graph: &'a CompiledGraph) -> Self {
        Self {
            later: thrum_render::registry_audit::atmosphere_later_resources(graph).collect(),
        }
    }

    /// Exclude just their lifetimes from a historical comparison.
    pub fn lifetimes(&self, lifetimes: Vec<Lifetime>) -> Vec<Lifetime> {
        lifetimes
            .into_iter()
            .filter(|life| !self.later.contains(&&life.resource))
            .collect()
    }

    /// Exclude just their textures from a historical comparison.
    pub fn attachments(&self, graph: &'a CompiledGraph) -> Vec<&'a AttachmentStorage> {
        graph
            .attachment_storage
            .iter()
            .filter(|storage| !self.later.contains(&&storage.resource))
            .collect()
    }

    /// Rebase the indices of the resources declared after them.
    pub fn resource_indices(&self, record: &str) -> String {
        self.resource_indices_excluding(record, std::iter::empty())
    }

    /// Also project out additional buffers from the same unprojected graph.
    /// # Panics
    /// Panics if the snapshot still refers to a removed resource.
    pub fn resource_indices_excluding<'b>(
        &self,
        record: &str,
        additional: impl Iterator<Item = &'b ResourceId>,
    ) -> String {
        let mut removed: Vec<_> = self
            .later
            .iter()
            .copied()
            .map(index)
            .chain(additional.map(index))
            .collect();
        removed.sort_unstable();
        removed.dedup();
        without_resource_indices(record, &removed)
    }

    /// How many buffers a scene without an overlay holds that its record does not count: the
    /// chart inputs.
    pub fn buffer_count(&self) -> usize {
        usize::from(!self.later.is_empty())
    }
}
