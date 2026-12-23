"""Restore the herd delivery from this repository into a fresh folder and hold it to its pins.

Needs Blender and the cooker, and no credential or outside library.
"""
import argparse
import json
from pathlib import Path
import subprocess

from verify_herd import HERE, TARGETS, audit, require, sha256

SOURCES = ("herd.json", "rig.py", "deer_motion.py", "hawk_motion.py", "sculpt.py", "form.py", "deer_form.py",
           "deer_skin.py", "hawk_skin.py", "glade.py", "build_herd.py", "verify_herd.py", "restore.py")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--blender", default="blender")
    cli.add_argument("--cooker", type=Path, required=True)
    cli.add_argument("--target", choices=TARGETS, required=True)
    cli.add_argument("--output", type=Path, required=True)
    cli.add_argument("--candidate", action="store_true", help="write the receipt without holding it to herd-pins.json")
    args = cli.parse_args()
    folder = args.output.resolve()
    require(not folder.exists(), f"{folder} exists already")
    folder.mkdir(parents=True)
    delivery = folder / "delivery"
    subprocess.run([args.blender, "--background", "--factory-startup", "--threads", "1", "--python-exit-code", "1",
                    "--python", str(HERE / "build_herd.py"), "--", str(delivery)],
                   check=True, stdout=(folder / "blender.log").open("w"), stderr=subprocess.STDOUT)
    store = folder / "store"
    subprocess.run([str(args.cooker.resolve()), "cook", str(delivery / "source"), str(store)], check=True)
    receipt = audit(store, args.target)
    receipt["tools"] = json.loads((delivery / "metrics.json").read_text())
    receipt["sources"] = {name: sha256(HERE / name) for name in SOURCES}
    (folder / "restore.json").write_text(json.dumps(receipt, indent=2) + "\n")
    if not args.candidate:
        pins = json.loads((HERE / "herd-pins.json").read_text())
        require(receipt["generation_root"] == pins["targets"][args.target], "the generation root is not the pinned one")
        for key in ("products", "sources"):
            for name, value in receipt[key].items():
                require(pins[key].get(name) == value, f"{key} {name} is not the pinned one")
    print(f"PASS {args.target} {receipt['generation_root']}")


if __name__ == "__main__":
    main()
