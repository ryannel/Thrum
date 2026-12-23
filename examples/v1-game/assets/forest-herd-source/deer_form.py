"""The deer's body as one sculpted form: the masses in the order they lie, then the muscles, bones and
hollows that show through the coat. Positions are the skeleton's rest pose, in metres."""
import bmesh
import bpy
import numpy as np

from form import Field
from sculpt import spline

CELL = 0.0046
FORE_Z, HIND_Z = 0.095, 0.105

# The trunk from rump to breast: x, top, bottom, half width.
TORSO = [
    (-0.604, 0.858, 0.822, 0.012), (-0.596, 0.880, 0.800, 0.036), (-0.565, 0.918, 0.752, 0.076), (-0.500, 0.943, 0.708, 0.112),
    (-0.410, 0.957, 0.680, 0.130), (-0.300, 0.953, 0.660, 0.128), (-0.190, 0.946, 0.632, 0.131),
    (-0.070, 0.941, 0.588, 0.143), (0.060, 0.943, 0.548, 0.146), (0.170, 0.952, 0.528, 0.134),
    (0.265, 0.953, 0.536, 0.112), (0.345, 0.930, 0.580, 0.096), (0.420, 0.882, 0.652, 0.066),
    (0.456, 0.835, 0.705, 0.036), (0.466, 0.790, 0.750, 0.010),
]


def section(x, up):
    """Widest a little below the middle; narrow at the withers and the breastbone, flat over the loin."""
    step = lambda u: np.clip(u, 0, 1) ** 2 * (3 - 2 * np.clip(u, 0, 1))
    withers = 0.36 * step((x - 0.02) / 0.22) * np.clip(up, 0, 1) ** 1.4
    keel = 0.26 * step((x + 0.10) / 0.25) * np.clip(-up, 0, 1) ** 1.6
    loin = -0.10 * step((0.05 - x) / 0.2) * np.clip(up, 0, 1) * np.clip(1 - up, 0, 1) * 4
    return 1 - withers - keel - loin


def flat(rows, z, count):
    """Rows of x, y, long radius, side radius at a depth `z`, resampled along a smooth curve."""
    s = spline(rows, count)
    return np.stack([s[:, 0], s[:, 1], np.full(count, z), np.maximum(s[:, 2], 0.004), np.maximum(s[:, 3], 0.004)], 1)


