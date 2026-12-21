//! A lightmap layout: a second set of coordinates on each static surface of a scene, in which no
//! two surfaces share a texel, and the atlases that hold them. It is made only on request, outside
//! the ordinary cook, and read by a bake. A mesh's own material coordinates are never rewritten:
//! the layout gives every triangle corner of an instance's cooked mesh its own lightmap
//! coordinate, in the mesh's index order.

use crate::{AssetError, ContentHash, container::Container};
use bytemuck::{Pod, Zeroable};

/// Version one: per-instance charts, padded and aligned for a per-chart mip chain.
pub const MAGIC: [u8; 8] = *b"THRLML01";

/// The settings the layout was made with.
#[derive(Debug, Copy, Clone, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct LayoutMeta {
    /// The scene's density: texels per metre of world surface along each axis.
    pub texels_per_unit: f32,
    /// The largest atlas width or height the device accepts, a power of two.
    pub atlas_limit: u32,
    /// The longest mip chain any chart may declare, level 0 included.
    pub max_levels: u32,
    /// The fewest padding texels around each chart at level 0.
    pub padding: u32,
}

/// One atlas: a power-of-two texture of level-0 size `width` by `height`.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct Atlas {
    /// Level-0 width in texels.
    pub width: u32,
    /// Level-0 height in texels.
    pub height: u32,
    /// The longest chain among its charts; level `k` is `width >> k` by `height >> k`.
    pub levels: u32,
    /// Reserved, zero.
    pub reserved: u32,
}

/// A rectangle of level-0 texels: `[x, y, width, height]`.
pub type TexelRect = [u32; 4];

/// One chart: connected, near-coplanar triangles of one instance, unwrapped without overlap.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct Chart {
    /// The atlas that holds it.
    pub atlas: u32,
    /// Its mip chain, level 0 included. At each declared level its texels filter only from its
    /// own: the allocation's origin and size are multiples of `1 << (levels - 1)`, and the
    /// padding leaves at least one texel around the interior at every declared level.
    pub levels: u32,
    /// The texels it owns, padding included. No other chart's allocation meets it.
    pub allocation: TexelRect,
    /// The texels its triangles lie in, at least 2 by 2.
    pub interior: TexelRect,
}

/// One instance: a cooked mesh under a world transform, with its persistent identity.
#[derive(Debug, Copy, Clone, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Instance {
    /// Content address of the cooked mesh it lays out.
    pub mesh: [u8; 32],
    /// World transform, column-major.
    pub transform: [f64; 16],
    /// Exclusive end of its identity in the concatenated UTF-8 name table.
    pub id_end: u32,
    /// First chart.
    pub chart_start: u32,
    /// Exclusive end of its charts.
    pub chart_end: u32,
    /// First corner coordinate; its triangles' chart indices start at `corner_start / 3`.
    pub corner_start: u32,
    /// Exclusive end of its corner coordinates: one for each index of the cooked mesh.
    pub corner_end: u32,
    /// Reserved, zero.
    pub reserved: u32,
}

/// Section tags.
pub mod tag {
    /// [`super::LayoutMeta`], one element.
    pub const META: [u8; 4] = *b"META";
    /// [`super::Atlas`] table.
    pub const ATLASES: [u8; 4] = *b"ATLS";
    /// [`super::Chart`] table, grouped by instance.
    pub const CHARTS: [u8; 4] = *b"CHRT";
    /// [`super::Instance`] table, in ascending identity order.
    pub const INSTANCES: [u8; 4] = *b"INST";
    /// Lightmap coordinate of every triangle corner, `[u, v]` normalised to its chart's atlas.
    pub const CORNERS: [u8; 4] = *b"CORN";
    /// Global chart index of every triangle.
    pub const TRIANGLE_CHARTS: [u8; 4] = *b"TCHR";
    /// Concatenated UTF-8 instance identities.
    pub const NAMES: [u8; 4] = *b"NAME";
}

/// One instance as the layout records it.
#[derive(Debug, Clone, Copy)]
pub struct LaidOutInstance<'a> {
    /// Persistent identity.
    pub id: &'a str,
    /// Content address of its cooked mesh.
    pub mesh: ContentHash,
    /// World transform, column-major.
    pub transform: [f64; 16],
    /// Its charts, a contiguous run of [`LightmapLayout::charts`] starting at `first_chart`.
    pub charts: &'a [Chart],
    /// Global index of its first chart.
    pub first_chart: usize,
    /// The lightmap coordinate of each corner, in the cooked mesh's index order.
    pub corners: &'a [[f32; 2]],
    /// The global chart index of each triangle.
    pub triangle_charts: &'a [u32],
}

/// Validated view over a mapped layout product.
#[derive(Debug)]
pub struct LightmapLayout<'a> {
    meta: LayoutMeta,
    atlases: &'a [Atlas],
    charts: &'a [Chart],
    instances: &'a [Instance],
    corners: &'a [[f32; 2]],
    triangle_charts: &'a [u32],
    names: &'a str,
}

fn inside(inner: TexelRect, outer: TexelRect) -> bool {
    let [x, y, w, h] = inner.map(u64::from);
    let [ox, oy, ow, oh] = outer.map(u64::from);
    x >= ox && y >= oy && x + w <= ox + ow && y + h <= oy + oh
}

