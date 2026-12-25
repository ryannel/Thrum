//! Explicit cook for models authored as translated solid cuboids.

use crate::{Cas, CookError, write::ContainerWriter};
use glam::DVec3;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use thrum_asset::{
    ContentHash, ProductBytes,
    breakable::{Bond, Breakable, MAGIC, Piece},
};
use thrum_core::profile::Number;
use thrum_sim3d::{CONTACT_TOLERANCE_DENOMINATOR, Shape, Vector3};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    name: String,
    center: [f32; 3],
    size: [f32; 3],
    density: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    pieces: [String; 2],
    strength: f64,
}

/// Published content address and author diagnostics in canonical name order.
#[derive(Debug)]
pub struct BreakableReport {
    /// Read with the runtime's breakable view.
    pub product: ContentHash,
    /// All piece identities.
    pub pieces: Vec<String>,
    /// Both names of every joint face.
    pub bonds: Vec<[String; 2]>,
    /// Pieces with no incident bond.
    pub isolated: Vec<String>,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, CookError> {
    serde_json::from_slice(&crate::fs::read(path)?)
        .map_err(|e| CookError::Source(format!("{}: {e}", path.display())))
}

fn piece(node: &Node, name_end: u32) -> Result<Piece, CookError> {
    let half = node.size.map(|s| s * 0.5);
    let mass = node.size.into_iter().map(f64::from).product::<f64>() * node.density;
    if !half.into_iter().all(|v| v > 0.) || !mass.is_finite() || mass <= 0. {
        return Err(CookError::Source(format!(
            "{}: nonpositive volume or invalid mass",
            node.name
        )));
    }
    let [x, y, z] = node.center.map(Number::literal);
    let shape = Shape::Cuboid {
        center: Vector3::ZERO,
        half_edges: std::array::from_fn(|i| Vector3::AXES[i] * Number::literal(half[i])),
    };
    // Validate the rest placement against the same query domain as a runtime collider.
    let placed = shape.translated(Vector3::new(x, y, z));
    thrum_sim3d::overlap(placed, placed)
        .map_err(|e| CookError::Source(format!("{}: {e}", node.name)))?;
    Ok(Piece {
        center: node.center,
        half,
        mass,
        name_end,
        reserved: 0,
    })
}

// Exactly one opposing pair of faces must meet. A corner or an edge has no area.
fn face(a: &Piece, b: &Piece) -> Option<f64> {
    let half_a = DVec3::from(a.half.map(f64::from));
    let half_b = DVec3::from(b.half.map(f64::from));
    let delta = (DVec3::from(a.center.map(f64::from)) - DVec3::from(b.center.map(f64::from))).abs();
    let overlap = half_a + half_b - delta;
    let span = overlap.min(2. * half_a.min(half_b));
    let tolerance = 1. / f64::from(CONTACT_TOLERANCE_DENOMINATOR);
    let axis = (0..3).min_by(|&i, &j| overlap[i].total_cmp(&overlap[j]))?;
    let width = span[(axis + 1) % 3];
    let height = span[(axis + 2) % 3];
    (overlap[axis].abs() <= tolerance && width > 0. && height > 0.).then_some(width * height)
}

/// Cook a JSON array of box nodes (name, center and full size in metres, density in kg/m³).
/// Beside `model.json`, `model.bonds.json` holds an array of {pieces: [name, name], strength}.
/// The caller retains the returned address. No ordinary manifest or action key changes.
///
/// # Errors
/// Refuses unreadable sources, invalid pieces and invalid or repeated bonds before storage.
pub fn cook_breakable(store: &Cas, model: &Path) -> Result<BreakableReport, CookError> {
    let mut nodes: Vec<Node> = read(model)?;
    let links: Vec<Link> = read(&model.with_extension("bonds.json"))?;
    if nodes.is_empty() {
        return Err(CookError::Source("empty breakable".into()));
    }
    nodes.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let mut names = String::new();
    let mut pieces = Vec::new();
    let mut indices = BTreeMap::new();
    for node in &nodes {
        if node.name.is_empty() || indices.insert(&node.name, pieces.len()).is_some() {
            return Err(CookError::Source(format!(
                "empty or duplicate piece '{}'",
                node.name
            )));
        }
        names.push_str(&node.name);
        let end = u32::try_from(names.len())
            .map_err(|_| CookError::Source("piece names exceed 4 GiB".into()))?;
        pieces.push(piece(node, end)?);
    }
    let mut edges = BTreeMap::new();
    let mut reached = BTreeSet::new();
    for mut link in links {
        link.pieces.sort();
        let [a, b] = &link.pieces;
        let error = |reason: &str| CookError::Source(format!("{a} - {b}: {reason}"));
        let index = |name: &String| {
            indices
                .get(name)
                .copied()
                .ok_or_else(|| CookError::Source(format!("unknown piece {name}")))
        };
        let pair = [index(a)?, index(b)?];
        if a == b {
            return Err(error("self bond"));
        }
        if !link.strength.is_finite() || link.strength <= 0. {
            return Err(error("invalid strength"));
        }
        let area = face(&pieces[pair[0]], &pieces[pair[1]])
            .ok_or_else(|| error("no shared face within contact tolerance"))?;
        let narrow = |i| u32::try_from(i).map_err(|_| error("piece index exceeds u32"));
        let bond = Bond {
            pieces: [narrow(pair[0])?, narrow(pair[1])?],
            area,
            strength: link.strength,
        };
        if edges.insert(pair, bond).is_some() {
            return Err(error("duplicate bond"));
        }
        reached.extend(pair);
    }
    let bytes = ContainerWriter::new(MAGIC)
        .section(*b"PIEC", &pieces)
        .section(*b"BOND", &edges.values().copied().collect::<Vec<_>>())
        .section(*b"NAME", names.as_bytes())
        .finish();
    Breakable::open(&ProductBytes::copy_from(&bytes))?;
    Ok(BreakableReport {
        product: store.put(&bytes)?,
        isolated: nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| !reached.contains(i))
            .map(|(_, n)| n.name.clone())
            .collect(),
        bonds: edges
            .keys()
            .map(|pair| pair.map(|i| nodes[i].name.clone()))
            .collect(),
        pieces: nodes.into_iter().map(|n| n.name).collect(),
    })
}
