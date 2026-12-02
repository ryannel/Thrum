# 6. Run on the Mac and in Chrome

On a Mac, run from the game's folder. The default target is the Mac window.

```sh
thrum run --mac
```

To play in Chrome, add the `wasm32-unknown-unknown` Rust target and install the
matching `wasm-bindgen-cli`. If either is missing the tool prints the
installation command. Open the loopback address the tool prints.

```sh
thrum run --web
```

In the ship template use A/D or the left and right arrow keys. The tool watches
the authored assets and recooks a saved sheet image. Use the same game entry
point to take an offscreen picture of a submitted Mac frame.

```sh
thrum shot frame.png
```
