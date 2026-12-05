#!/usr/bin/env python3
"""Exercise the real selector with independent invalid replacements."""

import argparse
import json
from pathlib import Path
import shutil

from stage import HERE, Refused, TARGETS, closure, cooked, publish, read


def verify_selected(staging, selected):
    selector = read(staging / "accepted.json")
    if set(selector) != set(TARGETS):
        raise ValueError("the restored selector must name both targets")
    for record in selector.values():
        store = staging / record["store"]
        if record["root"] != selected["cooked"]["root"] or record["generation"] != 1:
            raise ValueError("the selected generation or root changed")
        if cooked(store) != selected["cooked"]:
            raise ValueError("the selected cooked closure changed")
        if closure(store.parent / "source") != selected["source"]:
            raise ValueError("the selected authoring closure changed")
    return selector


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, required=True)
    parser.add_argument("--restored", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cooker", type=Path, default=Path("target/release/thrum-cook"))
    args = parser.parse_args()
    args.output.mkdir()
    kit = read(HERE / "kit.json")
    selected = read(HERE / "delivery.json")
    baseline = verify_selected(args.restored, selected)
    report = {}
    for case, refusal in (
        ("missing", "missing dependency"),
        ("substituted", "substituted bytes"),
        ("rights", "insufficient redistribution rights"),
    ):
        candidate_root = args.output / case / "library"
        stage = args.output / case / "staging"
        shutil.copytree(args.restored, stage)
        inputs = read(HERE / "kit.json")["inputs"]
        for entry in inputs.values():
            path = Path(entry["path"])
            target = candidate_root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(args.library / path, target)
        role = "floor_normal"
        dependency = candidate_root / kit["inputs"][role]["path"]
        if case == "missing":
            dependency.unlink()
        elif case == "substituted":
            # Same length, same manifest identity, different bytes.
            with dependency.open("r+b") as output:
                byte = output.read(1)
                output.seek(0)
                output.write(bytes([byte[0] ^ 1]))
        else:
            inputs[role]["licence"] = "private-preview-only"
        before = (stage / "accepted.json").read_bytes()
        if verify_selected(stage, selected) != baseline:
            raise ValueError("case did not start with the valid restored kit")
        try:
            publish(candidate_root.resolve(), stage, args.cooker.resolve(), inputs)
        except Refused as error:
            if refusal not in str(error):
                raise
            message = str(error)
        else:
            raise ValueError(f"{case}: replacement unexpectedly accepted")
        if ((stage / "accepted.json").read_bytes() != before
                or verify_selected(stage, selected) != baseline
                or len(list((stage / "deliveries").iterdir())) != 1):
            raise ValueError(f"{case}: previous delivery did not survive")
        report[case] = {"refused": message, "accepted": baseline,
                        "verified_cas_products": len(selected["cooked"]["cas"]),
                        "verified_source_files": len(selected["source"])}
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
