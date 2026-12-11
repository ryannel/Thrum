//! Fixed edges that avoidance keeps a body clear of, from an edge source the host connects.

use thrum_core::profile::{Number, Vector};

use crate::plane::P;

/// What a source's edges mark, which sets how near a body's centre may come to one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EdgeKind {
    /// The surface of a solid thing: the centre stays at least the body's radius from it, so the
    /// body's disc never overlaps it. A plain list of a level's walls is a source of wall edges.
    Wall,
    /// Where a centre may stand, as NAVIGATION's boundary-edge query gives them from a mesh
    /// already pulled back by the nav agent's radius: the centre may reach the edge and never
    /// passes it, and no radius is added.
    Boundary,
}

/// One fixed edge, a segment in the plane avoidance is solved in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edge {
    /// One end.
    pub a: Vector,
    /// The other end.
    pub b: Vector,
}

/// Gives avoidance the fixed edges near a point, in a fixed order. A source holds one kind.
///
/// The avoidance pass asks a source once for each body it solves in each tick, so a source may be
/// asked from many workers at once and must answer from what it holds alone.
pub trait EdgeSource: Sync {
    /// The kind every edge of this source is.
    fn kind(&self) -> EdgeKind;
    /// Replace `out` with every edge that comes within `reach` of `point`, in the source's order.
    fn edges_near(&self, point: Vector, reach: Number, out: &mut Vec<Edge>);
}

/// A plain list of edges of one kind, answered in list order.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeList {
    kind: EdgeKind,
    edges: Vec<Edge>,
}

impl EdgeList {
    /// A source of these edges, all of one kind.
    pub fn new(kind: EdgeKind, edges: Vec<Edge>) -> Self {
        Self { kind, edges }
    }

    /// The listed edges.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }
}

impl EdgeSource for EdgeList {
    fn kind(&self) -> EdgeKind {
        self.kind
    }

    fn edges_near(&self, point: Vector, reach: Number, out: &mut Vec<Edge>) {
        out.clear();
        let limit = reach * reach;
        let point = P::from(point);
        out.extend(
            self.edges
                .iter()
                .filter(|edge| distance_squared(point, **edge) <= limit),
        );
    }
}

/// Squared distance from a point to the nearest point of an edge.
pub(crate) fn distance_squared(point: P, edge: Edge) -> Number {
    let (a, b) = (P::from(edge.a), P::from(edge.b));
    let along = b - a;
    let length = along.abs_sq();
    if length == Number::ZERO {
        return (point - a).abs_sq();
    }
    let s = ((point - a).dot(along) / length).clamp(Number::ZERO, Number::ONE);
    (point - (a + along * s)).abs_sq()
}

/// Distance from a point to the nearest point of an edge, for a test or a witness.
pub fn edge_distance(point: Vector, edge: Edge) -> Number {
    distance_squared(P::from(point), edge).sqrt()
}
