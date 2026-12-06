#!/usr/bin/env python3
"""Restore, cook and atomically select the forest bank delivery in local staging."""

import argparse
import hashlib
import json
import math
import random
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import zlib

import loose_floor

HERE = Path(__file__).resolve().parent
TARGETS = ("mac-metal", "chrome-webgpu")


def read(path):
    return json.loads(path.read_text())


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def identity(path):
    data = path.read_bytes()
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


class Refused(ValueError):
    """A kit cannot replace the accepted selector."""


def admit(library, selected, candidate, directory):
    if set(candidate) != set(selected):
        raise Refused("candidate does not name the complete input closure")
    paths = {}
    for role, record in candidate.items():
        trusted = selected[role]
        if record["licence"] != "CC0-1.0":
            raise Refused(f"{role}: insufficient redistribution rights")
        if record != trusted:
            raise Refused(f"{role}: not the cleared input for this recipe")
        path = (library / record["path"]).resolve()
        if not path.is_relative_to(library):
            raise Refused(f"{role}: outside the source root")
        try:
            actual = identity(path)
        except FileNotFoundError as error:
            raise Refused(f"{role}: missing dependency") from error
        if actual != record["identity"]:
            raise Refused(f"{role}: substituted bytes (size or SHA-256)")
        # Cook only a staged copy and check it too, not the live library path.
        dest = directory / role
        shutil.copyfile(path, dest)
        if identity(dest) != actual:
            raise Refused(f"{role}: changed during staging")
        paths[role] = dest
    return paths


def vectors(doc, data, accessor, fmt):
    a = doc["accessors"][accessor]
    view = doc["bufferViews"][a["bufferView"]]
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size)
    offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    return [struct.unpack_from(fmt, data, offset + i * stride) for i in range(a["count"])]


