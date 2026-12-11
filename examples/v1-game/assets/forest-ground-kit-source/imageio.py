"""Image input and output for the ground-kit recipes, using Blender's bundled Python and NumPy."""
import struct
import zlib

import numpy as np


def load(path):
    """Return the stored 8-bit-equivalent values of an image as float32 rows from the top, RGBA."""
    import bpy

    image = bpy.data.images.load(str(path), check_existing=False)
    image.colorspace_settings.name = 'Non-Color'
    width, height = image.size
    pixels = np.empty(width*height*4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    bpy.data.images.remove(image)
    return pixels.reshape(height, width, 4)[::-1].copy()


def srgb_to_linear(c):
    c = np.clip(c, 0., 1.)
    return np.where(c <= .04045, c/12.92, ((c+.055)/1.055)**2.4)


def linear_to_srgb(c):
    c = np.clip(c, 0., 1.)
    return np.where(c <= .0031308, c*12.92, 1.055*np.power(c, 1/2.4)-.055)


def to_u8(values):
    return np.clip(np.rint(values*255.), 0, 255).astype(np.uint8)


def png(path, rgba, level=6):
    """Write an 8-bit RGBA PNG deterministically."""
    def chunk(tag, data):
        return struct.pack('>I', len(data))+tag+data+struct.pack('>I', zlib.crc32(tag+data))

    h, w, channels = rgba.shape
    assert channels == 4 and rgba.dtype == np.uint8
    rows = np.empty((h, 1+w*4), dtype=np.uint8)
    rows[:, 0] = 0
    rows[:, 1:] = rgba.reshape(h, w*4)
    path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(rows.tobytes(), level))+chunk(b'IEND', b''))
