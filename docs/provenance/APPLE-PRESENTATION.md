# Apple presentation provenance

## wgpu-hal

The Metal stage record loader uses the published wgpu-hal 30.0.1 crate, licensed under MIT or Apache-2.0.
The crate records upstream revision `40f4a34ebaf56f9a046231f54125ad046239d3f3`. The release archive SHA-256 is
`b6b7fb58561a792bc237628ba0792e332de418fefe145f13b5ed8201e6d52f58`.
The repository keeps the release with its licenses intact under `vendor/wgpu-hal-30.0.1`.
Thrum's changes are kept beside the copy, one patch for each, so they can be reviewed and reapplied:

- [Stage records](../../vendor/wgpu-hal-patches/0001-metal-stage-records.patch) give passthrough stages the same
  reflection data as WGSL stages.
- [Pipeline archives](../../vendor/wgpu-hal-patches/0002-metal-pipeline-archive.patch) back wgpu's pipeline cache with
  Metal binary archives.
- [Compile together](../../vendor/wgpu-hal-patches/0003-metal-compile-together.patch) compiles the pipelines of one
  preparation on worker threads. Metal runs a compile for each thread that waits for one, so sixteen shaders that take
  3.2 s one after another take 0.5 s on an M3 Max. The workers have the priority of work that a person waits for. While
  the Mac built other things, a game with weather first started in 5 to 7 s with it and in 11 to 21 s without.

wgpu-core carries [a patch of its own](../../vendor/wgpu-core-patches/0001-metal-cache-header.patch). wgpu-types and Naga
are as published.

wgpu carries [one line](../../vendor/wgpu-patches/0001-web-occlusion-queries.patch): its web backend left out a render
pass's `occlusion_query_set`, so Chrome refused every pass with such a query. Asking what drew a pixel uses them.

raw-window-metal 1.1.0, which wgpu-hal draws a window through, is kept the same way for
[one line](../../vendor/raw-window-metal-patches/0001-own-class-name.patch): its Objective-C class has a name of the
engine's own. A program's classes share one set of names, so a Mac game that brings wgpu for itself would otherwise have
two of one name, which the linker warns of and link-time optimisation refuses. Its license is MIT or Apache-2.0.

Run `python3 scripts/apple_presentation.py wgpu-pin` to verify the copy against the retained crates.io release and patches.