def mesh(source, name, positions, normals, uv, indices):
    """Emit the cooker subset of glTF, with only mesh data and one external buffer."""
    data = bytearray()
    accessors = []
    views = []
    for fmt, values, ty, code in (
        ("<3f", positions, "VEC3", 5126), ("<3f", normals, "VEC3", 5126),
        ("<2f", uv, "VEC2", 5126), ("<I", indices, "SCALAR", 5125),
    ):
        begin = len(data)
        for value in values:
            data.extend(struct.pack(fmt, *value))
        views.append({"buffer": 0, "byteOffset": begin, "byteLength": len(data) - begin})
        accessors.append({"bufferView": len(views) - 1, "componentType": code,
                          "count": len(values), "type": ty})
    # Compute accessor bounds from the rounded f32 positions actually stored.
    coordinates = list(zip(*struct.iter_unpack("<3f", data[:views[0]["byteLength"]])))
    accessors[0].update(min=[min(axis) for axis in coordinates], max=[max(axis) for axis in coordinates])
    (source / f"{name}.bin").write_bytes(data)
    write(source / f"{name}.gltf", {
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}], "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3,
        }]}],
        "buffers": [{"uri": f"{name}.bin", "byteLength": len(data)}],
        "bufferViews": views, "accessors": accessors,
    })
    return {"min_m": accessors[0]["min"], "max_m": accessors[0]["max"],
            "triangles": len(indices) // 3}


def prop(source, name, doc, data, matrix, seat):
    primitive, = doc["meshes"][0]["primitives"]
    outputs = {}
    for semantic in ("POSITION", "NORMAL"):
        rows = vectors(doc, data, primitive["attributes"][semantic], "<3f")
        outputs[semantic] = [tuple(sum(a * b for a, b in zip(row, point)) for row in matrix)
                             for point in rows]
    positions = outputs["POSITION"]
    # Preserve the baked horizontal pivot for rock-a. The source log is not
    # centred after rotation, so use its footprint centre.
    if name == "bank-deadwood":
        axes = list(zip(*positions))
        cx, cz = [(min(axes[i]) + max(axes[i])) / 2 for i in (0, 2)]
        base = min(axes[1])
    else:
        cx = cz = base = 0.0
    positions = [(x-cx, y-base-seat, z-cz) for x, y, z in positions]
    attributes = primitive["attributes"]
    indices = primitive["indices"]
    fmt = {5123: "<H", 5125: "<I"}[doc["accessors"][indices]["componentType"]]
    return mesh(source, name, positions, outputs["NORMAL"],
                vectors(doc, data, attributes["TEXCOORD_0"], "<2f"),
                vectors(doc, data, indices, fmt))


def floor_height(x, z):
    # A shoulder behind two level placements. The runnel bends out of frame.
    bend = -1.5 + 2.8 * math.sin(0.13 * z)
    distance = abs(x - bend)
    rim = max(0, -z - 4.0) / 5
    bed = -0.9 * math.exp(-(distance / 2.0) ** 2)
    shoulder = 2.4 * (1 - math.exp(-((x - bend) / 5.3) ** 2))
    far_bank = 4.2 * math.exp(-((z + 32) / 12) ** 2)
    texture = 0.14 * math.sin(x * 1.1 + z * 0.6) + 0.1 * math.cos(z * 1.8 - x * 0.7)
    rough = min(max(abs(x) - 3.8, -z - 1.8, z - 1.5, 0), 1)
    relief = 0.013 * math.sin(5.1*x + 4.7*z) * math.cos(8.7*z - 3.1*x)
    # A shallow bar of accumulated sediment bears the heavy end of the log.
    # It does not lift the placement point at (1.75, -.44).
    bank_drift = .164 * math.exp(-((x-3.01)/.89)**2 - ((z+.38)/.46)**2)
    edge = min(max((x-2.00)/.58,0),1)
    bank_drift *= edge*edge*(3-2*edge)
    # Eroded ribs carry the small-scale relief across the runnel margin. Hold
    # each placement pivot, while allowing irregular relief around the footprint.
    at_rock = math.hypot(x + 1.42, z + .7)
    at_log = math.hypot(x - 1.75, z + .44)
    ribs = math.sin(3.21*x + 2.92*z + 1.19*math.sin(1.7*z))
    ribs *= math.sin(2.85*z - 1.38*x) * .049
    ribs += math.cos(8.15*x - 3.75*z) * math.sin(5.1*z + 3.7*x) * .014
    # Attenuate within an entire mesh cell of either pivot, so interpolation
    # through the triangulated ground also places exactly at y=0.
    around = min(max((min(at_rock, at_log)-.33)/.47, 0), 1)
    return (min(rim, 1) * (bed + shoulder + far_bank)
            + rough * (texture + relief) + bank_drift + around*around*ribs)


def up_normal(x, z):
    dx = (floor_height(x + 0.01, z) - floor_height(x - 0.01, z)) / 0.02
    dz = (floor_height(x, z + 0.01) - floor_height(x, z - 0.01)) / 0.02
    length = math.sqrt(dx*dx + dz*dz + 1)
    return (-dx/length, 1/length, -dz/length)


def floor(source, tile_m):
    # One near sheet and surrounding soil share exact boundary positions.
    x0, z0, step, nx, nz = -28, -44, 0.25, 225, 209
    result = {}
    uvs = {
        "bank-floor": lambda x,z: (x/tile_m, -z/tile_m),
        "bank-floor-close": lambda x,z: ((x+7)/14, (4-z)/17),
    }
    for name, uv_at in uvs.items():
        positions, normals, uv, indices = [], [], [], []
        vertices = {}
        def vertex(i,j):
            idx = vertices.get((i,j))
            if idx is None:
                x, z = x0+i*step, z0+j*step
                idx = vertices[i,j] = len(positions)
                positions.append((x, floor_height(x,z), z))
                normals.append(up_normal(x,z))
                uv.append(uv_at(x,z))
            return idx
        for j in range(nz-1):
            z = z0+j*step
            for i in range(nx-1):
                x = x0+i*step
                close = -7 <= x < 7 and -13 <= z < 4
                if close != (name == "bank-floor-close"):
                    continue
                a,b,c,d = vertex(i,j),vertex(i,j+1),vertex(i+1,j),vertex(i+1,j+1)
                indices.extend((v,) for v in (a,b,c,c,b,d))
        result[name] = mesh(source,name,positions,normals,uv,indices)
    return result


def close_floor_surface(x, z):
    """Height of the actual 25 cm floor triangles, not the pre-mesh surface."""
    x0 = math.floor(x*4)/4
    z0 = math.floor(z*4)/4
    u, v = (x-x0)*4, (z-z0)*4
    b = floor_height(x0, z0+.25)
    c = floor_height(x0+.25, z0)
    if u+v <= 1:
        return (1-u-v)*floor_height(x0, z0) + v*b + u*c
    d = floor_height(x0+.25, z0+.25)
    return (u+v-1)*d + (1-u)*b + (1-v)*c


def loose_bank_floor(source):
    colours = bytes(channel for colour in loose_floor.PIGMENTS for channel in colour)
    def chunk(tag, data):
        return struct.pack(">I",len(data)) + tag + data + struct.pack(">I",zlib.crc32(tag+data))
    (source / "floor-loose-colour.png").write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR",struct.pack(">IIBBBBB",len(loose_floor.PIGMENTS),4,8,2,0,0,0))
        + chunk(b"IDAT",zlib.compress((b"\0"+colours)*4)) + chunk(b"IEND",b""))
    return mesh(source, "bank-floor-loose", *loose_floor.render_mesh(close_floor_surface))


