use std::fmt;

use thrum_core::profile::{Number, StateDecode, StateDecodeError, StateReader};

use crate::{QueryError, Vector3, shape::validate_point};

const VERSION: u32 = 1;
pub(super) const WORD: usize = size_of::<u32>();

/// Why fixed collision refused a source or piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    /// The packet's version is unsupported.
    Version(u32),
    /// The packet ends before its declared payload.
    Truncated,
    /// Bytes follow the declared payload.
    TrailingBytes,
    /// The dimensions, counts or spacing are invalid.
    Layout,
    /// A triangle references a corner that is absent.
    CornerIndex(u32),
    /// A piece was assigned a layer above 63.
    Layer(u8),
    /// A coordinate, extent or shape is invalid.
    Geometry(QueryError),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(version) => write!(f, "unsupported fixed collision version {version}"),
            Self::Truncated => f.write_str("truncated fixed collision packet"),
            Self::TrailingBytes => f.write_str("trailing bytes in fixed collision packet"),
            Self::Layout => f.write_str("invalid fixed collision dimensions, counts or spacing"),
            Self::CornerIndex(index) => write!(f, "mesh corner index {index} is out of range"),
            Self::Layer(layer) => write!(f, "fixed collision layer {layer} is above 63"),
            Self::Geometry(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Geometry(error) => Some(error),
            _ => None,
        }
    }
}

impl From<QueryError> for SourceError {
    fn from(error: QueryError) -> Self {
        Self::Geometry(error)
    }
}

impl From<StateDecodeError> for SourceError {
    fn from(error: StateDecodeError) -> Self {
        match error {
            StateDecodeError::Invalid => Self::Geometry(QueryError::NonFinite),
            StateDecodeError::Truncated => Self::Truncated,
            StateDecodeError::Limit => Self::Layout,
        }
    }
}

/// Unplaced triangle mesh source. Triangle IDs are indices into the triangle list.
#[derive(Debug, Clone)]
pub struct MeshSource {
    pub(super) corners: Vec<Vector3>,
    pub(super) triangles: Vec<[u32; 3]>,
}

impl MeshSource {
    /// Validate a nonempty triangle list and its corners. Zero-area triangles are accepted.
    ///
    /// # Errors
    /// Reports an invalid count, corner or triangle index.
    pub fn new(corners: Vec<Vector3>, triangles: Vec<[u32; 3]>) -> Result<Self, SourceError> {
        if triangles.is_empty() {
            return Err(SourceError::Layout);
        }
        let corner_count = count(corners.len())?;
        let packet_size = payload_size(corner_count, count(triangles.len())?) + 12;
        if usize::try_from(packet_size).is_err() {
            return Err(SourceError::Layout);
        }
        for &corner in &corners {
            validate_point(corner)?;
        }
        for &index in triangles.iter().flatten() {
            if index >= corner_count {
                return Err(SourceError::CornerIndex(index));
            }
        }
        Ok(Self { corners, triangles })
    }

    /// Encode version 1 as little-endian words. The header is version, corner count
    /// and triangle count (u32). Then come the x, y, z binary32 words of each
    /// corner, followed by the three u32 corner indices of each triangle.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_version(&mut bytes);
        write_word(&mut bytes, packet_count(self.corners.len()));
        write_word(&mut bytes, packet_count(self.triangles.len()));
        for &corner in &self.corners {
            write_vector(&mut bytes, corner);
        }
        for &index in self.triangles.iter().flatten() {
            write_word(&mut bytes, index);
        }
        bytes
    }

    /// Decode and validate the complete mesh source packet.
    ///
    /// # Errors
    /// Reports an unsupported version, malformed payload, invalid corner or invalid index.
    pub fn decode(bytes: &[u8]) -> Result<Self, SourceError> {
        let mut reader = reader(bytes)?;
        let corners = u32::decode(&mut reader)?;
        let triangles = u32::decode(&mut reader)?;
        let payload = check_size(bytes, 3 * WORD, payload_size(corners, triangles))?;
        reader.charge_allocation(payload)?;
        let mut decoded_corners = Vec::with_capacity(corners as usize);
        for _ in 0..corners {
            decoded_corners.push(read_vector(&mut reader)?);
        }
        let mut decoded_triangles = Vec::with_capacity(triangles as usize);
        for _ in 0..triangles {
            decoded_triangles.push([
                u32::decode(&mut reader)?,
                u32::decode(&mut reader)?,
                u32::decode(&mut reader)?,
            ]);
        }
        Self::new(decoded_corners, decoded_triangles)
    }
}

pub(super) fn reader(bytes: &[u8]) -> Result<StateReader<'_>, SourceError> {
    let mut reader = StateReader::new(bytes, bytes.len())?;
    let version = u32::decode(&mut reader)?;
    if version != VERSION {
        return Err(SourceError::Version(version));
    }
    Ok(reader)
}

pub(super) fn check_size(bytes: &[u8], header: usize, payload: u64) -> Result<usize, SourceError> {
    use std::cmp::Ordering;
    // A payload too large for this address space is necessarily truncated.
    let payload = usize::try_from(payload).map_err(|_| SourceError::Truncated)?;
    match bytes.len().saturating_sub(header).cmp(&payload) {
        Ordering::Less => Err(SourceError::Truncated),
        Ordering::Greater => Err(SourceError::TrailingBytes),
        Ordering::Equal => Ok(payload),
    }
}

fn count(count: usize) -> Result<u32, SourceError> {
    u32::try_from(count).map_err(|_| SourceError::Layout)
}

fn packet_count(count: usize) -> u32 {
    // Source construction verified that both counts fit the wire format.
    u32::try_from(count).unwrap_or_else(|_| unreachable!("validated mesh count"))
}

fn payload_size(corners: u32, triangles: u32) -> u64 {
    (u64::from(corners) + u64::from(triangles)) * 12
}

pub(super) fn read_vector(reader: &mut StateReader<'_>) -> Result<Vector3, SourceError> {
    Ok(Vector3::new(
        Number::decode(reader)?,
        Number::decode(reader)?,
        Number::decode(reader)?,
    ))
}

pub(super) fn write_word(bytes: &mut Vec<u8>, word: u32) {
    bytes.extend_from_slice(&word.to_le_bytes());
}

pub(super) fn write_vector(bytes: &mut Vec<u8>, vector: Vector3) {
    for value in [vector.x, vector.y, vector.z] {
        write_word(bytes, value.to_bits());
    }
}

pub(super) fn write_version(bytes: &mut Vec<u8>) {
    write_word(bytes, VERSION);
}
