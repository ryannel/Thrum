"""Clean local restore of the FOREST-ASSETS WP3 deer & hawk delivery into a fresh staging directory."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess

from verify_fauna import TARGETS, audit_store, require, sha256

HERE = Path(__file__).resolve().parent
CLEARING_CONTEXT = (
    "floor.gltf", "floor.bin",
    "bank.gltf", "bank.bin",
    "pine.gltf", "pine.bin",
    "tuft.gltf", "tuft.bin",
    "soil.png", "white.png",
)
FAUNA_STAGED = (
    "deer.thanim", "deer_idle.thanim", "deer_walk.thanim", "deer_drink.thanim",
    "deer_coat.png", "deer_coat_normal.linear.png",
    "bird.thanim", "bird_takeoff.thanim", "bird_flap.thanim", "bird_glide.thanim",
    "bird_plumage.png", "bird_plumage_normal.linear.png",
    "perch.gltf", "perch.bin",
)
EDITABLE_SOURCES = (
    "fauna.json",
    "mesh_utils.py",
    "build_deer.py",
    "build_bird.py",
    "build_fauna.py",
    "verify_fauna.py",
    "restore.py",
)


def stage_and_cook(folder: Path, generated: Path, repo_root: Path, cooker: Path) -> Path:
    source = folder / "source"
    source.mkdir(parents=True, exist_ok=False)
    clearing_assets = repo_root / "examples" / "clearing" / "assets"
    for name in CLEARING_CONTEXT:
        src = clearing_assets / name
        require(src.is_file(), f"missing clearing context asset {src}")
        shutil.copyfile(src, source / name)
    for name in FAUNA_STAGED:
        src = generated / name
        require(src.is_file(), f"missing generated fauna asset {src}")
        shutil.copyfile(src, source / name)

    store = folder / "store"
    subprocess.run([str(cooker.resolve()), "cook", str(source), str(store)], check=True)
    return store


def restore(args):
    folder = args.output.resolve()
    require(not folder.exists(), f"staging directory already exists: {folder}")
    folder.mkdir(parents=True)
    generated = folder / "delivery"

    subprocess.run(
        [
            args.blender,
            "--background",
            "--factory-startup",
            "--threads",
            "1",
            "--python-exit-code",
            "1",
            "--python",
            str(HERE / "build_fauna.py"),
            "--",
            str(generated),
        ],
        check=True,
    )

    store = stage_and_cook(folder, generated, args.repo.resolve(), args.cooker.resolve())
    receipt = audit_store(store, generated, args.target)
    receipt["editable_sources"] = {
        name: {"bytes": (HERE / name).stat().st_size, "sha256": sha256(HERE / name)}
        for name in EDITABLE_SOURCES
    }
    receipt["master_metrics"] = json.loads((generated / "master-metrics.json").read_text())
    receipt["retained_masters"] = {
        name: {"bytes": (generated / name).stat().st_size, "sha256": sha256(generated / name)}
        for name in ("deer_master.blend", "deer.gltf", "deer.bin", "bird_master.blend", "bird.gltf", "bird.bin")
    }

    serialized = json.dumps(receipt, indent=2) + "\n"
    pins_path = HERE / "fauna-pins.json"
    if not args.candidate:
        reference = json.loads(pins_path.read_text())
        expected = {
            "target": args.target,
            **reference["targets"][args.target],
            **reference["portable_delivery"],
        }
        # Compare deterministic cooked products, metrics, editable sources, and generation root
        actual = json.loads(serialized)
        for key in ("target", "audition_generation_1", "metrics", "products", "rights_clearance", "editable_sources"):
            require(actual[key] == expected[key], f"clean restore mismatch on {key}")

    (folder / "restore.json").write_text(serialized)
    print(f"PASS {args.target}: {receipt['audition_generation_1']}")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--blender", default="/opt/homebrew/bin/blender")
    cli.add_argument("--cooker", type=Path, required=True)
    cli.add_argument("--repo", type=Path, default=Path("."))
    cli.add_argument("--target", choices=TARGETS, required=True)
    cli.add_argument("--output", type=Path, required=True)
    cli.add_argument("--candidate", action="store_true", help="write receipt without enforcing fauna-pins.json")
    restore(cli.parse_args())


if __name__ == "__main__":
    main()
