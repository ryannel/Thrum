# Documentation

[The plans folder](plans/STATUS.md) holds the status page, [the vision and scope document](plans/VISION.md), [the module list](plans/ARCHITECTURE.md) and each module's design, plan, log and done-when file. [Design](design/README.md) indexes the
whole engine, contracts and selected initial mechanisms. [Repository layout](REPOSITORY.md) and
[asset lifecycle](ASSET-LIFECYCLE.md) apply to work here. [AI asset tools](asset-tools/README.md) is context for agents that make assets. [Message links](TRANSPORT.md) is the game maker's guide to
`thrum-transport`.

[The game maker's book](sdk/README.md) builds into a static website, its chapters as pages beside their Markdown, the SDK's rustdoc reference and Rockfall and Skylark playable in their chapters, with `python3 scripts/sdk_site.py --out <folder>`; any plain static server hosts the folder, and publishing it is the owner's step. `python3 scripts/sdk_site_proof.py site` and `playable-book` build, scan and play it in Chrome.

[Rain and puddles](sdk/rain.md) covers authoring a sheltered yard, publishing its rain tick and enabling the water capabilities. [Mesh stages](MESH-STAGES.md) explains how to opt in to Metal object and mesh stages for cooked meshes on macOS.
[Paired timing](PAIRED-TIMING.md) says which of two builds draws faster on a named walk, and how to let another program be timed.
[Ray-traced shadows and ambient occlusion](RAY-TRACING.md) covers opting a Mac launch into ray queries, scene requests, fallback behaviour, measured costs and limits.

[Evidence](../.orchestrate/evidence/README.md) contains dated supporting reports, which can be superseded by the
current specifications. [Import provenance](provenance/IMPORT.md) explains source history and hashes.
