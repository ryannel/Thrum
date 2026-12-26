use std::sync::Arc;

use thrum_core::profile::{Number, StateEncode};

use crate::{
    QueryError, Shape, Vector3,
    shape::validate_affine_coordinate,
    tree::{Bounds, Reach, Tree},
};

use super::{FixedPrimitive, Heightfield, MeshSource, SourceError};

/// A mesh placement in profile coordinates. The axes can include scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshPlacement {
    /// World position of the mesh origin.
    pub origin: Vector3,
    /// World displacement for one unit along each source axis, in x, y, z order.
    pub axes: [Vector3; 3],
}

impl MeshPlacement {
    /// Translate or turn nothing and apply unit scale.
    pub const IDENTITY: Self = Self {
        origin: Vector3::ZERO,
        axes: Vector3::AXES,
    };

    /// Where a corner comes to, by the operations of [`Self::place`].
    fn at(self, corner: Vector3) -> Vector3 {
        let [x, y, z] = self.axes;
        self.origin + ((x * corner.x + y * corner.y) + z * corner.z)
    }

    /// The rows that take a world displacement back to the source's axes, or none for a placement
    /// that is flat on an axis.
    fn back(self) -> Option<[Vector3; 3]> {
        let [x, y, z] = self.axes;
        let volume = x.dot(y.cross(z));
        if !volume.is_finite() || volume == Number::ZERO {
            return None;
        }
        let rows = [y.cross(z), z.cross(x), x.cross(y)].map(|row| row / volume);
        rows.iter().all(|row| row.is_finite()).then_some(rows)
    }

    fn place(self, corner: Vector3) -> Result<Vector3, QueryError> {
        let placed = self.at(corner);
        let [x, y, z] = self.axes;
        for (origin, result, axes) in [
            (self.origin.x, placed.x, [x.x, y.x, z.x]),
            (self.origin.y, placed.y, [x.y, y.y, z.y]),
            (self.origin.z, placed.z, [x.z, y.z, z.z]),
        ] {
            let [x, y, z] = axes;
            validate_affine_coordinate(
                origin,
                [(x, corner.x), (y, corner.y), (z, corner.z)],
                result,
            )?;
        }
        Ok(placed)
    }
}

/// A triangle mesh in its own frame with the tree that searches it, which any number of placed
/// copies share.
pub struct MeshShape {
    source: MeshSource,
    tree: Tree,
    bounds: Bounds,
}

impl MeshShape {
    /// Build the tree over a source's triangles.
    #[must_use]
    pub fn new(source: MeshSource) -> Self {
        let bounds_of = |indices: &[u32; 3]| {
            Bounds::shape(Shape::Triangle {
                corners: indices.map(|index| source.corners[index as usize]),
            })
        };
        let mut tree = Tree::default();
        tree.build(source.triangles.iter().map(bounds_of));
        let bounds = source
            .triangles
            .iter()
            .map(bounds_of)
            .reduce(Bounds::union)
            .unwrap_or_else(|| unreachable!("validated nonempty mesh"));
        Self {
            source,
            tree,
            bounds,
        }
    }

    /// The triangles, each by the places of its corners in [`Self::corners`].
    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.source.triangles
    }

    /// Every corner in the mesh's own frame.
    #[must_use]
    pub fn corners(&self) -> &[Vector3] {
        &self.source.corners
    }

    /// Least and greatest corners of the box around it.
    #[must_use]
    pub fn bounds(&self) -> (Vector3, Vector3) {
        (self.bounds.min, self.bounds.max)
    }

    /// Whether a point of the mesh's own frame is inside something solid: closed in on every side
    /// by surfaces that face outwards. A room with walls that have a thickness holds nothing.
    #[must_use]
    pub fn holds(&self, point: Vector3) -> bool {
        self.bounds.reaches(Bounds::point(point))
            && (0..3).all(|axis| {
                let turned = |v: Vector3| match axis {
                    0 => [v.y, v.z, v.x],
                    1 => [v.z, v.x, v.y],
                    _ => [v.x, v.y, v.z],
                };
                let [low, high] = [self.bounds.min, self.bounds.max].map(turned);
                let at = turned(point);
                // The line through the point that runs along the axis.
                let line = |along: Number| match axis {
                    0 => Vector3::new(along, point.y, point.z),
                    1 => Vector3::new(point.x, along, point.z),
                    _ => Vector3::new(point.x, point.y, along),
                };
                let query = Bounds::point(line(low[2])).union(Bounds::point(line(high[2])));
                let mut walls = [0_i32; 2];
                self.tree.visit(query, |triangle| {
                    let corners = self.source.triangles[triangle]
                        .map(|index| turned(self.source.corners[index as usize]));
                    if let Some((side, facing)) = crossed(corners, at) {
                        walls[usize::from(side)] += facing;
                    }
                });
                // Out of each end of the line goes one surface more than comes in.
                walls[0] < 0 && walls[1] > 0
            })
    }

    fn placed(&self, triangle: usize, placement: MeshPlacement) -> [Vector3; 3] {
        self.source.triangles[triangle]
            .map(|index| placement.at(self.source.corners[index as usize]))
    }
}