def stand_context(source):
    """Trunks and woody roots frame the proof shot. Not part of either prop."""
    rng = random.Random(12)
    positions, normals, uv, indices = [], [], [], []
    locations = [
        (-4.65,-2.82,.38,10.5), (5.6,-4.0,.39,10), (-5.9,-6.1,.34,12),
        (4.15,-7.4,.28,10), (6.2,-9.6,.47,15), (-3.5,-11,.38,16),
        (-6.6,-14,.59,17), (1.45,-11.5,.51,12), (1.1,-15,.37,11),
        (-1.6,-18,.32,10), (8,-16,.53,14), (-9,-17,.45,15),
    ]
    for row in range(3):
        for col in range(12):
            locations.append((-15+2.8*col+rng.uniform(-1.3,1.3),
                              -20-6.1*row+rng.uniform(-2.2,2.2),
                              rng.uniform(.21,.56), rng.uniform(10,18)))
    segments = 14
    for x, z, radius, height in locations:
        origin = len(positions)
        ground = floor_height(x, z)
        phase = rng.uniform(0, math.tau)
        u0, v0 = rng.random(), rng.random()
        lean_x, lean_z = rng.uniform(-.45,.45), rng.uniform(-.32,.32)
        for level, taper in ((-.3, 1.95), (.03, 1.48), (.39, 1.12),
                             (1.25, .92), (.37*height,.78), (.64*height,.55),
                             (.85*height,.30), (height,.045)):
            for side in range(segments+1):
                angle = math.tau*side/segments
                a = angle + phase
                corrugation = 1+.17*math.sin(5*a)+.08*math.cos(3*a+level)
                distance = radius*taper*corrugation
                nx, nz = math.cos(a), math.sin(a)
                px = x + nx*distance + lean_x*max(0,level)/height
                pz = z + nz*distance + lean_z*max(0,level)/height
                y = floor_height(px,pz)+level if level < .1 else ground+level
                positions.append((px, y, pz))
                normals.append((nx, 0, nz))
                uv.append((u0 + radius*angle, v0 + level*.68))
        for ring in range(7):
            for side in range(segments):
                a = origin + ring*(segments+1) + side
                b = a + segments + 1
                indices.extend((v,) for v in (a, b, a+1, a+1, b, b+1))
    return mesh(source, "bank-stand-context", positions, normals, uv, indices)


