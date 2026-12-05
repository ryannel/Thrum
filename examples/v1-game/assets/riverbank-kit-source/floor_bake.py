"""Blender Python authoring step: bake the ground layers into one continuous material."""

from pathlib import Path
import struct
import subprocess
import sys
import zlib

import numpy as np

# UV0 frame of bank-floor-close, at exactly the same vertices as the adjoining soil.
X0, X1, Z0, Z1 = -7., 7., -13., 4.
WIDTH = HEIGHT = 3072

# Melt the licensed materials into each other with mid-scale irregular edges.
MOSS = (
    (-3.00,-1.62,1.14,.72,.72), (-2.47,-2.08,.72,.58,.68),
    (-3.86,.95,1.22,.71,.64), (-1.35,-1.60,.95,.48,.42),
    (-.48,-2.86,1.22,.83,.65), (.55,-1.10,.63,.36,.51),
    (1.42,-.50,.90,.38,.72), (2.37,-.40,1.04,.52,.79),
    (3.23,-1.55,1.12,.90,.86), (4.05,-3.18,1.37,1.07,.75),
    (3.80,.70,.70,.84,.59), (-4.2,-4.0,1.3,1.54,.74),
    (3.2,-6.7,1.66,1.44,.72), (4.4,-9.6,2.1,1.65,.69),
    (-2.70,.48,.74,.56,.79), (-2.11,1.24,.90,.48,.60),
    (2.92,.74,.81,.62,.73), (3.10,1.48,.70,.52,.64),
)
GRAVEL = (
    (-3.99,-10.65,1.23,1.57,.96), (-3.75,-8.70,1.22,1.6,.95),
    (-3.63,-6.81,1.36,1.28,.97), (-3.10,-4.98,1.33,1.27,.92),
    (-2.54,-3.58,1.21,.87,.82), (-1.42,-2.53,1.06,.58,.64),
    (1.90,-.54,.84,.33,.53), (2.64,-.05,.73,.32,.49),
    (-1.90,.37,.81,.60,.67), (-1.15,.88,.83,.53,.73),
    (-.48,.63,.74,.50,.70), (.03,.52,.79,.41,.58),
    (1.60,.70,.96,.49,.59), (2.43,.57,.89,.56,.61), (3.00,.38,.80,.62,.55),
)

# Duff and trapped leaf litter follow the prop aprons and the inside runnel rim.
DUFF = (
    (-2.23,.43,.98,.69,.97), (-1.30,.65,1.02,.58,1.0), (-.55,.18,.98,.58,.91),
    (.63,.50,1.11,.61,.84), (1.59,.48,.96,.58,1.0), (2.65,.42,.99,.67,.95),
    (3.40,.17,.81,.56,.81), (2.10,-1.16,1.1,.60,.83), (-2.97,-1.01,1.12,.66,.85),
    (-3.21,-2.62,1.19,.92,.78), (-2.75,-3.84,1.45,.85,.82),
    (-2.96,-5.56,1.40,1.18,.79), (-3.72,-7.60,1.47,1.86,.75),
    (-3.37,1.79,1.38,.67,.77), (3.53,1.34,1.12,.66,.77),
    (-1.80,1.72,.80,.62,.67), (-.32,2.50,1.41,.63,.69),
    (-4.8,2.04,1.40,1.74,.65), (3.26,2.65,1.28,.86,.61),
    (2.70,2.47,1.57,1.15,.84), (4.28,1.59,1.18,1.77,.85),
    (-.14,2.96,2.14,.86,.78), (-3.82,-2.36,1.40,1.79,.81),
    (-3.02,1.07,1.43,1.24,.94), (-1.84,.93,.92,.72,.92),
    (-.56,1.57,1.34,.66,.92), (1.69,1.46,1.44,.95,.92),
    (2.31,.91,1.57,.96,.96), (3.17,.54,1.36,.71,.99),
    (3.38,-2.28,1.47,.76,.98), (1.19,-3.18,1.46,.98,.89),
    (-.70,-2.44,1.19,1.27,.79), (2.71,-2.80,1.62,1.34,.83),
    (4.67,-4.17,1.58,2.37,.93), (4.07,-8.34,2.03,1.96,.89),
)



def scan(path, n):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-f", "image2", "-c:v", "mjpeg",
        "-i", path, "-vf", f"scale={n}:{n}:flags=area", "-frames:v", "1",
        "-threads", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
    ])
    return np.frombuffer(raw, dtype=np.uint8).reshape((n, n, 3))


