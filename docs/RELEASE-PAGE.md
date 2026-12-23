# The release page

A release page shows one Thrum scene to a visitor: a picture at once, the size of the download, a start button,
progress, the scene with its quality choice, and a film where the scene can't run. `thrum-cook release-folder` writes
the page and the scene as static files that any host can serve, under any path.
[The design](plans/PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page-wp5) says why it works this way.

## Make a release folder

```sh
./dev scene examples/water --web     # builds the scene and cooks its store; stop it once it prints SCENE_URL
target/release/thrum-cook release-folder \
  tests/fixtures/platform-runtime-web/water/release.json \
  target/scenes/water-scene/web out/water --store target/scenes/water-scene/store
```

The arguments are the description, the folder with the scene's bound Wasm and scripts, and the folder to write. A
project outside this repository passes what its own build made, and needs no Thrum checkout beside it. An earlier release
folder at the output is replaced; a folder that holds
anything else, such as a file you added, is refused. The command prints the bytes the start
needs and the most that may follow.

The host needs to send `.wasm` as `application/wasm` and an `ETag` or a lifetime. Every file but `index.html` keeps one
content under its name, so those may be cached for a year.

## The description

A JSON file. Paths are relative to it, except the scripts and the Wasm, which are names in the bound folder.

| Field | What it is |
|---|---|
| `title`, `poster`, `film` | The page's title, its first picture and the short film shown where the scene can't run |
| `launch` | Launch parameters the scene reads from the page's address, such as `{"wake": "calm"}` |
| `entry`, `wasm` | The script the page opens and the Wasm. The defaults are what `./dev scene` binds: `scene.js`, `scene_bg.wasm` |
| `scripts` | Other scripts the entry imports or the scene loads, such as a worker |
| `data` | The scene's own files: their `folder`, those the first picture waits for (`start`) and those that may follow (`later`) |
| `quality` | The `control` that holds the quality presets, by its key, and the `recommended` choice. The page reads the choices from the control |
| `words` | An `html` file shown beneath the scene from the first load, and a `script` for it |

The words' HTML may bring styles of its own and lie over the scene. Its script exports a default function, which the page
calls with the first picture as `words(page, { element, canvas, bindControls })`. `page` is the scene's page object.
The [ring of stones](../examples/release-page/README.md) has one.

## A change of quality

The first time a machine runs a preset, its GPU can take many seconds to prepare it, and the page stands still meanwhile.
So the page first shows that the quality is changing, then asks the scene, and says so when the GPU has finished pictures
made with the new preset. A change made through `page.edit_control` in the scene's words is announced the same way.

## A scene with an entry of its own

A scene registered with `thrum_app::sky::run` needs only a description. A scene that fetches data of its own exports
`create_game_scene(canvas, store, files)`: the canvas, the address of the store's publication and the address of its data
folder, which ends in `/`. It

- reads its store with `thrum_app::web::read_exported_store`, and passes that to `thrum_app::sky::use_store` if it
  builds a `SkyGame` with cooked meshes;
- sets the canvas's pixel size itself, if the size the page gave it at the start isn't the one it wants;
- returns a page object with the calls `export_page_methods!` writes. `first_picture` says when the poster may lift. A
  game whose content arrives after it is prepared answers `Game::content_drawn` until that content is drawn;
- doesn't throw for a later file that fails to arrive.

## Check it

`node --test scripts/test_release_page.mjs` runs the page's own logic with no browser. `node scripts/check_release_page.mjs`
opens three release folders in hardware Chrome and checks what each visit downloads.
`node scripts/record_release_page.mjs --built <folder>` records what a visitor sees, and with `--pictures <scene>` takes a
scene's poster and film.
