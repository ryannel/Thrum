#!/usr/bin/env python3
"""Retain compact, submission-keyed proof from verified T2 forest captures."""

import argparse
from bisect import bisect_right
from collections import defaultdict
import gzip
import hashlib
import json
from pathlib import Path
import subprocess


def read(path):
    return json.loads(path.read_text())


def put(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def digest(data):
    return hashlib.sha256(data).hexdigest()


class Sources:
    def __init__(self, path, target):
        self.path = path
        manifest = self.manifest = read(path / "manifest.json")
        runtime = self.runtime = read(path / "runtime.json")
        if not (manifest["complete"] and runtime["complete"]):
            raise ValueError(f"{path}: incomplete T2 receipt")
        if target == "mac-metal":
            self.route = runtime["route"]
            self.extent = runtime["extent"]
            step = 4 * self.extent[0] * self.extent[1]
            self.rows = [
                dict(submission_id=row["submission_id"], tick=row["tick"],
                     time=row["submit_ns"] / 1e9, sha256=sha, file="frames.rgba",
                     offset=index * step, bytes=step)
                for index, (row, sha) in enumerate(zip(
                    runtime["images"], runtime["writer_result"]["Ok"]["frame_sha256"], strict=True))
            ]
            self.decisions = {row["submission_id"]: row for row in runtime["opportunities"]
                              if row.get("terrain")}
        else:
            self.route = runtime["effective_route"]
            self.extent = self.route["render_extent"]
            self.rows = [
                dict(submission_id=row["submission_id"], tick=row["source_tick"],
                     time=row["submit_ms"] / 1000, sha256=row["rgba_sha256"],
                     file=row["file"], offset=row.get("offset"), bytes=row["bytes"])
                for row in manifest["records"]
            ]
            self.decisions = {row["terrain"]["submission_id"]: row
                              for row in runtime["opportunities"] if row.get("terrain")}
        self.times = [row["time"] for row in self.rows]
        self.ffmpeg = ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-f",
                       "rawvideo", "-pix_fmt", "rgba", "-s", "x".join(map(str, self.extent))]

    def pixels(self, i):
        row = self.rows[i]
        with (self.path / row["file"]).open("rb") as source:
            if row["offset"] is not None:
                source.seek(row["offset"])
            data = source.read(row["bytes"])
        if row["offset"] is None:
            data = gzip.decompress(data)
        if digest(data) != row["sha256"]:
            raise ValueError(f"source hash disagrees at {row['submission_id']}")
        return data

    def still(self, i, output):
        subprocess.run(self.ffmpeg + ["-i", "-", "-frames:v", "1", str(output)],
                       input=self.pixels(i), check=True)
        return dict(self.rows[i], retained=output.name)

    def motion(self, output, start, end, rate=60):
        # Hold each source until the next real submission. The original
        # timestamps remain in the sidecar, independently of this playback resampling.
        command = self.ffmpeg + ["-r", str(rate), "-i", "-", "-an", "-c:v",
                                 "libx264", "-threads", "2", "-preset", "veryfast",
                                 "-crf", "19", "-pix_fmt", "yuv420p", str(output)]
        play = []
        previous, pixels = None, None
        with subprocess.Popen(command, stdin=subprocess.PIPE) as encoder:
            for n in range(round((end - start) * rate) + 1):
                i = max(0, bisect_right(self.times, start + n / rate) - 1)
                if i != previous:
                    previous, pixels = i, self.pixels(i)
                    play.append(dict(self.rows[i], first_playback_frame=n))
                encoder.stdin.write(pixels)
            encoder.stdin.close()
            if encoder.wait() != 0:
                raise RuntimeError(f"motion encode failed for {output}")
        return play

    def index(self, route_tick):
        return min(range(len(self.rows)),
                   key=lambda i: abs(self.rows[i]["tick"] - self.route["origin_tick"] - route_tick))

    def witness(self):
        events, previous = defaultdict(list), {}
        submissions = sorted(self.decisions)
        exact = {row["submission_id"]: i for i, row in enumerate(self.rows)}
        for i, submit in enumerate(submissions):
            chosen = {patch: (level, valid)
                      for patch, level, valid in self.decisions[submit]["terrain"]["selected"]}
            for patch, (level, valid) in chosen.items():
                if patch not in previous or previous[patch][0] == level or i + 1 == len(submissions):
                    continue
                following = self.decisions[submissions[i + 1]]["terrain"]
                rigid = [patch, level, 1] in following["selected"]
                # Inspect the immediate accepted submissions, not merely
                # three adjacent files when the capture tap skipped a frame.
                exact_triple = [exact.get(key) for key in submissions[i-1:i+2]]
                index = exact.get(submit)
                captured = index is not None and exact_triple == [index - 1, index, index + 1]
                events[patch].append(dict(index=index if captured else None, before=previous[patch][0],
                                          after=level, history_valid=bool(valid), next_history_valid=rigid))
            previous = chosen
        candidates = [
            (patch, a, b) for patch, pair in events.items() if len(pair) == 2
            for a, b in [pair] if a["before"] > a["after"] and
            (a["before"], a["after"]) == (b["after"], b["before"]) and
            all(e["index"] is not None and not e["history_valid"] and e["next_history_valid"] for e in pair)
        ]
        if not candidates:
            raise ValueError("no tile refined, coarsened and resumed rigid correspondence")
        # Prefer changes involving the fine level.
        return min(candidates, key=lambda row: (row[1]["after"], -row[0]))

    def header(self):
        return dict(revision=self.manifest["source_revision"],
                    build=self.manifest.get("binary_sha256") or self.manifest["artifacts"]["/v1_game_bg.wasm"],
                    route=self.route)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=("mac-metal", "chrome-webgpu"))
    parser.add_argument("kind", choices=("bank", "ridge", "fixed"))
    parser.add_argument("run", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    src = Sources(args.run, args.target)
    out = args.output
    out.mkdir(parents=True, exist_ok=False)
    report = src.header()
    if args.kind == "fixed":
        report["still"] = src.still(len(src.rows) - 1, out / "checkpoint.png")
    else:
        last = src.route["keys"][-1]["tick"]
        report["stills"] = [
            src.still(src.index(tick), out / f"{label}.png")
            for label, tick in [("approach", 48), ("middle", last // 2), ("end", last - 24)]
        ]
        if args.kind == "bank":
            patch, *events = src.witness()
            report["tile"] = patch
            for label, event in zip(("refine", "coarsen"), events, strict=True):
                i = event["index"]
                event["still_sequence"] = [src.still(j, out / f"{label}-{j-i:+}.png")
                                           for j in (i - 1, i, i + 1)]
                if args.target == "mac-metal":
                    event["contacts"] = [src.decisions[src.rows[j]["submission_id"]]["terrain_contacts"]
                                         for j in (i - 1, i, i + 1)]
                    if not event["contacts"][0] == event["contacts"][1] == event["contacts"][2]:
                        raise ValueError("fine contact changed with the rendered surface")
                event["clock"] = src.motion(out / f"{label}.mp4", src.times[i] - .36, src.times[i] + .36)
                report[label] = event
        i = src.index(48)
        stop = src.index(last - 20)
        report["route_clock"] = src.motion(out / "walk.mp4", src.times[i], src.times[stop], rate=30)
    put(out / "receipt.json", report)


if __name__ == "__main__":
    main()