def stones(source):
    """Partly buried gravel accents, clustered by the wet channel and prop contacts."""
    rng = random.Random(3351)
    positions, normals, uv, indices = [], [], [], []
    for px,pz,rx,rz,count in (
        (-3.70,-7.2,1.10,2.4,120), (-2.51,-4.02,1.05,1.13,100),
        (-1.7,-2.95,.94,.52,48), (-.94,-.85,.54,.73,54),
        (1.84,.22,1.12,.51,115), (3.05,.28,.80,.45,69),
        (.48,.69,.87,.71,47), (-2.32,.42,1.01,.92,72),
        (-1.42,.82,1.05,.81,52), (-.87,1.32,.91,.84,30),
        (2.0,1.32,.73,.77,24), (3.56,1.20,.85,.86,37),
    ):
        for _ in range(count):
            angle = rng.uniform(0,math.tau)
            distance = rng.random()**.5
            x = px + rx*distance*math.cos(angle)
            z = pz + rz*distance*math.sin(angle)
            y = floor_height(x,z)
            size = rng.uniform(.011,.09)**1.24
            if rng.random() < .05:
                size *= 1.8
            r = size*rng.uniform(.65,1.8)
            h = size*rng.uniform(.45,.83)
            rotation = rng.uniform(0,math.tau)
            u,v = rng.random(),rng.random()
            origin = len(positions)
            sides = 6
            for level, taper in ((-.62,1),(.1,1.09),(.67,.75),(1.0,.13)):
                for side in range(sides):
                    a = rotation+math.tau*side/sides
                    nx,nz = math.cos(a),math.sin(a)
                    distortion = 1+.17*math.sin(3*a+rotation)
                    positions.append((x+nx*r*taper*distortion,y+h*level,z+nz*size*taper*distortion))
                    normals.append((nx*.6,.8,nz*.6) if level < 1 else (0,1,0))
                    uv.append((u + nx*size*.14,v + nz*size*.14))
            for ring in range(3):
                for side in range(sides):
                    a = origin+ring*sides+side
                    b = origin+ring*sides+(side+1)%sides
                    indices.extend((i,) for i in (a,a+sides,b,b,a+sides,b+sides))
            top = origin+3*sides
            for k in range(1,sides-1):
                indices.extend((i,) for i in (top,top+k+1,top+k))
    return mesh(source, "bank-gravel-scatter", positions, normals, uv, indices)


def litter(source):
    """Weathered bark flakes and a few small broken shoots along the log apron."""
    rng = random.Random(1601)
    positions, normals, uv, indices = [], [], [], []
    for _ in range(330):
        x = rng.uniform(-.55,3.75)
        z = rng.uniform(-1.12,1.10)
        if z > .26 + .52*rng.random() and rng.random() < .72:
            continue
        if x < .20 or x > 3.40:
            if rng.random() < .60:
                continue
        angle = rng.uniform(-.67,.67) if rng.random() < .75 else rng.uniform(0,math.tau)
        dx,dz = math.cos(angle),math.sin(angle)
        long = rng.uniform(.013,.083)
        short = rng.uniform(.18,.63)*long
        if rng.random() < .035:
            long *= 2.9
            short *= .8
        u,v = rng.uniform(.2,.8),rng.uniform(.2,.8)
        start = len(positions)
        for a,b,off in ((-1,-.28,-.005),(.26,-1,.008),(1,-.38,-.005),
                        (.8,.34,.006),(-.39,1,.004),(-.63,.69,-.005),(0,0,.014)):
            px,pz=x+dx*a*long-dz*b*short,z+dz*a*long+dx*b*short
            positions.append((px, floor_height(px,pz)+off,pz))
            normals.append(up_normal(px,pz))
            uv.append((u+long*a*.84,v+short*b*.57))
        for k in range(6):
            indices.extend((idx,) for idx in (start+k,start+6,start+(k+1)%6))
    return mesh(source, "bank-litter-context", positions, normals, uv, indices)


