# NAVIGATION provenance

`crates/thrum-nav` ports the method of Recast and Detour (recastnavigation,
<https://github.com/recastnavigation/recastnavigation>) to the portable rules profile. The port is
written fresh in Rust for this repository against the profile's `Number`, with every loop over spans,
regions, contours and polygons in a fixed order, and is an altered version of that software in the
zlib licence's sense:

- `raster.rs`: Recast's triangle rasterisation (`rasterizeTri` with `dividePoly`), on global cell
  coordinates; boxes are this repository's own fold to one solid span per column.
- `field.rs`: span merging (`rcAddSpan`), the walkable filters, the compact heightfield's connections and
  the chamfer distance erosion (`rcErodeWalkableArea`).
- `region.rs`: monotone partitioning with border regions (`rcBuildRegionsMonotone`) and the removal of
  small regions.
- `contour.rs`: contour walking and simplification (`rcBuildContours`, `simplifyContour`), with an added
  rule that keeps a raw point where an outer edge's ends lie on one side of the tile.
- `poly.rs`: ear-clipping triangulation, convex merging and polygon adjacency (`rcBuildPolyMesh`); portal
  marking reads the contour's border-region flag.
- `query.rs`: Detour's A* over polygons with edge-midpoint costs (`findPath`), the string-pulling funnel
  (`findStraightPath`), the nearest point (`findNearestPoly`), wall segments (`getPolyWallSegments`)
  and the tile portals (`connectExtLinks`).

No source file was copied. The tile byte form, the tile input, generations, the queue, the tests, the
levels and the conformance runner (`examples/nav-run`, `scripts/nav_conformance.py`) are this
repository's own. The cell-size comparison that fixed the fraction of the radius is described in the
module log.

Recast and Detour are distributed under the zlib licence:

> Copyright (c) 2009 Mikko Mononen memon@inside.org
>
> This software is provided 'as-is', without any express or implied warranty. In no event will the
> authors be held liable for any damages arising from the use of this software.
>
> Permission is granted to anyone to use this software for any purpose, including commercial
> applications, and to alter it and redistribute it freely, subject to the following restrictions:
>
> 1. The origin of this software must not be misrepresented; you must not claim that you wrote the
>    original software. If you use this software in a product, an acknowledgment in the product
>    documentation would be appreciated but is not required.
> 2. Altered source versions must be plainly marked as such, and must not be misrepresented as being
>    the original software.
> 3. This notice may not be removed or altered from any source distribution.
