// Convert the owner's local comparison GLB into static, per-material proof inputs.
// This is not a family import. Retain the output only in the private control store.
import { createHash } from 'node:crypto';
import { readFile, realpath, writeFile } from 'node:fs/promises';
import { dirname, join, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';

const [libraryArg, output] = process.argv.slice(2);
if (!libraryArg || !output) throw new Error('usage: rejected_control.mjs ASSET_LIBRARY PROOF_SOURCE');
const library = await realpath(libraryArg);
const clearing = join(library, 'factory/environments/clearing-conifers');
const model = join(clearing, 'exports/geometry/fir-mature-secondary-mid.glb');
const decoder = join(library, 'browser/vendor/three/examples/jsm/libs/meshopt_decoder.module.js');
const { MeshoptDecoder } = await import(pathToFileURL(decoder));
await MeshoptDecoder.ready;
const pins = {};
async function pinned(path) {
  path = await realpath(path);
  const local = relative(library, path);
  if (local.startsWith('..')) throw new Error('input leaves the local asset library');
  const bytes = await readFile(path);
  pins[local] = { bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') };
  return bytes;
}

const raw = await pinned(model);
await pinned(decoder);
if (raw.toString('ascii', 0, 4) !== 'glTF' || raw.readUInt32LE(4) !== 2 ||
    raw.readUInt32LE(8) !== raw.length || raw.toString('ascii', 16, 20) !== 'JSON') {
  throw new Error('unexpected rejected control header');
}
const endJson = 20 + raw.readUInt32LE(12);
const doc = JSON.parse(raw.subarray(20, endJson));
const bin = raw.subarray(endJson + 8);
const inputBounds = [];
for (const mesh of doc.meshes) {
  for (const primitive of mesh.primitives) {
    const material = doc.materials[primitive.material];
    const label = `rejected-fir-${primitive.material}`;
    const decoded = [];
    const streams = ['POSITION', 'NORMAL', 'TEXCOORD_0', 'indices'];
    let byteOffset = 0;
    const bufferViews = [];
    const accessors = streams.map((stream, i) => {
      const accessor = doc.accessors[i === 3 ? primitive.indices : primitive.attributes[stream]];
      const { count, byteStride, mode, filter, buffer, byteOffset: start, byteLength: sourceLength } =
        doc.bufferViews[accessor.bufferView].extensions.EXT_meshopt_compression;
      if (buffer !== 0 || count !== accessor.count || accessor.byteOffset || accessor.sparse) {
        throw new Error(`unrecognised control stream ${label}/${stream}`);
      }
      const bytes = Buffer.alloc(count*byteStride);
      MeshoptDecoder.decodeGltfBuffer(bytes, count, byteStride, bin.subarray(start, start + sourceLength),
                                     mode, filter);
      decoded.push(bytes);
      bufferViews.push({ buffer: 0, byteOffset, byteLength: bytes.length });
      byteOffset += bytes.length;
      return { ...accessor, bufferView: i };
    });
    inputBounds.push(accessors[0].max[1]);
    const gltf = {
      asset: { version: '2.0' },
      scenes: [{ nodes: [0] }], scene: 0, nodes: [{ mesh: 0 }],
      meshes: [{ primitives: [{ attributes: { POSITION: 0, NORMAL: 1, TEXCOORD_0: 2 }, indices: 3 }] }],
      buffers: [{ uri: `${label}.bin`, byteLength: byteOffset }], bufferViews, accessors,
    };
    await writeFile(join(output, 'meshes', `${label}.gltf`), JSON.stringify(gltf), { flag: 'wx' });
    await writeFile(join(output, 'meshes', `${label}.bin`), Buffer.concat(decoded), { flag: 'wx' });
    const map = doc.textures[material.pbrMetallicRoughness.baseColorTexture.index].source;
    const colour = resolve(dirname(model), doc.images[map].uri);
    const png = await pinned(colour);
    if (material.alphaMode === 'MASK') {
      // The fixture uses 0.5 alpha. Move the input's measured 0.18 threshold
      // to 0.5 before coverage-preserving cooking. No silhouette dilation.
      const offset = Math.ceil(128-material.alphaCutoff*255);
      execFileSync('ffmpeg', ['-v', 'error', '-i', colour, '-vf', `format=rgba,lutrgb=a=clip(val+${offset}\\,0\\,255)`,
        '-frames:v', '1', '-threads', '1', join(output, 'textures', `${label}.cutout.png`)]);
    } else {
      await writeFile(join(output, 'textures', `${label}.png`), png, { flag: 'wx' });
    }
  }
}
console.log(JSON.stringify({ maximumHeightM: Math.max(...inputBounds), pins }, null, 2));