def body(buck):
    f = Field((-0.66, 0.0, -3 * CELL), (1.0, 1.40, 0.235), CELL)
    trunk = spline([(x, (t + b) / 2, (t - b) / 2, w * (1.03 if buck else 0.98)) for x, t, b, w in TORSO], 90)
    f.loft(trunk, section, 0.03)
    # The neck: deep where it leaves the shoulders, narrow behind the jaw, fuller on the buck.
    k = 1.10 if buck else 0.86
    f.tube(flat([(0.250, 0.800, 0.150, 0.078), (0.345, 0.822, 0.137, 0.074), (0.420, 0.880, 0.112 * k, 0.062 * k),
                 (0.490, 0.965, 0.090 * k, 0.054 * k), (0.548, 1.055, 0.075 * k, 0.048 * k),
                 (0.600, 1.145, 0.063 * k, 0.043 * k), (0.645, 1.222, 0.055, 0.041)], 0.0, 26), 0.055)
    # Skull and face: broad between the eyes, a long lean muzzle, the lower jaw closed against it.
    f.tube(flat([(0.622, 1.252, 0.042, 0.036), (0.652, 1.258, 0.054, 0.046), (0.700, 1.252, 0.056, 0.0525),
                 (0.742, 1.234, 0.047, 0.0485), (0.785, 1.209, 0.0385, 0.0365), (0.835, 1.181, 0.0325, 0.0275),
                 (0.880, 1.157, 0.0275, 0.0235), (0.914, 1.139, 0.0235, 0.0235), (0.934, 1.129, 0.0170, 0.0185)], 0.0, 30), 0.022)
    f.tube(flat([(0.690, 1.187, 0.028, 0.034), (0.745, 1.172, 0.0255, 0.029), (0.805, 1.147, 0.0190, 0.0205),
                 (0.862, 1.1240, 0.0150, 0.0165), (0.900, 1.1090, 0.0125, 0.0145)], 0.0, 18), 0.026)
    f.ellipsoid((0.722, 1.198, 0.030), (0.046, 0.036, 0.021), -0.50, 0.026)  # cheek
    f.ellipsoid((0.785, 1.180, 0.012), (0.050, 0.022, 0.016), -0.50, 0.020)  # the cheek's hollow, filled
    f.ellipsoid((0.722, 1.272, 0.036), (0.034, 0.013, 0.016), -0.38, 0.016)  # brow
    # The shoulder lies flat on the ribs, and the upper arm comes out below it.
    f.ellipsoid((0.268, 0.790, 0.062), (0.090, 0.165, 0.044), -0.34, 0.085)
    f.ellipsoid((0.232, 0.690, 0.074), (0.100, 0.082, 0.045), 0.35, 0.080)
    f.tube(flat([(0.268, 0.700, 0.064, 0.036), (0.284, 0.625, 0.054, 0.034), (0.302, 0.545, 0.037, 0.027),
                 (0.314, 0.475, 0.0255, 0.0205), (0.320, 0.425, 0.0225, 0.0200), (0.324, 0.392, 0.0245, 0.0225),
                 (0.322, 0.360, 0.0215, 0.0200), (0.316, 0.318, 0.0165, 0.0140), (0.314, 0.240, 0.0150, 0.0118),
                 (0.312, 0.165, 0.0148, 0.0118), (0.312, 0.122, 0.0185, 0.0165), (0.316, 0.097, 0.0185, 0.0170),
                 (0.328, 0.068, 0.0155, 0.0170), (0.338, 0.046, 0.0180, 0.0205)], FORE_Z, 40), 0.050)
    # Croup and thigh, then gaskin, the hamstring's cord to the point of hock, and the cannon.
    f.ellipsoid((-0.420, 0.820, 0.066), (0.150, 0.125, 0.062), -0.30, 0.070)
    f.ellipsoid((-0.335, 0.725, 0.082), (0.105, 0.125, 0.052), -0.62, 0.070)
    f.tube(flat([(-0.440, 0.800, 0.118, 0.046), (-0.418, 0.715, 0.122, 0.050), (-0.375, 0.630, 0.094, 0.043),
                 (-0.372, 0.560, 0.062, 0.033), (-0.402, 0.505, 0.041, 0.0245), (-0.436, 0.460, 0.0285, 0.0185),
                 (-0.456, 0.420, 0.0250, 0.0185), (-0.456, 0.375, 0.0215, 0.0165), (-0.446, 0.310, 0.0168, 0.0130),
                 (-0.434, 0.225, 0.0158, 0.0124), (-0.422, 0.155, 0.0160, 0.0126), (-0.416, 0.120, 0.0195, 0.0170),
                 (-0.411, 0.095, 0.0190, 0.0175), (-0.400, 0.068, 0.0160, 0.0175), (-0.391, 0.046, 0.0185, 0.0205)],
                HIND_Z, 46), 0.040)
    f.tube(flat([(-0.452, 0.630, 0.026, 0.018), (-0.452, 0.550, 0.0170, 0.0115), (-0.468, 0.485, 0.0140, 0.0105),
                 (-0.475, 0.440, 0.0135, 0.0110)], HIND_Z, 14), 0.034)
    relief(f, buck)
    return f


