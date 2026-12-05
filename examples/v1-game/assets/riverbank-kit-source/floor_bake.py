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
)
GRAVEL = (
    (-3.99,-10.65,1.23,1.57,.96), (-3.75,-8.70,1.22,1.6,.95),
    (-3.63,-6.81,1.36,1.28,.97), (-3.10,-4.98,1.33,1.27,.92),
    (-2.54,-3.58,1.21,.87,.82), (-1.42,-2.53,1.06,.58,.64),
    (1.90,-.54,.84,.33,.53), (2.64,-.05,.73,.32,.49),
    (-.89,.59,.79,.59,.50), (.03,1.67,.88,.37,.45),
    (1.64,1.29,.89,.41,.42), (2.38,1.98,.83,.58,.44),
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
    irregular = np.sin(12.9*x+4.4*z)*np.cos(8.7*z-3.9*x)
    grain = np.sin(33.9*x-28.7*z)*np.sin(29.5*z+7.82*x)
    return np.clip((weight-.17) * 1.65 + weight*(.36*irregular + .26*grain), 0, 1)


def png(path, pixels):
    def chunk(tag, data):
        return struct.pack(">I",len(data)) + tag + data + struct.pack(">I",zlib.crc32(tag+data))
    scanlines = b"".join(b"\0" + row.tobytes() for row in pixels)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                     chunk(b"IHDR",struct.pack(">IIBBBBB",WIDTH,HEIGHT,8,2,0,0,0)) +
                     chunk(b"IDAT",zlib.compress(scanlines,4)) + chunk(b"IEND",b""))


def bake(directory, source, floor_tile):
    n = { "floor": 768, "moss": 192, "gravel": 512 }
    size = {"floor": floor_tile, "moss": .45, "gravel": 1.3}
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
            gravel = (fade * deposits(GRAVEL,x,z))[...,None] * (1-moss)
            duff = 1-moss-gravel
            weights = {"floor": duff, "moss": moss, "gravel": gravel}
            if channel == "colour":
                c = sum(w*linear[sample(maps[k],x,z,size[k])] for k,w in weights.items())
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
