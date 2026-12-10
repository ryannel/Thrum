use std::sync::Arc;

use crate::{
    QueryError, Shape, Vector3,
    shape::validate_affine_coordinate,
    tree::{Bounds, Tree},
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

    fn place(self, corner: Vector3) -> Result<Vector3, QueryError> {
        let [x, y, z] = self.axes;
        let placed = self.origin + ((x * corner.x + y * corner.y) + z * corner.z);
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

/// Shared handle to one immutable piece, on one layer.
#[derive(Clone)]
pub struct Piece(Arc<PlacedPiece>);

struct PlacedPiece {
    bounds: Bounds,
    layer: u64,
    geometry: Geometry,
}

enum Geometry {
    Mesh { triangles: Vec<Shape>, tree: Tree },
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
        bounds: Bounds,
        mut primitive: impl FnMut(Option<usize>, Shape),
    ) -> usize {
        match &self.0.geometry {
            Geometry::Mesh { triangles, tree } => {
                tree.visit(bounds, |id| primitive(Some(id), triangles[id]))
            }
            Geometry::Heightfield(field) => {
                field.visit(bounds, |id, shape| primitive(Some(id), shape));
                0
            }
            Geometry::Box(shape) => {
                primitive(None, *shape);
                0
            }
        }
    }
}