impl<'a> LightmapLayout<'a> {
    /// # Errors
    /// Refuses malformed tables, charts outside their atlas or allocation, atlases beyond the
    /// limit, ranges that are not contiguous, and identities that are not in ascending order.
    pub fn open(bytes: &'a [u8]) -> Result<Self, AssetError> {
        let container = Container::parse(bytes, MAGIC)?;
        let meta = *container.one::<LayoutMeta>(tag::META)?;
        let atlases = container.slice::<Atlas>(tag::ATLASES)?;
        let charts = container.slice::<Chart>(tag::CHARTS)?;
        let instances = container.slice::<Instance>(tag::INSTANCES)?;
        let corners = container.slice::<[f32; 2]>(tag::CORNERS)?;
        let triangle_charts = container.slice::<u32>(tag::TRIANGLE_CHARTS)?;
        let names = std::str::from_utf8(container.slice(tag::NAMES)?)
            .map_err(|_| AssetError::Malformed("lightmap layout UTF-8"))?;
        if !meta.texels_per_unit.is_finite()
            || meta.texels_per_unit <= 0.
            || !meta.atlas_limit.is_power_of_two()
            || meta.max_levels == 0
            || meta.padding == 0
        {
            return Err(AssetError::Malformed("lightmap layout settings"));
        }
        for atlas in atlases {
            if atlas.reserved != 0
                || !atlas.width.is_power_of_two()
                || !atlas.height.is_power_of_two()
                || atlas.width > meta.atlas_limit
                || atlas.height > meta.atlas_limit
                || atlas.levels == 0
                || atlas.levels > meta.max_levels
                || (atlas.width.min(atlas.height) >> (atlas.levels - 1)) == 0
            {
                return Err(AssetError::Malformed("lightmap atlas"));
            }
        }
        for chart in charts {
            let Some(atlas) = atlases.get(chart.atlas as usize) else {
                return Err(AssetError::Malformed("lightmap chart atlas"));
            };
            let align = 1_u32.checked_shl(chart.levels.wrapping_sub(1)).unwrap_or(0);
            if chart.levels == 0
                || chart.levels > atlas.levels
                || !chart.allocation.iter().all(|v| v % align == 0)
                || chart.interior[2] < 2
                || chart.interior[3] < 2
                || !inside(chart.allocation, [0, 0, atlas.width, atlas.height])
                || !inside(chart.interior, chart.allocation)
            {
                return Err(AssetError::Malformed("lightmap chart"));
            }
        }
        if corners.len() != triangle_charts.len() * 3
            || !corners
                .iter()
                .flatten()
                .all(|v| v.is_finite() && (0. ..=1.).contains(v))
        {
            return Err(AssetError::Malformed("lightmap corners"));
        }
        let bad = || AssetError::Malformed("lightmap instance");
        let (mut name, mut chart, mut corner) = (0, 0, 0);
        let mut previous = None;
        for instance in instances {
            let id = names.get(name..instance.id_end as usize).ok_or_else(bad)?;
            if id.is_empty() || previous.is_some_and(|previous| id <= previous) {
                return Err(bad());
            }
            previous = Some(id);
            name = instance.id_end as usize;
            if instance.reserved != 0
                || !instance.transform.iter().all(|v| v.is_finite())
                || instance.chart_start as usize != chart
                || instance.chart_end < instance.chart_start
                || instance.corner_start as usize != corner
                || instance.corner_end < instance.corner_start
                || (instance.corner_end - instance.corner_start) % 3 != 0
            {
                return Err(bad());
            }
            chart = instance.chart_end as usize;
            corner = instance.corner_end as usize;
            let triangles = triangle_charts
                .get(instance.corner_start as usize / 3..corner / 3)
                .ok_or_else(bad)?;
            if !triangles
                .iter()
                .all(|c| (instance.chart_start..instance.chart_end).contains(c))
            {
                return Err(bad());
            }
        }
        if name != names.len() || chart != charts.len() || corner != corners.len() {
            return Err(bad());
        }
        Ok(Self {
            meta,
            atlases,
            charts,
            instances,
            corners,
            triangle_charts,
            names,
        })
    }

    /// The settings it was made with.
    pub fn meta(&self) -> &LayoutMeta {
        &self.meta
    }

    /// Its atlases.
    pub fn atlases(&self) -> &'a [Atlas] {
        self.atlases
    }

    /// Every chart, grouped by instance.
    pub fn charts(&self) -> &'a [Chart] {
        self.charts
    }

    /// Instances in ascending identity order.
    pub fn instances(&self) -> impl ExactSizeIterator<Item = LaidOutInstance<'a>> + '_ {
        let mut start = 0;
        self.instances.iter().map(move |instance| {
            let end = instance.id_end as usize;
            let id = &self.names[start..end];
            start = end;
            let corners = instance.corner_start as usize..instance.corner_end as usize;
            LaidOutInstance {
                id,
                mesh: ContentHash::from_bytes(instance.mesh),
                transform: instance.transform,
                charts: &self.charts[instance.chart_start as usize..instance.chart_end as usize],
                first_chart: instance.chart_start as usize,
                triangle_charts: &self.triangle_charts[corners.start / 3..corners.end / 3],
                corners: &self.corners[corners],
            }
        })
    }
}