def sample(image, x, z, metres):
    n = len(image)
    # Buffer row zero is UV v=0, as in the direct ground material.
    return image[np.floor((-z % metres) * n / metres).astype(np.int32),
                 np.floor((x % metres) * n / metres).astype(np.int32)]


def extent_fade(x, z):
    d = np.minimum(np.minimum(x-X0, X1-x), np.minimum(z-Z0, Z1-z))
    t = np.clip(d/.9, 0, 1)
    return t*t*(3-2*t)


def deposits(centres, x, z):
    weight = np.zeros_like(x+z)
    for cx, cz, rx, rz, richness in centres:
        dist2 = ((x-cx)/rx)**2 + ((z-cz)/rz)**2
        weight = np.maximum(weight, richness * np.exp(-dist2))
    irregular = .69*np.sin(12.9*x+4.4*z)*np.cos(8.7*z-3.9*x)
    irregular += .58*np.sin(5.77*x+4.4*z)*np.cos(5.03*z-3.9*x)
    grain = np.sin(33.9*x-28.7*z)*np.sin(29.5*z+7.82*x)
    return np.clip((weight-.15) * 1.83 + weight*(.61*irregular + .24*grain), 0, 1)


def png(path, pixels):
    def chunk(tag, data):
        return struct.pack(">I",len(data)) + tag + data + struct.pack(">I",zlib.crc32(tag+data))
    scanlines = b"".join(b"\0" + row.tobytes() for row in pixels)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                     chunk(b"IHDR",struct.pack(">IIBBBBB",WIDTH,HEIGHT,8,2,0,0,0)) +
                     chunk(b"IDAT",zlib.compress(scanlines,4)) + chunk(b"IEND",b""))


def bake(directory, source, floor_tile):
    n = {"floor": 768, "moss": 192, "gravel": 512, "leaf": 1024}
    size = {"floor": floor_tile, "moss": .45, "gravel": 1.3, "leaf": 3.0}
    x = (X0 + (np.arange(WIDTH,dtype=np.float32)+.5)*(X1-X0)/WIDTH)[None,:]
    rows = (Z1 - (np.arange(HEIGHT,dtype=np.float32)+.5)*(Z1-Z0)/HEIGHT)[:,None]
    srgb = np.arange(256,dtype=np.float32) / 255
    linear = np.where(srgb <= .04045, srgb / 12.92, ((srgb + .055)/1.055)**2.4)
    for channel in ("colour", "normal"):
        maps = {key: scan(directory / f"{key}_{channel}", n[key]) for key in size}
        pixels = np.empty((HEIGHT,WIDTH,3), dtype=np.uint8)
        for begin in range(0,HEIGHT,64):
            z = rows[begin:begin+64]
            fade = extent_fade(x,z)
            moss = (fade * deposits(MOSS,x,z))[...,None]
            moss *= .84
            gravel = (fade * deposits(GRAVEL,x,z))[...,None] * (1-moss)
            residual = 1-moss-gravel
            leaf = (fade * deposits(DUFF,x,z))[...,None] * residual
            weights = {"floor": residual-leaf, "moss": moss, "gravel": gravel, "leaf": leaf}
            if channel == "colour":
                c = sum(w*linear[sample(maps[k],x,z,size[k])] for k,w in weights.items()
                        if k != "leaf")
                # Grade scanned foliage as damp, settled litter rather than freshly fallen leaves.
                c += leaf * linear[sample(maps["leaf"],x,z,size["leaf"])] * np.array(
                    [.48,.57,.60],dtype=np.float32)
                c = np.where(c<.0031308,12.92*c,1.055*c**(1/2.4)-.055)
            else:
                c = sum(w*(sample(maps[k],x,z,size[k]).astype(np.float32)/127.5-1)
                        for k,w in weights.items())
                c = c/np.maximum(np.linalg.norm(c,axis=2,keepdims=True),.001)*.5+.5
            pixels[begin:begin+64] = np.rint(np.clip(c,0,1)*255).astype(np.uint8)
        linear_tag = ".linear" if channel == "normal" else ""
        png(source / f"floor-close-{channel}{linear_tag}.png", pixels)


if __name__ == "__main__":
    inputs, destination, tile = sys.argv[sys.argv.index("--")+1:]
    bake(Path(inputs),Path(destination),float(tile))
