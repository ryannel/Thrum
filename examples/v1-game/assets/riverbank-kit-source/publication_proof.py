#!/usr/bin/env python3
"""Exercise the real selector with independent invalid replacements."""

import argparse
import json
from pathlib import Path
import shutil
import stat
import tempfile

from stage import HERE, Refused, TARGETS, closure, cooked, publish, read, read_publication


def verify_selected(staging, selected, cooker):
    selector = read(staging / "accepted.json")
    if set(selector) != set(TARGETS):
        raise ValueError("the restored selector must name both targets")
    for record in selector.values():
        store = staging / record["store"]
        if record["root"] != selected["cooked"]["root"] or record["generation"] != 1:
            raise ValueError("the selected generation or root changed")
        if cooked(store, cooker) != selected["cooked"]:
            raise ValueError("the selected cooked closure changed")
        if closure(store.parent / "source") != selected["source"]:
            raise ValueError("the selected authoring closure changed")
    return selector


def read_selectors(staging, cooker):
    selector = read(staging / "accepted.json")
    if set(selector) != set(TARGETS):
        raise ValueError("the restored selector must name both targets")
    receipts = {}
    for target, entry in selector.items():
        opened = read_publication(staging / entry["store"], cooker)
        if (opened["root"], opened["generation"]) != (entry["root"], entry["generation"]):
            raise ValueError(f"{target} did not open its selected publication")
        receipts[target] = opened
    return receipts


def retained_proof(library, restored, prior, output, cooker, baseline):
    """Re-select a retained candidate while a different, readable kit is active."""
    root = baseline[TARGETS[0]]["root"]
    prior_selector = (prior / "accepted.json").read_bytes()
    prior_receipts = read_selectors(prior, cooker)
    if root in {entry["root"] for entry in prior_receipts.values()}:
        raise ValueError("the prior delivery must select a different kit root")
    mutations = (
        ("bad_checksum", "HEAD check", "HEAD", lambda data: data[:-1] + bytes([data[-1] ^ 1])),
        ("bad_format", "UnsupportedVersion", "HEAD",
         lambda data: data[:8] + bytes([data[8] ^ 0x80]) + data[9:]),
        ("truncated", "HEAD length", "HEAD", lambda data: data[:-1]),
        ("bad_manifest", "unreadable cooked publication", f"cas/{root[:2]}/{root}",
         lambda data: bytes([data[0] ^ 1]) + data[1:]),
    )
    with tempfile.TemporaryDirectory(prefix="retained-", dir=output) as temp:
        stage = Path(temp) / "staging"
        shutil.copytree(prior, stage)
        shutil.copytree(restored / "deliveries" / root, stage / "deliveries" / root)
        store = stage / "deliveries" / root / "store"
        report = {"prior": prior_receipts}
        for case, reason, name, mutate in mutations:
            path = store / name
            good = path.read_bytes()
            corrupt = mutate(good)
            # Only the disposable fixture is writable. Cooked CAS products
            # in the restored inputs keep their original read-only mode.
            path.chmod(path.stat().st_mode | stat.S_IWUSR)
            path.write_bytes(corrupt)
            try:
                publish(library, stage, cooker)
            except Refused as error:
                if reason not in str(error):
                    raise
                message = str(error)
            else:
                raise ValueError(f"{case}: damaged retained delivery unexpectedly accepted")
            after = read_selectors(stage, cooker)
            if ((stage / "accepted.json").read_bytes() != prior_selector
                    or after != prior_receipts or path.read_bytes() != corrupt):
                raise ValueError(f"{case}: refused delivery changed a selector or modified the store")
            report[case] = {"refused": message, "after": after}
            path.write_bytes(good)
        if publish(library, stage, cooker) != baseline:
            raise ValueError("readable retained delivery did not reselect")
        report["clean_reselect"] = read_selectors(stage, cooker)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, required=True)
    parser.add_argument("--restored", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cooker", type=Path, default=Path("target/release/thrum-cook"))
    parser.add_argument("--prior", type=Path,
                        help="also retry a damaged retained delivery over this earlier restored pin")
    args = parser.parse_args()
    args.output.mkdir()
    kit = read(HERE / "kit.json")
    selected = read(HERE / "delivery.json")
    cooker = args.cooker.resolve()
    baseline = verify_selected(args.restored, selected, cooker)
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
        if verify_selected(stage, selected, cooker) != baseline:
            raise ValueError("case did not start with the valid restored kit")
        try:
            publish(candidate_root.resolve(), stage, cooker, inputs)
        except Refused as error:
            if refusal not in str(error):
                raise
            message = str(error)
        else:
            raise ValueError(f"{case}: replacement unexpectedly accepted")
        if ((stage / "accepted.json").read_bytes() != before
                or verify_selected(stage, selected, cooker) != baseline
                or len(list((stage / "deliveries").iterdir())) != 1):
            raise ValueError(f"{case}: previous delivery did not survive")
        report[case] = {"refused": message, "accepted": baseline,
                        "verified_cas_products": len(selected["cooked"]["cas"]),
                        "verified_source_files": len(selected["source"])}
        report[case]["runtime"] = read_selectors(stage, cooker)
        shutil.rmtree(candidate_root.parent)
    if args.prior:
        report["retained"] = retained_proof(args.library.resolve(), args.restored, args.prior,
                                            args.output, cooker, baseline)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
