# thrum-cook

An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.

Use the `.linear.png` infix for data textures such as a plant's wind mask. Use
`.cutout.png` for sRGB foliage colour whose alpha will be tested at 0.5. The cutout
recipe keeps each smaller mip as close as possible to the base level's fraction
of covered texels. Ordinary colour and data texture mips are unchanged.

## One-shot cook result, version 1

Run `thrum-cook cook <source> <store> [--final] --json`. Read stdout as one
UTF-8 JSON object, including on a nonzero exit. Diagnostics go to stderr.
Treat missing or malformed output, an unsupported version or an inconsistent
exit code as a failure. Without `--json` the command prints its text report.

An unchanged successful cook exits 0.

```json
{"version":1,"status":"success","failed":[],"refused":[],"notes":[],"published":null}
```

A partial cook publishes an edit while keeping the last good product for a
broken asset. It exits 1. For example, a small texture may also be refused by
two profiles while its portable product publishes.

```json
{
  "version": 1,
  "status": "partial",
  "failed": [{"asset":"sky","reason":"invalid PNG signature"}],
  "refused": [
    {"asset":"icon","profile":"desktop-bc","reason":"width below one block"},
    {"asset":"icon","profile":"apple-astc","reason":"width below one block"}
  ],
  "notes": [
    {"asset":"meshes/crate","note":"map #0.normal is left out: its image crate-normal.png is missing"}
  ],
  "published": {
    "generation": 2,
    "manifest": "a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4"
  }
}
```

- `failed` and `refused` are arrays. Each entry names a logical asset and
  gives a human-readable reason. A refusal also names the profile and alone
  leaves the cook successful.
- `notes` names what a cooked model asks for and Thrum leaves out, such as blended
  alpha, or an image that is missing or was never readable. A note leaves the cook
  successful. An image that breaks after it has cooked is in `failed`, and its last
  good texture stays published.
- `published` identifies only this cycle's new generation (an unsigned integer)
  and manifest content hash (64 hexadecimal digits). It is null when the
  manifest did not change, even if the store has a HEAD.
- With no failures, `status` is `success` whether or not a publication occurred.
  With failures it is `partial` for a new publication and `failed` otherwise.
  Both failure outcomes exit 1. A command error before a report is available
  exits nonzero and may produce no JSON.
