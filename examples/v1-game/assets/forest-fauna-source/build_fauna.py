"""Blender 5.2.3 LTS background entrypoint to build editable deer & hawk masters and named clips."""
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import bpy
import numpy as np

from build_deer import build_deer
from build_bird import build_bird


def main():
    argv = sys.argv
    if "--" not in argv:
        raise SystemExit("usage: blender --background --python build_fauna.py -- <output_dir>")
    out_dir = Path(argv[argv.index("--") + 1]).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    deer_info = build_deer(out_dir)
    bird_info = build_bird(out_dir)

    # Contextual wooden perch stump (1.32m tall, 0.14m radius) for the hawk takeoff audition.
    from mesh_utils import reset_scene, add_loft_to_bm, build_part_object
    import math
    reset_scene()
    def make_perch(bm, uv):
        stations = [
            (0.00, 0.22, 0.20),
            (0.18, 0.16, 0.15),
            (0.55, 0.12, 0.115),
            (0.95, 0.11, 0.105),
            (1.28, 0.125, 0.115),
            (1.32, 0.105, 0.10),
        ]
        rings = [
            [((rx * (1.0 + 0.08 * math.sin(3.0 * a + y * 2.0))) * math.cos(a), y,
              (rz * (1.0 + 0.08 * math.cos(3.0 * a - y * 2.0))) * math.sin(a))
             for a in (2.0 * math.pi * j / 12 for j in range(12))]
            for y, rx, rz in stations
        ]
        add_loft_to_bm(bm, rings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)
    build_part_object("perch_stump", make_perch, subsurf_levels=1)
    bpy.ops.export_scene.gltf(
        filepath=str(out_dir / "perch.gltf"),
        export_format="GLTF_SEPARATE",
        export_yup=False,
        export_apply=True,
        export_normals=True,
        export_texcoords=True,
        export_materials="NONE",
        export_draco_mesh_compression_enable=False,
    )

    metrics = {
        "blender": bpy.app.version_string,
        "blender_hash": bpy.app.build_hash.decode("utf-8", "replace"),
        "python": sys.version.split()[0],
        "numpy": np.__version__,
        "deer": deer_info,
        "bird": bird_info,
    }
    (out_dir / "master-metrics.json").write_text(json.dumps(metrics, indent=2) + "\n")
    print(json.dumps(metrics, indent=2))


if __name__ == "__main__":
    main()
