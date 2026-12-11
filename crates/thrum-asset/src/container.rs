//! Constant-time structural validation of a Thrum container's header and section table.

use std::ops::Range;

use bytemuck::Pod;

use crate::AssetError;
use crate::layout::{CONTAINER_FORMAT, ContainerHeader, SECTION_ALIGN, Section};

const MAX_SECTIONS: usize = 32;

/// Validated section table of one container.
pub(crate) struct Container<'a> {
    bytes: &'a [u8],
    sections: &'a [Section],
}

impl<'a> Container<'a> {
    /// Check header, version, length, section alignment, bounds and ordering.
    pub(crate) fn parse(bytes: &'a [u8], magic: [u8; 8]) -> Result<Self, AssetError> {
        let header_len = size_of::<ContainerHeader>();
        let header: &ContainerHeader = bytes
            .get(..header_len)
            .and_then(|head| bytemuck::try_from_bytes(head).ok())
            .ok_or(AssetError::Malformed("container header"))?;
        if header.magic != magic {
            return Err(AssetError::Malformed("container magic"));
        }
        if header.format != CONTAINER_FORMAT {
            return Err(AssetError::UnsupportedVersion(header.format));
        }
        if usize::try_from(header.total_len).ok() != Some(bytes.len()) {
            return Err(AssetError::Malformed("container length"));
        }
        let count = usize::try_from(header.section_count)
            .map_err(|_| AssetError::Malformed("section count"))?;
        if count > MAX_SECTIONS {
            return Err(AssetError::Malformed("section count"));
        }
        let table_end = header_len + count * size_of::<Section>();
        let sections: &[Section] = bytes
            .get(header_len..table_end)
            .and_then(|table| bytemuck::try_cast_slice(table).ok())
            .ok_or(AssetError::Malformed("section table"))?;
        let mut cursor = table_end as u64;
        for section in sections {
            let length = u64::from(section.element_size)
                .checked_mul(section.count)
                .ok_or(AssetError::Malformed("section length"))?;
            let end = section
                .offset
                .checked_add(length)
                .ok_or(AssetError::Malformed("section end"))?;
            if section.offset % SECTION_ALIGN as u64 != 0
                || section.offset < cursor
                || end > header.total_len
            {
                return Err(AssetError::Malformed("section placement"));
            }
            cursor = end;
        }
        Ok(Self { bytes, sections })
    }

    /// Typed slice of the unique section `tag`, whose element size must equal `size_of::<T>()`.
    pub(crate) fn slice<T: Pod>(&self, tag: [u8; 4]) -> Result<&'a [T], AssetError> {
        bytemuck::try_cast_slice(&self.bytes[self.range::<T>(tag)?])
            .map_err(|_| AssetError::Malformed("section alignment"))
    }

    /// Typed slice of section `tag`, or an empty slice when the container has none: a section a
    /// later format added, which older products lack.
    pub(crate) fn slice_or_empty<T: Pod>(&self, tag: [u8; 4]) -> Result<&'a [T], AssetError> {
        match self.range_or_empty::<T>(tag)? {
            Some(_) => self.slice(tag),
            None => Ok(&[]),
        }
    }

    /// Byte range of section `tag`, or `None` when the container has none.
    pub(crate) fn range_or_empty<T: Pod>(
        &self,
        tag: [u8; 4],
    ) -> Result<Option<Range<usize>>, AssetError> {
        if self.sections.iter().any(|section| section.tag == tag) {
            self.range::<T>(tag).map(Some)
        } else {
            Ok(None)
        }
    }

    pub(crate) fn range<T: Pod>(&self, tag: [u8; 4]) -> Result<Range<usize>, AssetError> {
        let mut found = self.sections.iter().filter(|section| section.tag == tag);
        let section = found
            .next()
            .ok_or(AssetError::Malformed("missing section"))?;
        if found.next().is_some() {
            return Err(AssetError::Malformed("duplicate section"));
        }
        if section.element_size as usize != size_of::<T>() {
            return Err(AssetError::Malformed("section element size"));
        }
        // Placement was checked against the total length in `parse`.
        let start =
            usize::try_from(section.offset).map_err(|_| AssetError::Malformed("section offset"))?;
        let count =
            usize::try_from(section.count).map_err(|_| AssetError::Malformed("section count"))?;
        Ok(start..start + count * size_of::<T>())
    }

    /// The single element of section `tag`.
    pub(crate) fn one<T: Pod>(&self, tag: [u8; 4]) -> Result<&'a T, AssetError> {
        match self.slice::<T>(tag)? {
            [value] => Ok(value),
            _ => Err(AssetError::Malformed("section must hold one element")),
        }
    }
}

/// One section to write: tag, element size, element count and payload bytes.
pub(crate) type Written = ([u8; 4], u32, u64, Vec<u8>);

/// A section of `values` under `tag`.
pub(crate) fn section<T: Pod>(tag: [u8; 4], values: &[T]) -> Written {
    (
        tag,
        u32::try_from(size_of::<T>()).unwrap_or(u32::MAX),
        values.len() as u64,
        bytemuck::cast_slice(values).to_vec(),
    )
}

/// Lay out a container: header, section table, then each payload on a section boundary.
pub(crate) fn write(magic: [u8; 8], sections: &[Written]) -> Vec<u8> {
    use crate::layout::{CONTAINER_FORMAT, ContainerHeader, SECTION_ALIGN, Section};
    let table_end = size_of::<ContainerHeader>() + sections.len() * size_of::<Section>();
    let mut offset = table_end.next_multiple_of(SECTION_ALIGN);
    let mut records = Vec::with_capacity(sections.len());
    for (tag, element_size, count, payload) in sections {
        records.push(Section {
            tag: *tag,
            element_size: *element_size,
            offset: offset as u64,
            count: *count,
            reserved: 0,
        });
        offset = (offset + payload.len()).next_multiple_of(SECTION_ALIGN);
    }
    let total = records
        .last()
        .zip(sections.last())
        .map_or(table_end, |(record, (.., payload))| {
            usize::try_from(record.offset).unwrap_or(usize::MAX) + payload.len()
        });
    let header = ContainerHeader {
        magic,
        format: CONTAINER_FORMAT,
        section_count: u32::try_from(records.len()).unwrap_or(u32::MAX),
        total_len: total as u64,
        reserved: [0; 5],
    };
    let mut out = vec![0; total];
    out[..size_of::<ContainerHeader>()].copy_from_slice(bytemuck::bytes_of(&header));
    out[size_of::<ContainerHeader>()..table_end].copy_from_slice(bytemuck::cast_slice(&records));
    for (record, (.., payload)) in records.iter().zip(sections) {
        let start = usize::try_from(record.offset).unwrap_or(usize::MAX);
        out[start..start + payload.len()].copy_from_slice(payload);
    }
    out
}
