#!/usr/bin/env python3
"""Prove the cooked mesh-stage path through Metal submissions in the proving ground."""

import argparse
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile

from cooked_draw_parity import png

ROOT = Path(__file__).resolve().parents[1]
SIDE = 128
VALLEY_CASES = ("valley-cull-equal", "shadow-equal", "shadow-parity")
GRAZING_SUN_HOUR = 6.01  # Mirrored by the valley submission harness.


def frame(output, name, attachment):
    data = (output / f"{name}-{attachment}.raw").read_bytes()
    if len(data) != SIDE * SIDE * 8:
        raise AssertionError(f"{name} {attachment} has wrong extent")
    return list(struct.iter_unpack("<eeee", data))


def half_step(value):
    if value == 0:
        return 2 ** -24
    _, exponent = math.frexp(abs(value))
    return max(2 ** (exponent - 11), 2 ** -24)


def compare(output, case, pairs):
    for label, indexed, mesh in pairs:
        colour_a = frame(output, f"{case}-{indexed}", "colour")
        colour_b = frame(output, f"{case}-{mesh}", "colour")
        temporal_a = frame(output, f"{case}-{indexed}", "temporal")
        temporal_b = frame(output, f"{case}-{mesh}", "temporal")
        fields = {
            "colour": (colour_a, colour_b, (0, 1, 2, 3)),
            "depth": (temporal_a, temporal_b, (1,)),
            "motion": (temporal_a, temporal_b, (2, 3)),
            "reactive": (temporal_a, temporal_b, (0,)),
        }
        geometry = sum(pixel[1] > 0 for pixel in temporal_a)
        visible_motion = sum(pixel[1] > 0 and 0 < max(abs(pixel[2]), abs(pixel[3])) < 65504
                             for pixel in temporal_a)
        if geometry < 100 or (label == "history" and visible_motion < 100):
            raise AssertionError(f"{label}: insufficient geometry or motion {geometry}/{visible_motion}")
        if label in ("warm", "cut"):
            invalid = sum(pixel[1] > 0 and pixel[0] == 1 and pixel[2:] == (65504, 65504)
                          for pixel in temporal_a)
            if invalid != geometry:
                raise AssertionError(f"{label}: invalid history on {invalid}/{geometry} geometry pixels")
        failures = {}
        maxima = {}
        for field, (reference, candidate, channels) in fields.items():
            rgba = bytearray()
            failures[field] = 0
            maxima[field] = 0
            for a, b in zip(reference, candidate, strict=True):
                errors = [abs(a[c] - b[c]) for c in channels]
                maximum = max(errors)
                maxima[field] = max(maxima[field], maximum)
                # Colour admits two half-float rounding steps through the independently compiled
                # vertex and interpolation programs. Reverse-Z is observed by the reconstruction
                # witness at half precision. Motion is pixel-space, with an absolute budget of
                # 1/4096 pixel plus two half rounding steps. Reactive and invalid
                # motion sentinels are discrete.
                tolerances = []
                for c in channels:
                    steps = 1 if field == "depth" else 2
                    tolerance = steps * half_step(max(abs(a[c]), abs(b[c])))
                    if field == "motion":
                        tolerance = 0 if max(abs(a[c]), abs(b[c])) >= 65504 else tolerance + 1 / 4096
                    if field == "reactive":
                        tolerance = 0
                    tolerances.append(tolerance)
                fail = any(not math.isfinite(error) or error > tolerance
                           for error, tolerance in zip(errors, tolerances, strict=True))
                failures[field] += fail
                scale = 200 if field == "colour" else 6000
                signal = min(255, math.ceil(maximum * scale)) if math.isfinite(maximum) else 255
                rgba.extend((255, 0, 0, 255) if fail else (signal, signal, signal, 255))
            png(output / f"{case}-{label}-{field}-difference.png", rgba, SIDE, SIDE)
        print(json.dumps(dict(label=label, geometry_pixels=geometry, valid_motion_pixels=visible_motion,
                              exclusions=0, maxima=maxima, failures=failures)))
        if any(failures.values()):
            raise AssertionError(f"{case} {label}: samples outside tolerance {failures}")