def ground_cover(source):
    """Small clumps of compound fronds and fine grasses, in the audition only."""
    rng = random.Random(231)
    positions, normals, uv, indices = [], [], [], []

    def leaf(a, b, width, colour):
        x, y, z = a
        dx, dz = b[0]-x, b[2]-z
        length = max(math.hypot(dx,dz), .001)
        wx, wz = -dz*width/length, dx*width/length
        m = [(k+l)/2 for k,l in zip(a,b)]
        corners = [a, (m[0]+wx,m[1],m[2]+wz), b, (m[0]-wx,m[1],m[2]-wz)]
        start = len(positions)
        positions.extend((*corners, (m[0],m[1]+width*.22,m[2])))
        normals.extend([(0,1,0)]*5)
        uv.extend([((colour+.5)/8,.5)]*5)
        for j in range(4):
            i, k, c = start+j, start+(j+1)%4, start+4
            indices.extend((v,) for v in (i,k,c,i,c,k))

    ferns = [(-3.75,1.25),(-3.15,-1.62),(-2.78,-1.78),(-2.98,-2.16),
             (-.54,-2.18),(.05,-2.58),(2.62,-1.66),(3.10,-1.82),
             (3.57,-1.98),(3.95,.28),(4.13,.14),(4.46,-3.6),(-2.2,-4.88)]
    ferns.extend([(-4.4,-5.7),(-3.2,-8.06),(-2.2,-6.42),(-1.88,-4.4),
                  (1.83,-5.4),(2.03,-5.9),(2.96,-6.42),(3.86,-7),
                  (4.49,-7.2),(3.22,-9.78),(2.17,-10.1),(-1.48,-9.8)])
    for x,z in ferns:
        base = floor_height(x,z)
        size = rng.uniform(.26,.64)
        phase = rng.uniform(0,math.tau)
        for j in range(rng.randrange(5,9)):
            a = phase + 2.4*j
            dx, dz = math.cos(a), math.sin(a)
            length = size * rng.uniform(.5,1.15)
            height = length * rng.uniform(.46,.79)
            colour = rng.randrange(3)
            for k in range(1,11):
                t = k/11
                y = base + height*math.sin(t*1.95)
                sx, sz = x+dx*t*length, z+dz*t*length
                w = (.22+.20*math.sin(t*math.pi)) * length * (1-t)**.65
                for sign in (-1,1):
                    end = (sx+dx*w*.44+dz*sign*w, y+w*.24, sz+dz*w*.44-dx*sign*w)
                    leaf((sx,y,sz),end,w*.22,colour)
            leaf((x+dx*.87*length,base+height*.99,z+dz*.87*length),
                 (x+dx*length,base+height*.93,z+dz*length),length*.027,colour)
    tufts = [(-3.4,.85),(-3.5,1.14),(-3.3,-1.7),(-1.3,-2.6),(-.8,-3.5),
             (.4,-1.15),(1.05,-1.32),(2.65,-1.24),(2.77,-1.48),
             (3.8,-.25),(3.62,.45),(4.25,.25),(-2.76,-4.0),(2.9,-4.15)]
    for _ in range(160):
        x,z = rng.uniform(-5.4,5.2),rng.uniform(-13,2.4)
        weight = .4+.27*math.sin(1.7*x-.67*z)+.27*math.cos(1.41*z+.53*x)
        if rng.random() < weight and (z < -2 or abs(x) > 2.8 or (z > .3 and x >= -.2)):
            tufts.append((x,z))
    for px,pz in tufts:
        for _ in range(rng.randrange(15,27)):
            x, z = px + rng.uniform(-.24,.24), pz + rng.uniform(-.18,.18)
            y = floor_height(x,z)
            angle, length = rng.uniform(0,math.tau), rng.uniform(.065,.24)
            dx, dz = math.cos(angle),math.sin(angle)
            mid = (x+dx*length*.38,y+length*.63,z+dz*length*.38)
            end = (x+dx*length*.83,y+length*.83,z+dz*length*.83)
            pigment = rng.randrange(3,8)
            leaf((x,y,z),mid,rng.uniform(.003,.008),pigment)
            leaf(mid,end,rng.uniform(.003,.007),pigment)

    # Tile-friendly tiny opaque palette. Each leaf holds one pigment.
    colours = bytes((57,81,39, 67,89,44, 75,93,42, 84,89,42,
                     102,108,58, 122,105,66, 104,89,53, 141,121,73))
    def chunk(tag, data):
        return struct.pack(">I",len(data)) + tag + data + struct.pack(">I",zlib.crc32(tag+data))
    (source / "ground-cover-colour.png").write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR",struct.pack(">IIBBBBB",8,4,8,2,0,0,0))
        + chunk(b"IDAT",zlib.compress((b"\0"+colours)*4)) + chunk(b"IEND",b""))
    return mesh(source, "bank-ground-cover", positions, normals, uv, indices)


