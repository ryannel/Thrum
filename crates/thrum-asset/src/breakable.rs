//! A fractured model. Piece names are persistent identities. Indices are local to one product.

use crate::{AssetError, ProductBytes, container::Container};
use bytemuck::{Pod, Zeroable};

/// Version one stores uniform-density cuboids centred on their own origins.
pub const MAGIC: [u8; 8] = *b"THRBRK01";

/// A piece's rest transform is translation by its centre of mass.
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
#[repr(C)]
pub struct Piece {
    /// Centre of mass in model metres.
    pub center: [f32; 3],
    /// Local cuboid half-edge lengths along x, y and z, in metres.
    pub half: [f32; 3],
    /// Exclusive end in the concatenated UTF-8 name table.
    pub name_end: u32,
    /// Reserved for alignment.
    pub reserved: u32,
    /// Mass in kilograms.
    pub mass: f64,
}

/// A joint face in the intact model.
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
#[repr(C)]
pub struct Bond {
    /// Indices in ascending name order.
    pub pieces: [u32; 2],
    /// Contact area in square metres.
    pub area: f64,
    /// Authored breaking threshold.
    pub strength: f64,
}

/// Validated view over the mapped product.
#[derive(Debug)]
pub struct Breakable<'a> {
    pieces: &'a [Piece],
    bonds: &'a [Bond],
    names: &'a str,
}

impl<'a> Breakable<'a> {
    /// # Errors
    /// Refuses malformed tables, invalid physical values and noncanonical identities or edges.
    pub fn open(bytes: &'a ProductBytes) -> Result<Self, AssetError> {
        let container = Container::parse(bytes, MAGIC)?;
        let pieces = container.slice::<Piece>(*b"PIEC")?;
        let bonds = container.slice::<Bond>(*b"BOND")?;
        let bad = AssetError::Malformed("breakable names");
        let names = std::str::from_utf8(container.slice(*b"NAME")?)
            .map_err(|_| AssetError::Malformed("breakable UTF-8"))?;
        let mut start = 0;
        let mut previous = "";
        for piece in pieces {
            let end = piece.name_end as usize;
            let Some(name) = names.get(start..end) else {
                return Err(bad);
            };
            if name <= previous {
                return Err(bad);
            }
            previous = name;
            start = end;
            if piece.reserved != 0
                || !piece.center.into_iter().all(f32::is_finite)
                || !piece.half.into_iter().all(|v| v.is_finite() && v > 0.)
                || !piece.mass.is_finite()
                || piece.mass <= 0.
            {
                return Err(AssetError::Malformed("breakable piece"));
            }
        }
        if pieces.is_empty() || start != names.len() {
            return Err(bad);
        }
        let mut last = [0, 0];
        for bond in bonds {
            let [a, b] = bond.pieces;
            if a >= b
                || b as usize >= pieces.len()
                || bond.pieces <= last
                || ![bond.area, bond.strength]
                    .into_iter()
                    .all(|v| v.is_finite() && v > 0.)
            {
                return Err(AssetError::Malformed("breakable bond"));
            }
            last = bond.pieces;
        }
        Ok(Self {
            pieces,
            bonds,
            names,
        })
    }

    /// Pieces in bond index order, paired with their stable identities.
    pub fn pieces(&self) -> impl ExactSizeIterator<Item = (&'a str, &'a Piece)> {
        let mut start = 0;
        self.pieces.iter().map(move |piece| {
            let end = piece.name_end as usize;
            let name = &self.names[start..end];
            start = end;
            (name, piece)
        })
    }

    /// Undirected edges, sorted by their endpoints.
    pub fn bonds(&self) -> &'a [Bond] {
        self.bonds
    }
}