def relief(f, buck):
    r = f.raise_
    side = (0.035, 0.5)
    # Shoulder: the blade's spine with a hollow either side, the point of the shoulder, triceps and elbow.
    r((0.222, 0.915), (0.318, 0.765), 0.0204, 0.0046, side)
    r((0.262, 0.925), (0.360, 0.790), 0.0240, -0.0040, side)
    r((0.170, 0.880), (0.262, 0.760), 0.0264, -0.0031, side)
    r((0.352, 0.735), (0.340, 0.700), 0.0360, 0.0053, side)
    r((0.190, 0.745), (0.235, 0.675), 0.0552, 0.0056, side)
    r((0.222, 0.612), (0.236, 0.622), 0.0228, 0.0056, side)
    r((0.300, 0.725), (0.262, 0.640), 0.0168, -0.0037, side)
    r((0.108, 0.830), (0.140, 0.630), 0.0288, -0.0046, side)
    r((0.300, 0.610), (0.312, 0.500), 0.012, 0.0030, side)
    # Ribs, faint, and the hollow of the flank before the hip.
    for i in range(6):
        x = -0.135 + 0.044 * i
        r((x + 0.020, 0.855), (x - 0.012, 0.640), 0.0130, 0.0012, side)
    f.sink((-0.215, 0.812, 0.120), (0.070, 0.075, 0.060), 0.0115)
    r((-0.300, 0.905), (-0.280, 0.898), 0.0312, 0.0059, side)
    r((-0.245, 0.650), (-0.130, 0.628), 0.0312, 0.0037, side)
    # Haunch: quadriceps, the groove behind it, biceps femoris, and the hamstring line below the tail.
    r((-0.285, 0.850), (-0.245, 0.655), 0.0408, 0.0050, side)
    r((-0.352, 0.880), (-0.312, 0.640), 0.0204, -0.0042, side)
    r((-0.425, 0.860), (-0.372, 0.620), 0.0432, 0.0043, side)
    r((-0.505, 0.840), (-0.452, 0.600), 0.0180, -0.0038, side)
    r((-0.545, 0.800), (-0.490, 0.640), 0.0288, 0.0031, side)
    r((-0.418, 0.560), (-0.458, 0.490), 0.011, -0.0045, (0.09, 0.5))
    # Carpus and hock are bone under skin; a line parts the tendons from each cannon.
    for (x, y), (u, v), z in (((0.316, 0.330), (0.311, 0.150), FORE_Z), ((-0.452, 0.350), (-0.424, 0.155), HIND_Z)):
        r((x - 0.0055, y), (u - 0.0055, v), 0.0040, -0.0026, side)
    r((0.338, 0.408), (0.340, 0.385), 0.012, 0.0030, side)
    r((0.305, 0.392), (0.303, 0.380), 0.010, 0.0030, side)
    # The neck's long muscle over the windpipe, with the vein's groove between, and where it meets the shoulder.
    r((0.335, 0.780), (0.612, 1.170), 0.030, 0.0055, (0.018, 0.5))
    r((0.415, 0.760), (0.640, 1.130), 0.013, -0.0060, (0.016, 0.5))
    r((0.310, 0.930), (0.400, 0.735), 0.024, -0.0040, side)
    r((0.330, 0.960), (0.560, 1.180), 0.022, -0.0035, (0.016, 0.5))
    # Head: jaw line, cheekbone, the gland before the eye, nostril and mouth.
    r((0.676, 1.168), (0.660, 1.215), 0.012, 0.0040, (0.012, 0.5))
    r((0.700, 1.232), (0.800, 1.182), 0.010, 0.0034, (0.016, 0.5))
    r((0.758, 1.234), (0.778, 1.222), 0.008, -0.0040, (0.018, 0.5))
    r((0.740, 1.190), (0.840, 1.140), 0.010, -0.0028, (0.012, 0.5))
    f.sink((0.735, 1.2540, 0.0560), (0.0170, 0.0130, 0.0120), 0.0080)
    f.sink((0.9235, 1.1375, 0.0195), (0.0075, 0.0050, 0.0070), 0.0060)
    r((0.920, 1.1110), (0.820, 1.1360), 0.0032, -0.0038, (-1, 0.5))


def mesh(name, buck, faces):
    """The body as an object of about `faces` triangles, and the field it came from."""
    f = body(buck)
    points, quads = f.mesh()
    data = bpy.data.meshes.new(name)
    data.from_pydata(points.tolist(), [], quads.tolist())
    whole = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(whole)
    smooth = whole.modifiers.new("Smooth", "SMOOTH")
    smooth.factor, smooth.iterations = 0.5, 2
    fewer = whole.modifiers.new("Decimate", "DECIMATE")
    fewer.ratio = faces / (2 * len(quads))
    done = bpy.data.meshes.new_from_object(whole.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    whole.modifiers.clear()
    whole.data = done
    bpy.data.meshes.remove(data)
    b = bmesh.new()
    b.from_mesh(done)
    b.verts.ensure_lookup_table()
    left, islands = set(range(len(b.verts))), []
    while left:
        stack = [min(left)]
        left.discard(stack[0])
        for i in stack:
            for e in b.verts[i].link_edges:
                j = e.other_vert(b.verts[i]).index
                if j in left:
                    left.discard(j)
                    stack.append(j)
        islands.append(stack)
    islands.sort(key=len)
    bmesh.ops.delete(b, geom=[b.verts[i] for part in islands[:-1] for i in part], context="VERTS")
    b.to_mesh(done)
    b.free()
    return whole, f