def unpack_glb(path):
    blob = path.read_bytes()
    size, tag = struct.unpack_from("<I4s", blob, 12)
    start = 20 + size
    length, bin_tag = struct.unpack_from("<I4s", blob, start)
    if blob[:4] != b"glTF" or tag != b"JSON" or bin_tag != b"BIN\0":
        raise Refused("unexpected library source container")
    return json.loads(blob[20:start]), blob[start+8:start+8+length]


def scanned_branches(source, paths):
    scans = [unpack_glb(paths[f"branch_{variant}"]) for variant in "ab"]
    positions, normals, uv, indices = [], [], [], []
    # Snapped to the floor, with varied orientations following the channel or log.
    layout = [
        (-3.38,.83,.78,1.1), (-2.70,.47,.54,.87), (-1.68,1.50,.64,-.25),
        (-1.11,.84,.27,1.24), (-.40,.89,.49,.79), (-.10,-1.21,.68,-.54),
        (.43,-.14,.42,1.65), (1.18,.43,.70,1.31), (1.26,.62,.34,1.28),
        (2.31,.10,.53,1.45), (2.53,.47,.48,.92), (2.81,.61,.41,.8),
        (3.40,.23,.69,1.42), (3.17,.82,.39,.85), (3.70,1.06,.31,-.42),
        (4.38,-1.4,.58,1.1), (3.84,-2.62,.59,1.26), (-3.4,-3.76,.49,0.2),
        (-4.2,-4.88,.50,-.11), (-3.5,-6.27,.69,.27), (-2.9,-6.79,.81,.19),
        (-4.05,-10,.85,.27), (-2.9,-9.6,.59,-.44), (3.7,-8.6,.60,1.2),
    ]
    for j,(x,z,scale,angle) in enumerate(layout):
        doc,data = scans[j%2]
        prim, = doc["meshes"][0]["primitives"]
        attrs = prim["attributes"]
        authored = vectors(doc,data,attrs["POSITION"],"<3f")
        normal = vectors(doc,data,attrs["NORMAL"],"<3f")
        uv0 = vectors(doc,data,attrs["TEXCOORD_0"],"<2f")
        begin = len(positions)
        base = min(v[1] for v in authored)
        co,si = math.cos(angle),math.sin(angle)
        for (u,y,v),(nx,ny,nz),tex in zip(authored,normal,uv0,strict=True):
            px,pz=x+scale*(co*u+si*v),z+scale*(co*v-si*u)
            positions.append((px, floor_height(px,pz)+(y-base)*scale-.019,pz))
            normals.append((co*nx+si*nz,ny,co*nz-si*nx))
            uv.append(tex)
        acc = prim["indices"]
        fmt = {5123:"<H",5125:"<I"}[doc["accessors"][acc]["componentType"]]
        indices.extend((begin+i,) for i, in vectors(doc,data,acc,fmt))
    return mesh(source, "bank-branches-context", positions,normals,uv,indices)


def author(paths, source, recipe):
    rock, rock_data = unpack_glb(paths["rock_mesh"])
    wood = read(paths["deadwood_mesh"])
    matrix = read(paths["deadwood_rest"])["rotationRows"]
    stats = {
        "floor": floor(source, recipe["floor_tile_m"]),
        "floor_loose": loose_bank_floor(source),
        "audition_stand": stand_context(source),
        "audition_ground_cover": ground_cover(source),
        "audition_gravel": stones(source),
        "audition_litter": litter(source),
        "audition_branches": scanned_branches(source, paths),
        "rock": prop(source, "bank-rock", rock, rock_data,
                     ((1, 0, 0), (0, 1, 0), (0, 0, 1)), recipe["rock_seating_m"]),
        "deadwood": prop(source, "bank-deadwood", wood, paths["deadwood_buffer"].read_bytes(),
                         matrix, recipe["deadwood_seating_m"]),
    }
    subprocess.run(["/opt/homebrew/bin/blender", "--background", "--python-exit-code", "1",
                    "--python", HERE / "floor_bake.py", "--", paths["floor_colour"].parent,
                    source, str(recipe["floor_tile_m"])], check=True, stdout=subprocess.DEVNULL)
    for role in ("floor", "rock", "deadwood", "branch"):
        for channel in ("colour", "normal"):
            suffix = ".linear" if channel == "normal" else ""
            original = paths[f"{role}_{channel}"]
            name = f"{role}-{channel}{suffix}"
            if role in ("floor", "rock"):
                shutil.copyfile(original, source / f"{name}.jpg")
            else:
                filtering = "scale=1024:1024:flags=area"
                if (role, channel) == ("deadwood", "colour"):
                    filtering += ",eq=gamma=1.28:contrast=1.10:saturation=0.87"
                subprocess.run(["ffmpeg", "-v", "error", "-f", "image2", "-c:v", "mjpeg",
                                "-i", original, "-vf", filtering,
                                "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24",
                                source / f"{name}.png"], check=True)
    return stats


