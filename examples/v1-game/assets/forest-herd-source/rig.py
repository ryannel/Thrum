"""Quaternion, curve and leg maths for the herd's rigs. Plain Python: the motion needs no Blender.

Frame: right-handed, +X forward, +Y up, +Z to the animal's right, metres. Quaternions are XYZW.
"""
import bisect
import math

IDENT_Q = (0.0, 0.0, 0.0, 1.0)
ONE_S = (1.0, 1.0, 1.0)
X, Y, Z = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)


def add(a, b):
    return tuple(p + q for p, q in zip(a, b))


def sub(a, b):
    return tuple(p - q for p, q in zip(a, b))


def mul(a, k):
    return tuple(p * k for p in a)


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    n = math.sqrt(dot(a, a))
    return tuple(p / n for p in a)


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz)


def qinv(q):
    return (-q[0], -q[1], -q[2], q[3])


def qrot(q, v):
    x, y, z, w = q
    t = mul(cross((x, y, z), v), 2.0)
    return add(add(v, mul(t, w)), cross((x, y, z), t))


def turn(axis, angle):
    s = math.sin(angle / 2)
    return (axis[0] * s, axis[1] * s, axis[2] * s, math.cos(angle / 2))


def pyr(pitch=0.0, yaw=0.0, roll=0.0):
    """Yaw about up, then pitch (nose up positive), then roll about forward."""
    return qmul(qmul(turn(Y, yaw), turn(Z, pitch)), turn(X, roll))


def qbasis(x, y, z):
    """The rotation whose columns are the orthonormal `x`, `y`, `z`."""
    m00, m10, m20 = x
    m01, m11, m21 = y
    m02, m12, m22 = z
    t = m00 + m11 + m22
    if t > 0:
        k = math.sqrt(t + 1) * 2
        q = ((m21 - m12) / k, (m02 - m20) / k, (m10 - m01) / k, k / 4)
    elif m00 > m11 and m00 > m22:
        k = math.sqrt(1 + m00 - m11 - m22) * 2
        q = (k / 4, (m01 + m10) / k, (m02 + m20) / k, (m21 - m12) / k)
    elif m11 > m22:
        k = math.sqrt(1 + m11 - m00 - m22) * 2
        q = ((m01 + m10) / k, k / 4, (m12 + m21) / k, (m02 - m20) / k)
    else:
        k = math.sqrt(1 + m22 - m00 - m11) * 2
        q = ((m02 + m20) / k, (m12 + m21) / k, k / 4, (m10 - m01) / k)
    return unit(q)


def slerp(a, b, t):
    d = dot(a, b)
    if d < 0:
        b, d = mul(b, -1), -d
    if d > 0.9995:
        return unit(tuple(p + t * (q - p) for p, q in zip(a, b)))
    th = math.acos(min(1.0, d))
    return unit(add(mul(a, math.sin((1 - t) * th)), mul(b, math.sin(t * th))))


def lerp(a, b, t):
    return a + (b - a) * t


def smooth(u):
    u = max(0.0, min(1.0, u))
    return u * u * u * (u * (6 * u - 15) + 10)


def ease(t, a, b):
    """0 before `a`, 1 after `b`, smooth between."""
    return smooth((t - a) / (b - a))


def bump(u, centre, width):
    """A smooth bump of height one at `centre`, zero `width` away."""
    d = abs(u - centre) / width
    return math.cos(d * math.pi / 2) ** 2 if d < 1 else 0.0


def track(*keys):
    """A monotone cubic through `(time, value)` keys: no overshoot, still at both ends."""
    ts = [k[0] for k in keys]
    vs = [k[1] for k in keys]
    n = len(keys)
    h = [ts[i + 1] - ts[i] for i in range(n - 1)]
    d = [(vs[i + 1] - vs[i]) / h[i] for i in range(n - 1)]
    m = [0.0] * n
    for i in range(1, n - 1):
        if d[i - 1] * d[i] > 0:
            w1, w2 = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i])

    def at(t):
        if t <= ts[0]:
            return vs[0]
        if t >= ts[-1]:
            return vs[-1]
        i = bisect.bisect_right(ts, t) - 1
        u = (t - ts[i]) / h[i]
        a, b = u * u * (3 - 2 * u), u * (1 - u) ** 2
        c = u * u * (u - 1)
        return vs[i] * (1 - a) + vs[i + 1] * a + h[i] * (m[i] * b + m[i + 1] * c)
    return at


def soft_limit(d, most, softness=0.006):
    """`d`, bending over smoothly to stay under `most`."""
    e = (d - most) / softness
    return d - softness * (math.log1p(math.exp(e)) if e < 40 else e)


class Skeleton:
    """Joints, parent first, given by their rest positions in the model: every rest rotation is none."""

    def __init__(self, joints):
        self.names = [name for name, _, _ in joints]
        self.index = {name: i for i, name in enumerate(self.names)}
        self.world = [at for _, _, at in joints]
        self.parents = [None if parent is None else self.index[parent] for _, parent, _ in joints]
        self.offsets = [at if p is None else sub(at, self.world[p])
                        for at, p in zip(self.world, self.parents)]

    def source(self):
        return [dict(name=n, parent=p, rest=[list(o), list(IDENT_Q), list(ONE_S)])
                for n, p, o in zip(self.names, self.parents, self.offsets)]


class Pose:
    """A pose built parent first; joints not set keep their rest."""

    def __init__(self, skeleton):
        self.skeleton = skeleton
        self.t = list(skeleton.offsets)
        self.q = [IDENT_Q] * len(skeleton.names)
        self.s = [ONE_S] * len(skeleton.names)

    def set(self, name, rotation=None, shift=None, scale=None):
        i = self.skeleton.index[name]
        if rotation is not None:
            self.q[i] = rotation
        if shift is not None:
            self.t[i] = add(self.skeleton.offsets[i], shift)
        if scale is not None:
            self.s[i] = scale

    def world(self, name):
        """Position and rotation of a joint in the model. No joint with children is scaled."""
        i = self.skeleton.index[name]
        chain = []
        while i is not None:
            chain.append(i)
            i = self.skeleton.parents[i]
        p, q = (0.0, 0.0, 0.0), IDENT_Q
        for i in reversed(chain):
            p, q = add(p, qrot(q, self.t[i])), qmul(q, self.q[i])
        return p, q

    def aim(self, name, rotation):
        """Turn a joint to `rotation` in the model."""
        parent = self.skeleton.parents[self.skeleton.index[name]]
        above = self.world(self.skeleton.names[parent])[1]
        self.set(name, unit(qmul(qinv(above), rotation)))

    def frame(self):
        return [[list(t), list(q), list(s)] for t, q, s in zip(self.t, self.q, self.s)]


def plane(direction, forward):
    """The frame of a leg that hangs along `direction` and bends towards `forward`."""
    up = mul(direction, -1)
    side = unit(cross(direction, forward))
    return qbasis(cross(up, side), up, side)


def angle(v):
    """How far `v`, in a leg's plane, swings forward of straight down."""
    return math.atan2(v[0], -v[1])
