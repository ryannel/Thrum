//! Which vertex of a cooked product each vertex of the file became.
//!
//! A cook joins equal vertices, leaves out those that no triangle uses and sorts the rest for the
//! hardware. Whoever compares a product with its file, or binds more of the file to it, looks each
//! vertex up here.

/// The vertices of one primitive as one node draws it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    /// The node's index in the file.
    pub(crate) node: usize,
    /// The primitive's index in the node's mesh.
    pub(crate) primitive: usize,
    /// How many vertices the file has for it.
    pub(crate) count: usize,
}

/// Every vertex that went into a product, run after run and in the file's order within each.
#[derive(Clone, Debug)]
pub(crate) struct Became<V> {
    pub(crate) runs: Vec<Run>,
    /// The vertex of the product, or one of `unused` counted on after the product's last.
    pub(crate) to: Vec<u32>,
    /// The vertices that no triangle uses, which the product does not have.
    pub(crate) unused: Vec<V>,
}

impl<V: Copy> Became<V> {
    /// Follow `vertices` through the weld `joined`, which left `kept` of them, and the sort for
    /// fetching that `indices` are about to be given.
    pub(crate) fn follow(
        runs: Vec<Run>,
        vertices: impl Iterator<Item = V>,
        (kept, joined): (usize, &[u32]),
        indices: &[u32],
    ) -> Self {
        let sorted = meshopt::optimize_vertex_fetch_remap(indices, kept);
        let mut unused = Vec::new();
        let to = joined.iter().zip(vertices).map(|(&at, vertex)| {
            sorted.get(at as usize).copied().unwrap_or_else(|| {
                unused.push(vertex);
                u32::try_from(kept + unused.len() - 1).unwrap_or(u32::MAX)
            })
        });
        Self {
            runs,
            to: to.collect(),
            unused,
        }
    }
}
