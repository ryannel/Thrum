# WATERS provenance

This is WATERS's record of what it copied or translated, from where and under what licence, and the one to
keep current. It was first copied from `PROVENANCE.md` in WATERS's working folder,
`.orchestrate/evidence/WATERS/`. The `design-proof/` files it names are kept in that working folder.

M1 copies or translates nothing from Broadsides or any other third-party source.
The CPU map, surface composition and tests were written for Thrum from the approved
[WATERS design](../plans/WATERS/DESIGN.md). The spectrum integrals and regular-wave
closed forms in the tests are independent mathematical oracles. Existing
`thrum-sea-model` evaluators are reused as a workspace dependency; its new helpers
expose band variances and amplitude scaling without changing its physical profile.

M1 adds no third-party dependencies, assets, GPL or share-alike material.

## M12

No file was copied or translated from Broadsides. The shore solver, exposure,
shoaling, section and sheet cut were written for Thrum from the approved design
and its first-party `design-proof/surf_view_proof.py`, `surf_revision_proof.py`
and `surf_cut_proof.py` reproductions. Those files remain the source of the
design examples, not a runtime dependency. New implementation lives in
`crates/thrum-water-model/src/{shore,section,cut,pyramid,surf}.rs`; the corresponding
tests and benchmark use analytic, unnamed geometry. `thrum-sea-model` only gains
a read-only choppiness accessor. No game preset or authored scenery is imported.

The existing permitted MIT/Apache-2.0 `divan = 0.1.21` is reused as a development
dependency for CPU benchmarks. Normal runtime dependencies remain CPU-only and
unchanged. No third-party code or assets, GPL or share-alike material are added.

## Source inventory through the Apple-recipe checkpoint

The source inventory covers `crates/thrum-water-model`, `crates/thrum-water` and
`examples/water`, including checked-in shaders, fixture data and assets. The
import list from Broadsides for these packages is empty. The designs use Broadsides
as comparison evidence, not as the source of the model, water or wave kernels.

| Material | Origin in Thrum |
| --- | --- |
| First water map, surface and spectrum integration | WATERS WP1–WP4. Reuses `thrum-sea-model`, `thrum-sea` and the renderer through workspace dependencies. |
| Seabed, islands, outlet and reflectors | Authored island meshes and fixtures, including `make_island.py`, the channel-island additions in `e62ae3bc7`, and the lens panel in `94b6acaac`. |
| Hull, foam and shallow receivers | Authored geometry and generated meshes and pattern in `make_float.py` and `make_foam_rank.py`. Whitewater's first asset commit is `5c3e68d83`. |
| Rain yard and solved-river fixtures | PUDDLES and RIVERS' first-party work in the same packages. The yard starts at `d158a0227` with `make_rain_yard.py`. The river island starts at `93703381b`. |
| Rock fixture | In-workspace Thrum dry-valley recipe, as named in `examples/water/assets/meshes/rock.gltf`. |
| Apple recipe closeout | Uses `thrum-render`'s existing governor and Apple SDK MetalFX provider. No native replacement for the shared water kernels was attempted or added. |
| WP34 mouth reflection and recent additions | First-party Thrum shaders (`crates/thrum-water/src/optics/mouth.wgsl`, `crates/thrum-water/src/rain_streaks.wgsl`) and river/water tests added through `276718d46c7c`; nothing copied or translated from Broadsides. |

Nothing here adds a third-party asset, GPL code or share-alike material. Registry
dependencies are listed in the [architecture policy](../../.config/architecture.toml)
with their licences and purpose. The initial project-wide document import is tracked
separately in [IMPORT](IMPORT.md).
