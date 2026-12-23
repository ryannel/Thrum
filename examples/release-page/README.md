# Ring of stones

The test scene of the [release page](../../docs/plans/PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page-wp5). It opens through a
`create_game_scene` of its own, waits for a data file before its first picture, asks for later files after it, and
brings an HTML file of its own words with one control. `scripts/check_release_page.mjs` builds its release folder from
[release/release.json](release/release.json). `./dev scene examples/release-page` opens the same ring on the Mac.

The mesh and texture are byte-for-byte copies of the [starter](../starter/README.md)'s, whose README gives their
provenance.