def closure(directory):
    return {p.relative_to(directory).as_posix(): identity(p)
            for p in sorted(directory.rglob("*")) if p.is_file()}


def read_publication(store, cooker):
    # Use the runtime decoder for the HEAD format/check and manifest generation,
    # including for retained stores. The receipt is deliberately epoch-independent.
    result = subprocess.run([cooker, "read-publication", store], capture_output=True, text=True)
    if result.returncode:
        raise Refused(f"unreadable cooked publication at {store}: {result.stderr.strip()}")
    generation, root, entries = result.stdout.split()
    return {"generation": int(generation), "root": root, "manifest_entries": int(entries)}


def cooked(store, cooker):
    publication = read_publication(store, cooker)
    if publication["generation"] != 1:
        raise Refused("not a clean generation-1 publication")
    root = publication["root"]
    products = closure(store / "cas")
    if f"{root[:2]}/{root}" not in products:
        raise Refused("cooked manifest missing")
    return {"generation": 1, "root": root, "cas": products}


def publish(library, staging, cooker, candidate=None, *, trial=False):
    recipe = read(HERE / "kit.json")
    selected = recipe["inputs"]
    staging.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".candidate-", dir=staging) as temp:
        workspace = Path(temp)
        inputs = workspace / "inputs"
        delivery = workspace / "delivery"
        source = delivery / "source"
        store = delivery / "store"
        inputs.mkdir()
        source.mkdir(parents=True)
        paths = admit(library, selected, selected if candidate is None else candidate, inputs)
        stats = author(paths, source, recipe)
        result = subprocess.run([cooker, "cook", source, store], capture_output=True, text=True)
        if result.returncode or "generation 1" not in result.stdout or not (store / "HEAD").exists():
            raise Refused(f"cooker did not publish the kit: {result.stdout}{result.stderr}")
        products = cooked(store, cooker)
        record = {"source": closure(source), "cooked": products, "geometry": stats}
        if trial:
            delivery.rename(staging / "audition-candidate")
            return record
        if record != read(HERE / "delivery.json"):
            raise Refused("staged source or cooked products differ from the selected exact delivery")
        root = products["root"]
        deliveries = staging / "deliveries"
        deliveries.mkdir(exist_ok=True)
        destination = deliveries / root
        if destination.exists():
            if (cooked(destination / "store", cooker) != products
                    or closure(destination / "source") != record["source"]):
                raise Refused("existing accepted delivery is not usable")
        else:
            delivery.rename(destination)
        # One atomic pointer selects both hosts. Never edit a known-good store in place.
        selector = workspace / "accepted.json"
        write(selector, {target: {"root": root, "generation": 1, "profile_policy": "device",
                                  "store": f"deliveries/{root}/store"} for target in TARGETS})
        selector.replace(staging / "accepted.json")
        return read(staging / "accepted.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, required=True)
    parser.add_argument("--staging", type=Path, required=True)
    parser.add_argument("--cooker", type=Path, default=Path("target/release/thrum-cook"))
    parser.add_argument("--candidate-inputs", type=Path)
    parser.add_argument("--trial", action="store_true", help="retain a candidate for audition, without switching either pin")
    args = parser.parse_args()
    try:
        result = publish(args.library.resolve(), args.staging.resolve(), args.cooker.resolve(),
                         read(args.candidate_inputs) if args.candidate_inputs else None, trial=args.trial)
    except Refused as error:
        parser.exit(1, f"Refused: {error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
