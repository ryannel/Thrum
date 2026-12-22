"""Blender entry: build the buck, the hind and the hawk, their coats, rigs and editable masters.

blender --background --factory-startup --threads 1 --python build_herd.py -- <output folder>
"""
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import bpy  # noqa: E402
import numpy as np  # noqa: E402

import deer_motion  # noqa: E402
import deer_skin  # noqa: E402
import glade  # noqa: E402
import hawk_motion  # noqa: E402
import hawk_skin  # noqa: E402
import sculpt  # noqa: E402

COAT = 2048


def rig_source(path, motion, frames):
    names = motion.SKELETON.names
    source = motion.rig(lambda n: dict(joints=names, duration=motion.CLIPS[n][1], poses=sculpt.rounded(frames[n])))
    path.write_text(json.dumps(source, separators=(",", ":")))


def main():
    out = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
    source = out / "source" / "herd"
    source.mkdir(parents=True)
    metrics = dict(blender=bpy.app.version_string, blender_hash=bpy.app.build_hash.decode(),
                   python=sys.version.split()[0], numpy=np.__version__)
    deer = {name: deer_motion.frames(name) for name in deer_motion.CLIPS}
    hawk = {name: hawk_motion.frames(name) for name in hawk_motion.CLIPS}
    sculpt.reset_scene()
    skins = []
    for name, buck in (("deer", True), ("hind", False)):
        skin = deer_skin.skin(name, buck)
        coat = source / f"{name}-coat.png"
        skin.paint(coat, COAT, deer_skin.coat(buck))
        # Both skins name the same joints at the same rest, so both bind to the one skeleton.
        metrics[name] = sculpt.write_source(source / f"{name}.thanim", deer_motion.SKELETON.source(), skin,
                                            deer_motion.CLIPS["idle"][1], deer["idle"])
        skins.append((skin, coat))
    rig_source(source / "deer.thloco", deer_motion, deer)
    sculpt.save_master(out / "deer_master.blend", "deer", deer_motion.SKELETON.source(), skins,
                       {n: (deer_motion.CLIPS[n][1], deer[n]) for n in deer})
    sculpt.reset_scene()
    skin, colour = hawk_skin.skin()
    coat = source / "hawk-coat.png"
    skin.paint(coat, COAT, colour)
    metrics["hawk"] = sculpt.write_source(source / "hawk.thanim", hawk_motion.SKELETON.source(), skin,
                                          hawk_motion.CLIPS["perched"][1], hawk["perched"])
    rig_source(source / "hawk.thloco", hawk_motion, hawk)
    sculpt.save_master(out / "hawk_master.blend", "hawk", hawk_motion.SKELETON.source(), [(skin, coat)],
                       {n: (hawk_motion.CLIPS[n][1], hawk[n]) for n in hawk})
    glade.build(out / "source" / "glade")
    (out / "metrics.json").write_text(json.dumps(metrics, indent=2) + "\n")


if __name__ == "__main__":
    main()