def scene_witnesses(output):
    shadowed = frame(output, "parity-warm-indexed", "colour")
    clear = frame(output, "parity-no-shadow", "colour")
    depth = frame(output, "parity-warm-indexed", "temporal")
    clear_depth = frame(output, "parity-no-shadow", "temporal")
    shadow = sum(z[1] > 0 and z[1] == z_clear[1] and max(b[c] - a[c] for c in range(3)) > 0.025
                 for a, b, z, z_clear in zip(shadowed, clear, depth, clear_depth, strict=True))
    geometry = sum(z[1] > 0 for z in depth)
    if min(shadow, geometry - shadow) < 12:
        raise AssertionError(f"Sun attenuation must leave lit and shadowed geometry, got {shadow}/{geometry}")
    checker = sum(z[1] > 0 and colour[0] - colour[2] > 0.5
                  for colour, z in zip(shadowed, depth, strict=True))
    if min(checker, geometry - checker) < 100:
        raise AssertionError(f"exercises both checker tones on geometry, got {checker}/{geometry}")
    print(json.dumps(dict(receiving_shadow_pixels=shadow, warm_checker_pixels=checker, geometry_pixels=geometry)))


def material_witnesses(output):
    original = frame(output, "material-original", "colour")
    accepted = frame(output, "material-accepted", "colour")
    refused = frame(output, "material-refused", "colour")
    next_frame = frame(output, "material-after-discard", "colour")
    depth = frame(output, "material-original", "temporal")
    if accepted != refused:
        raise AssertionError("refused material edit changed the previous material's output")
    for label, left, right in [("mesh stages", 0, SIDE // 2), ("indexed fallback", SIDE // 2, SIDE)]:
        indices = [y * SIDE + x for y in range(SIDE) for x in range(left, right)
                   if depth[y * SIDE + x][1] > 0]
        first = [i for i in indices if accepted[i][0] - original[i][0] > 0.025]
        second = [i for i in indices if next_frame[i][2] - accepted[i][2] > 0.025
                  and accepted[i][0] - next_frame[i][0] > 0.025]
        if len(indices) < 100 or any(len(changed) < 0.95 * len(indices) for changed in (first, second)):
            raise AssertionError(f"{label}: incomplete mixed material installation {len(first)}/{len(second)}/{len(indices)}")
        print(json.dumps(dict(path=label, pixels=len(indices), accepted_edit_pixels=len(first),
                              installed_after_discard_pixels=len(second))))


def cook_valley(store):
    subprocess.run([
        "cargo", "run", "--locked", "--offline", "-p", "thrum-cook", "--",
        "cook", "examples/v1-game/assets/showcase", str(store),
    ], cwd=ROOT, check=True)


def shadow_parity(output):
    for hour in (12, 17.3, GRAZING_SUN_HOUR):
        rows = compare_shadow_maps(output, hour, "stages")
        if any(not row["coverage"] or shadow_differs(row) for row in rows):
            raise AssertionError(f"{hour} h: a stage shadow map differs from the indexed caster")
    one_sided = compare_shadow_maps(output, GRAZING_SUN_HOUR, "one-sided")
    wrong_transform = compare_shadow_maps(output, GRAZING_SUN_HOUR, "wrong-transform")
    if not any(row["map"] == "far" and shadow_differs(row) for row in one_sided):
        raise AssertionError("the grazing Sun's far cascade accepted a one-sided caster")
    if not any(shadow_differs(row) for row in wrong_transform):
        raise AssertionError("the grazing Sun's maps accepted a wrong placement transform")


def shadow_differs(row):
    return row["coverage_changes"] or row["failures"]


def compare_shadow_maps(output, hour, arm):
    layer_bytes = 1024 ** 2 * 4
    images = [memoryview((output / f"shadow-{hour}-{path}.raw").read_bytes())
              for path in ("indexed", arm)]
    if any(len(image) != 3 * layer_bytes for image in images):
        raise AssertionError("wrong Sun map extent")
    rows = []
    for layer, label in enumerate(("near", "far", "height")):
        interval = slice(layer * layer_bytes, (layer + 1) * layer_bytes)
        indexed, candidate = [struct.iter_unpack("<I", image[interval]) for image in images]
        coverage = coverage_changes = maximum = failures = 0
        # Independently compiled vertex and mesh stages evaluate the same f32
        # clip-position expression. Admit four final Depth32Float rounding steps.
        for (a,), (b,) in zip(indexed, candidate, strict=True):
            coverage += a != 0
            coverage_changes += (a == 0) != (b == 0)
            if a and b and a != b:
                delta = abs(a - b)
                maximum = max(maximum, delta)
                failures += delta > 4
        row = dict(hour=hour, arm=arm, map=label, coverage=coverage,
                   coverage_changes=coverage_changes, maximum_ulp=maximum,
                   tolerance_ulp=4, failures=failures, edge_exclusions=0)
        print(json.dumps(row))
        rows.append(row)
    return rows


def parse_window_summary(stderr):
    for line in reversed(stderr.splitlines()):
        if "adapter=" in line and "recipe=" in line and "cooked_draw_resolved=" in line:
            fields = {}
            for part in line.split("; "):
                if "=" in part:
                    key, value = part.split("=", 1)
                    fields[key.strip()] = value.strip()
            return fields, line
    raise AssertionError(f"missing Mac window selection summary in stderr:\n{stderr}")


def run_opt_in_proof(output):
    store = output / "store"
    cook_valley(store)
    subprocess.run([
        "cargo", "build", "--locked", "--offline", "-p", "v1-game", "--bin", "v1-game",
    ], cwd=ROOT, check=True)
    binary = ROOT / "target/debug/v1-game"
    base_env = {
        k: v for k, v in os.environ.items()
        if k not in (
            "THRUM_RECIPE", "THRUM_HARDWARE", "THRUM_MESH_STAGES",
            "THRUM_WINDOW_DEVICE_FAULT", "THRUM_CAPTURE_RUNTIME", "THRUM_CAPTURE_SCENE",
        )
    }
    base_env.update(
        THRUM_ASSET_STORE=str(store),
        THRUM_SCENE="valley",
        THRUM_V1_FRAMES="30",
        THRUM_REQUIRE_GPU="1",
    )
    cases = [
        ("opt-in", {"THRUM_MESH_STAGES": "on"}),
        ("opt-in-portable", {"THRUM_MESH_STAGES": "on", "THRUM_RECIPE": "portable"}),
        ("opt-in-no-apple-tile", {
            "THRUM_MESH_STAGES": "on",
            "THRUM_WINDOW_DEVICE_FAULT": "hide-apple-tile",
        }),
        ("opt-in-device-retry", {
            "THRUM_MESH_STAGES": "on",
            "THRUM_WINDOW_DEVICE_FAULT": "fail-first-device",
        }),
        ("default", {}),
    ]
    from background_launch import virtual_display

    results = {}
    with virtual_display(base_env) as (display_env, _receipt):
        for name, extra in cases:
            env = {**display_env, **extra}
            completed = subprocess.run(
                [str(binary)],
                cwd=ROOT,
                env=env,
                capture_output=True,
                text=True,
                check=False,
                timeout=120,
            )
            combined = completed.stdout + "\n" + completed.stderr
            (output / f"{name}.log").write_text(combined)
            if completed.returncode != 0:
                raise AssertionError(
                    f"{name}: window launch failed with exit {completed.returncode}:\n{combined}"
                )
            fields, summary_line = parse_window_summary(combined)
            declined_pref = fields.get("preferred_recipe_declined")
            if declined_pref == "None":
                declined_pref = None
            results[name] = {
                "env_delta": extra,
                "recipe": fields.get("recipe"),
                "registry_digest": fields.get("registry_digest"),
                "preferred_recipe_declined": declined_pref,
                "hardware": fields.get("hardware"),
                "cooked_draw_requested": fields.get("cooked_draw_requested"),
                "cooked_draw_resolved": fields.get("cooked_draw_resolved"),
                "cooked_draw_fallback": fields.get("cooked_draw_fallback"),
                "mesh_stage_draws": int(fields["mesh_stage_draws"]),
                "indexed_indirect_draws": int(fields["indexed_indirect_draws"]),
                "indexed_direct_draws": int(fields["indexed_direct_draws"]),
                "summary": summary_line,
            }
            print(json.dumps({"case": name, **{k: v for k, v in results[name].items() if k != "summary"}}),
                  flush=True)

    # 1. Opt-in with no recipe named: AppleTile, mesh-stages enabled, MeshStages, draws > 0.
    opt_in = results["opt-in"]
    if opt_in["recipe"] != "Ok(AppleTile)":
        raise AssertionError(f"opt-in resolved unexpected recipe: {opt_in}")
    if "feature: MeshStages, required: false }, declined: None" not in (opt_in["hardware"] or ""):
        raise AssertionError(f"opt-in did not enable mesh-stages: {opt_in}")
    if opt_in["cooked_draw_requested"] != "Some(MeshStages)" or opt_in["cooked_draw_resolved"] != "Some(MeshStages)":
        raise AssertionError(f"opt-in did not resolve to MeshStages: {opt_in}")
    if opt_in["mesh_stage_draws"] <= 0:
        raise AssertionError(f"opt-in recorded zero mesh-stage draws: {opt_in}")
    if opt_in["cooked_draw_fallback"] is not None or opt_in["preferred_recipe_declined"] is not None:
        raise AssertionError(f"opt-in reported unexpected fallback/decline: {opt_in}")

    # 2. Opt-in + THRUM_RECIPE=portable: Portable, Indirect, 0 mesh draws, recipe reason.
    portable = results["opt-in-portable"]
    if portable["recipe"] != "Ok(Portable)":
        raise AssertionError(f"opt-in-portable resolved unexpected recipe: {portable}")
    if portable["cooked_draw_requested"] != "Some(MeshStages)" or portable["cooked_draw_resolved"] != "Some(Indirect)":
        raise AssertionError(f"opt-in-portable resolved unexpected draw path: {portable}")
    if portable["mesh_stage_draws"] != 0:
        raise AssertionError(f"opt-in-portable drew mesh stages: {portable}")
    if not portable["cooked_draw_fallback"] or "recipe" not in portable["cooked_draw_fallback"].lower():
        raise AssertionError(f"opt-in-portable missing recipe fallback reason: {portable}")
    if portable["preferred_recipe_declined"] is not None:
        raise AssertionError(f"explicit portable override should not report declined preference: {portable}")

    # 3. Opt-in + adapter facts hiding Apple tile: Portable, Indirect, 0 mesh draws, recipe reason + why Apple tile was not taken.
    no_tile = results["opt-in-no-apple-tile"]
    if no_tile["recipe"] != "Ok(Portable)":
        raise AssertionError(f"opt-in-no-apple-tile resolved unexpected recipe: {no_tile}")
    if no_tile["preferred_recipe_declined"] != "Some(UnsupportedAppleTile)":
        raise AssertionError(f"opt-in-no-apple-tile missing why Apple tile was not taken: {no_tile}")
    if no_tile["cooked_draw_requested"] != "Some(MeshStages)" or no_tile["cooked_draw_resolved"] != "Some(Indirect)":
        raise AssertionError(f"opt-in-no-apple-tile resolved unexpected draw path: {no_tile}")
    if no_tile["mesh_stage_draws"] != 0:
        raise AssertionError(f"opt-in-no-apple-tile drew mesh stages: {no_tile}")
    if not no_tile["cooked_draw_fallback"] or "recipe" not in no_tile["cooked_draw_fallback"].lower():
        raise AssertionError(f"opt-in-no-apple-tile missing recipe fallback reason: {no_tile}")

    # 4. Opt-in + first device request fails: ordinary device, default recipe & path, reports why.
    retry = results["opt-in-device-retry"]
    default = results["default"]
    if retry["recipe"] != default["recipe"] or retry["recipe"] != "Ok(Portable)":
        raise AssertionError(f"opt-in-device-retry recipe differed from default: {retry} vs {default}")
    if retry["registry_digest"] != default["registry_digest"]:
        raise AssertionError(f"opt-in-device-retry device differed from default: {retry} vs {default}")
    if "feature: MeshStages, required: false }, declined: Some(" not in (retry["hardware"] or ""):
        raise AssertionError(f"opt-in-device-retry missing declined hardware reason: {retry}")
    if retry["cooked_draw_requested"] != "Some(MeshStages)" or retry["cooked_draw_resolved"] != default["cooked_draw_resolved"]:
        raise AssertionError(f"opt-in-device-retry resolved unexpected draw path: {retry}")
    if retry["mesh_stage_draws"] != 0:
        raise AssertionError(f"opt-in-device-retry drew mesh stages: {retry}")
    if not retry["cooked_draw_fallback"]:
        raise AssertionError(f"opt-in-device-retry missing fallback reason: {retry}")

    # 5. Default (no selection): Portable, empty hardware, Auto -> Indirect, 0 mesh draws.
    if default["recipe"] != "Ok(Portable)" or default["hardware"] != "[]":
        raise AssertionError(f"default launch changed recipe or hardware: {default}")
    if default["cooked_draw_requested"] != "Some(Auto)" or default["cooked_draw_resolved"] != "Some(Indirect)":
        raise AssertionError(f"default launch changed cooked draw path: {default}")
    if default["mesh_stage_draws"] != 0:
        raise AssertionError(f"default launch drew mesh stages: {default}")
    if default["cooked_draw_fallback"] is not None or default["preferred_recipe_declined"] is not None:
        raise AssertionError(f"default launch reported unexpected fallback/decline: {default}")

    (output / "opt-in.json").write_text(json.dumps(results, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("case", choices=("selection", "prepared", "eligibility", "residency",
                                         "cull-equal", "parity", "material", "edit", "lifecycle",
                                         "shadows-off", "opt-in", *VALLEY_CASES))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if os.uname().sysname != "Darwin":
        parser.error("MESH-SHADING proofs require macOS Metal")
    valley = args.case in VALLEY_CASES
    if args.case == "opt-in":
        milestone = "WP3"
    else:
        milestone = "M2" if valley or args.case in ("edit", "lifecycle", "shadows-off") else "M1"
    scratch = ROOT / f"tmp/mesh-shading-{milestone}"
    scratch.mkdir(parents=True, exist_ok=True)
    output = args.output.resolve() if args.output else Path(tempfile.mkdtemp(prefix=f"{args.case}-", dir=scratch))
    output.mkdir(parents=True, exist_ok=True)
    print(f"proof output {output}", flush=True)
    print(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(), flush=True)
    if args.case == "opt-in":
        run_opt_in_proof(output)
        return
    env = {**os.environ, "THRUM_REQUIRE_GPU": "1", "THRUM_MESH_STAGE_PROOF_DIR": str(output)}
    if valley:
        store = output / "store"
        cook_valley(store)
        env.update(THRUM_SCENE="valley", THRUM_STARS="off", THRUM_MESH_STAGE_VALLEY_STORE=str(store))
    case = "publication_edit" if args.case == "edit" else args.case.replace("-", "_")
    subprocess.run([
        "cargo", "test", "--locked", "--offline", "-p", "v1-game", "--features", "draw-probe",
        "--test", "it", f"mesh_stage_gpu::{'valley' if valley else 'metal'}::{case}",
        "--", "--exact", "--nocapture", *(["--ignored"] if valley else []),
    ], cwd=ROOT, env=env, check=True)
    if args.case == "shadow-parity":
        shadow_parity(output)
    if args.case == "parity":
        compare(output, "parity", [(phase, f"{phase}-indexed", f"{phase}-mesh") for phase in ("warm", "history", "cut")])
        scene_witnesses(output)
    if args.case == "eligibility":
        compare(output, "eligibility", [(limit, f"{limit}-indexed", f"{limit}-mixed")
                for limit in ("max_storage_buffer_binding_size", "max_task_workgroup_total_count")])
    if args.case == "material":
        material_witnesses(output)


if __name__ == "__main__":
    main()