/// Where a line along the third coordinate through a point crosses a triangle: whether on the far
/// side of the point, and one if the triangle faces along the line and less one if against it.
///
/// A line through an edge or a corner that several triangles share crosses one of them, because the
/// ends of an edge that lie on the line's own height count to its upper side.
fn crossed(corners: [[Number; 3]; 3], at: [Number; 3]) -> Option<(bool, i32)> {
    let mut around = 0;
    for corner in 0..3 {
        let [a, b] = [corners[corner], corners[(corner + 1) % 3]];
        let [below, above] = [a[1] < at[1], b[1] < at[1]];
        if below == above {
            continue;
        }
        // The edge is always taken from its lower end, so that both of its triangles agree.
        let (low, high, way) = if below { (a, b, 1) } else { (b, a, -1) };
        let right = (high[0] - low[0]) * (at[1] - low[1]) - (at[0] - low[0]) * (high[1] - low[1]);
        if right > Number::ZERO {
            around += way;
        }
    }
    if around == 0 {
        return None;
    }
    let [a, b, c] = corners;
    let less = |p: [Number; 3], q: [Number; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let (u, v) = (less(b, a), less(c, a));
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    if normal[2] == Number::ZERO {
        return None;
    }
    let out = (at[0] - a[0]) * normal[0] + (at[1] - a[1]) * normal[1];
    let height = a[2] - out / normal[2];
    Some((
        height > at[2],
        if normal[2] > Number::ZERO { 1 } else { -1 },
    ))
}

/// Shared handle to one immutable piece, on one layer.
#[derive(Clone)]
pub struct Piece(Arc<PlacedPiece>);

struct PlacedPiece {
    bounds: Bounds,
    layer: u64,
    geometry: Geometry,
}

enum Geometry {
    Mesh {
        triangles: Vec<Shape>,
        tree: Tree,
    },
    /// One copy of a shared mesh, whose triangles are placed as they are asked for.
    Placed {
        mesh: Arc<MeshShape>,
        placement: MeshPlacement,
        back: [Vector3; 3],
    },
    Heightfield(Heightfield),
    Box(Shape),
}

/// Builds pieces for one or more level recipes and counts successful builds.
#[derive(Default)]
pub struct PieceBuilder {
    built: usize,
}

impl PieceBuilder {
    /// Number of pieces built through this builder.
    pub fn built(&self) -> usize {
        self.built
    }

    /// Place source corners and build a tree over the resulting triangles.
    ///
    /// # Errors
    /// Reports an invalid layer or a non-finite placement or invalid placed corner.
    pub fn mesh(
        &mut self,
        layer: u8,
        source: &MeshSource,
        placement: MeshPlacement,
    ) -> Result<Piece, SourceError> {
        let layer = layer_bit(layer)?;
        if !placement.origin.is_finite() || placement.axes.iter().any(|axis| !axis.is_finite()) {
            return Err(QueryError::NonFinite.into());
        }
        let corners = source
            .corners
            .iter()
            .map(|&corner| placement.place(corner))
            .collect::<Result<Vec<_>, QueryError>>()?;
        let triangles: Vec<_> = source
            .triangles
            .iter()
            .map(|indices| Shape::Triangle {
                corners: indices.map(|index| corners[index as usize]),
            })
            .collect();
        let mut tree = Tree::default();
        tree.build(triangles.iter().copied().map(Bounds::shape));
        let bounds = triangles
            .iter()
            .copied()
            .map(Bounds::shape)
            .reduce(Bounds::union)
            .unwrap_or_else(|| unreachable!("validated nonempty mesh"));
        Ok(self.finish(layer, bounds, Geometry::Mesh { triangles, tree }))
    }

    /// Place one copy of a shared mesh. It holds no triangles of its own, so a thousand copies cost
    /// no more memory than a thousand boxes.
    ///
    /// # Errors
    /// Reports an invalid layer, a placement that is not finite or is flat on an axis, or a copy
    /// that reaches out of the domain.
    pub fn placed(
        &mut self,
        layer: u8,
        mesh: &Arc<MeshShape>,
        placement: MeshPlacement,
    ) -> Result<Piece, SourceError> {
        let layer = layer_bit(layer)?;
        if !placement.origin.is_finite() || placement.axes.iter().any(|axis| !axis.is_finite()) {
            return Err(QueryError::NonFinite.into());
        }
        let back = placement.back().ok_or(SourceError::Layout)?;
        // Where the corners of the box around it fit, so does all that is in it.
        let ends = [mesh.bounds.min, mesh.bounds.max];
        for corner in 0..8_usize {
            let end = |axis: usize| ends[corner >> axis & 1];
            placement.place(Vector3::new(end(0).x, end(1).y, end(2).z))?;
        }
        let bounds = mesh
            .corners()
            .iter()
            .map(|&corner| Bounds::point(placement.at(corner)))
            .reduce(Bounds::union)
            .unwrap_or_else(|| unreachable!("validated nonempty mesh"));
        Ok(self.finish(
            layer,
            bounds,
            Geometry::Placed {
                mesh: Arc::clone(mesh),
                placement,
                back,
            },
        ))
    }

    /// Build fixed collision from a validated heightfield.
    ///
    /// # Errors
    /// Reports a layer above 63.
    pub fn heightfield(&mut self, layer: u8, source: Heightfield) -> Result<Piece, SourceError> {
        Ok(self.finish(
            layer_bit(layer)?,
            source.bounds(),
            Geometry::Heightfield(source),
        ))
    }

    /// Build a solid oriented box.
    ///
    /// # Errors
    /// Reports an invalid layer or invalid cuboid.
    pub fn solid_box(
        &mut self,
        layer: u8,
        center: Vector3,
        half_edges: [Vector3; 3],
    ) -> Result<Piece, SourceError> {
        let layer = layer_bit(layer)?;
        let shape = Shape::Cuboid { center, half_edges };
        shape.validate()?;
        Ok(self.finish(layer, Bounds::shape(shape), Geometry::Box(shape)))
    }

    fn finish(&mut self, layer: u64, bounds: Bounds, geometry: Geometry) -> Piece {
        let piece = Piece(Arc::new(PlacedPiece {
            bounds,
            layer,
            geometry,
        }));
        self.built += 1;
        piece
    }
}

fn layer_bit(layer: u8) -> Result<u64, SourceError> {
    1_u64
        .checked_shl(u32::from(layer))
        .ok_or(SourceError::Layer(layer))
}

impl Piece {
    /// World bounds of every primitive of the piece, as lowest and highest corners.
    #[must_use]
    pub fn world_bounds(&self) -> (Vector3, Vector3) {
        (self.0.bounds.min, self.0.bounds.max)
    }

    /// The piece's collision layer, from 0 through 63.
    #[must_use]
    pub fn layer(&self) -> u8 {
        u8::try_from(self.0.layer.trailing_zeros())
            .unwrap_or_else(|_| unreachable!("one layer bit"))
    }

    pub(super) fn bounds(&self) -> Bounds {
        self.0.bounds
    }

    pub(super) fn visit_exact(
        &self,
        query: Bounds,
        mut primitive: impl FnMut(Option<usize>, FixedPrimitive),
    ) {
        match &self.0.geometry {
            Geometry::Mesh { triangles, tree } => {
                tree.visit(query, |id| {
                    let shape = triangles[id];
                    if Bounds::shape(shape).reaches(query)
                        && let Shape::Triangle { corners } = shape
                    {
                        primitive(Some(id), FixedPrimitive::Triangle(corners));
                    }
                });
            }
            Geometry::Placed {
                mesh,
                placement,
                back,
            } => {
                let near = Reach::still(query)
                    .padded()
                    .seen_from(placement.origin, *back);
                mesh.tree.visit_reach(&near, |id| {
                    let corners = mesh.placed(id, *placement);
                    if Bounds::shape(Shape::Triangle { corners }).reaches(query) {
                        primitive(Some(id), FixedPrimitive::Triangle(corners));
                    }
                });
            }
            Geometry::Heightfield(field) => {
                field.visit_cells(query, |id, corners| {
                    primitive(Some(id), FixedPrimitive::TerrainCell(corners));
                });
            }
            Geometry::Box(shape) => {
                if Bounds::shape(*shape).reaches(query)
                    && let Shape::Cuboid { center, half_edges } = *shape
                {
                    primitive(None, FixedPrimitive::Box { center, half_edges });
                }
            }
        }
    }

    pub(super) fn selected(&self, layers: u64) -> bool {
        self.0.layer & layers != 0
    }

    pub(super) fn visit(
        &self,
        reach: &Reach,
        mut primitive: impl FnMut(Option<usize>, Shape),
    ) -> usize {
        match &self.0.geometry {
            Geometry::Mesh { triangles, tree } => {
                tree.visit_reach(reach, |id| primitive(Some(id), triangles[id]))
            }
            Geometry::Placed {
                mesh,
                placement,
                back,
            } => {
                let near = reach.padded().seen_from(placement.origin, *back);
                mesh.tree.visit_reach(&near, |id| {
                    let corners = mesh.placed(id, *placement);
                    primitive(Some(id), Shape::Triangle { corners });
                })
            }
            Geometry::Heightfield(field) => {
                field.visit(reach.bounds, |id, shape| primitive(Some(id), shape));
                0
            }
            Geometry::Box(shape) => {
                primitive(None, *shape);
                0
            }
        }
    }
}
