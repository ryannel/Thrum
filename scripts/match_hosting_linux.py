#!/usr/bin/env python3
"""Exercise the Linux match-hosting target in Docker and keep its raw records."""

import argparse
from contextlib import contextmanager
import csv
from datetime import datetime, timezone
import hashlib
import http.client
import json
import os
from pathlib import Path
import platform
import re
import secrets
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import time

from sim2d_conformance import ROOT, references
from sim3d_conformance import FIXED_RETAINED, INDEX_RETAINED, MOVE_RETAINED, RETAINED, WALK_RETAINED

BODIES = 10_000
TICKS = 600
CARGO = ["rustup", "run", "stable", "cargo"]
IMAGE = """\
FROM rust:{rust}-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends python3 \\
    && rm -rf /var/lib/apt/lists/*
RUN rustup toolchain install stable --profile minimal --component clippy --component rustfmt
"""
PROC_SAMPLE = """\
import json, os, sys, time
from pathlib import Path
pids = map(int, sys.argv[1:])
samples = []
for pid in pids:
    proc = Path(f"/proc/{pid}")
    fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    status = {line.split(":")[0]: line.split(":")[1].strip()
              for line in (proc / "status").read_text().splitlines()}
    samples.append({"pid": pid, "command": (proc / "cmdline").read_text().strip("\\0"),
                    "uid": int(status["Uid"].split()[0]), "rss": status["VmRSS"],
                    "cpu_ticks": int(fields[11]) + int(fields[12])})
sockets = (Path("/proc/net/udp").read_text() + Path("/proc/net/udp6").read_text()).splitlines()
print(json.dumps({"monotonic": time.monotonic(), "samples": samples,
                  "cpu_ticks_per_second": os.sysconf("SC_CLK_TCK"), "udp": sockets}))
"""


def run(*args, **kwargs):
    return subprocess.run(list(map(str, args)), check=True, **kwargs)


def output(*args, **kwargs):
    return run(*args, stdout=subprocess.PIPE, text=True, **kwargs).stdout.strip()


def docker(*args, **kwargs):
    return output("docker", *args, **kwargs)


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def revision():
    return output("git", "rev-parse", "HEAD", cwd=ROOT)


def proof_source_matches(commit, *, conformance_only):
    """A later plan/evidence commit need not repeat a device run of the same inputs."""
    excluded = [":(exclude)docs"]
    if conformance_only:
        # Neither the deployment crate nor this record driver is a conformance input.
        excluded.extend([":(exclude)crates/thrum-matches", ":(exclude)scripts/match_hosting_linux.py"])
    return not output("git", "diff", "--name-only", commit, revision(), "--", ".", *excluded, cwd=ROOT)


def rust_version():
    return output("rustup", "run", "stable", "rustc", "--version").split()[1]


def builder_image():
    image = docker("build", "--platform", "linux/arm64", "-q", "-",
                   input=IMAGE.format(rust=rust_version()))
    assert docker("image", "inspect", "-f", "{{.Os}}/{{.Architecture}}", image) == "linux/arm64"
    return image


@contextmanager
def linux_checkout(image, scratch):
    """Ship a shallow clean copy of the exact source to the Linux builder."""
    source = scratch / "source"
    run("git", "init", "-q", source)
    run("git", "-C", source, "fetch", "-q", "--no-tags", "--depth=1", ROOT.as_uri(), revision())
    run("git", "-C", source, "checkout", "-q", "--detach", "FETCH_HEAD")
    cid = docker("create", "--platform", "linux/arm64", "--workdir", "/source", image, "sleep", "infinity")
    try:
        # BSD tar otherwise includes Mac metadata unsupported by the Linux filesystem.
        with subprocess.Popen(["tar", "--no-xattrs", "--no-acls", "--no-fflags", "-cf", "-", "-C", source, "."],
                              env=os.environ | {"COPYFILE_DISABLE": "1"}, stdout=subprocess.PIPE) as archive:
            try:
                run("docker", "cp", "-", f"{cid}:/source", stdin=archive.stdout)
            finally:
                archive.stdout.close()
            assert archive.wait() == 0
        docker("start", cid)
        docker("exec", cid, "git", "config", "--global", "--add", "safe.directory", "/source")
        assert docker("exec", cid, "git", "rev-parse", "HEAD") == revision()
        status = docker("exec", cid, "git", "status", "--porcelain")
        assert not status, status
        yield cid
    finally:
        docker("rm", "-f", cid)


def receipt(output_dir):
    two = json.loads((output_dir / "sim2d.json").read_text())
    vectors = json.loads((output_dir / "sim3d-vectors.json").read_text())
    walk = json.loads((output_dir / "sim3d-walk.json").read_text())
    commit = two["commit"]
    assert {vectors["source"]["commit"], walk["source"]["commit"]} == {commit}
    assert proof_source_matches(commit, conformance_only=True), "Linux conformance must be run on the changed inputs"
    assert all(not data["dirty"] for data in (two, vectors["source"], walk["source"]))
    for data in (two, vectors, walk):
        assert (data["platform"], data["architecture"]) == ("linux", "aarch64")
    assert two["target"] == "linux-host" and two["profile_vectors"] == "pass"
    sizes = {2000, 5000, 10000}
    trace_rows = []
    offset = 0
    for name in ("crowd", "mixed"):
        truth = references(ROOT / f"examples/crowd-2d/retained/{name}.txt")
        group = two["rows"][offset:offset + 3]
        assert {row["bodies"] for row in group} == sizes
        for row in group:
            retained = truth[row["bodies"]]
            assert (row["ticks"], row["fold"], row["checkpoints"]) == (
                retained["ticks"], retained["fold"], retained["checkpoints"])
            trace_rows.append({"trace": name, "bodies": row["bodies"], "ticks": row["ticks"],
                               "fold": row["fold"], "checkpoints": len(row["checkpoints"])})
        offset += 4  # Three sizes plus the existing wire replay for the smallest one.
    assert len(two["rows"]) == offset
    for data in (vectors, walk):
        assert data["runs"]
        assert all(row["target"] == "linux-host" and row["result"] == "pass" for row in data["runs"])
    vector_truth = b"".join(path.read_bytes() for path in (RETAINED, INDEX_RETAINED, FIXED_RETAINED, MOVE_RETAINED))
    for row in vectors["runs"]:
        assert row["actual_sha256"] == hashlib.sha256(vector_truth).hexdigest()
        assert row["vector_count"] == len(vector_truth.splitlines())
    walk_truth = WALK_RETAINED.read_text().splitlines()
    for row in walk["runs"]:
        assert [f"{tick} {word}" for tick, word in enumerate(row["timeline"], 1)] == walk_truth
    result = {
        "commit": commit, "checked_revision": revision(), "target": "linux-host", "platform": "linux/arm64",
        "machine": two["machine"], "rustc": two["rustc"],
        "profile_vectors": len(json.loads((ROOT / "crates/thrum-core/src/profile/vectors.json").read_text())),
        "vector_rows_sim3d": [row["vector_count"] for row in vectors["runs"]],
        "walk_digests_per_run": len(walk_truth), "walk_modes": [row["mode"] for row in walk["runs"]],
        "folds": len(trace_rows), "checkpoints": sum(row["checkpoints"] for row in trace_rows),
        "traces": trace_rows,
    }
    write_json(output_dir / "conformance-summary.json", result)
    print(json.dumps(result))


def conformance(image, scratch, evidence):
    with linux_checkout(image, scratch) as cid:
        run("docker", "exec", cid, "cargo", "fetch", "--locked")
        docker("exec", cid, "mkdir", "/records")
        two = "python3 scripts/sim2d_conformance.py run --target linux-host --output /records/sim2d.json"
        three = ("python3 scripts/sim3d_conformance.py vectors --target linux-host > /records/sim3d-vectors.json && "
                 "python3 scripts/sim3d_conformance.py walk --target linux-host > /records/sim3d-walk.json")
        with subprocess.Popen(["docker", "exec", cid, "sh", "-ec", two]) as sim2d:
            try:
                run("docker", "exec", cid, "sh", "-ec", three)
                assert sim2d.wait() == 0, "SIM-2D conformance failed"
            finally:
                run("docker", "cp", f"{cid}:/records/.", evidence)
    receipt(evidence)


def assemble(image, scratch, package, evidence):
    with linux_checkout(image, scratch) as cid:
        run("docker", "exec", cid, "sh", "-ec", """
            cargo +"$1" build --locked --release -p match-proof --bin match-proof --features sockets
            mkdir /export
            cp target/release/match-proof /export/host
            python3 scripts/package_match_hosting.py /package --host-dir /export
            rustup run "$1" rustc --version --verbose
            target/release/match-proof identity
            ldd /package/thrum-matches /package/host/host
        """, "assemble", rust_version())
        (evidence / "linux-binary-info.txt").write_text(docker(
            "exec", cid, "sh", "-ec", "git rev-parse HEAD; target/release/match-proof identity; "
            "file /package/thrum-matches /package/host/host; ldd /package/thrum-matches /package/host/host"
        ) + "\n")
        # First get the assembled package on the Mac; the recipe below runs
        # only from an independent copy with no engine source in its context.
        run("docker", "cp", f"{cid}:/package", package)


def mac_build(scratch):
    base = Path(os.environ.get("ORCHESTRATE_BUILD_OUTPUT", ROOT / "target")).resolve()
    target = base / "match-hosting-wp2"
    rustc = output("rustup", "which", "--toolchain", "stable", "rustc")
    env = os.environ | {"RUSTC": rustc}
    cargo = [*CARGO, "build", "--locked", "--offline", "--release", "--target-dir", target,
             "-p", "match-proof", "--features", "sockets"]
    run(*cargo, "--bin", "match-proof", cwd=ROOT, env=env)
    run(*cargo, "--lib", "--target", "wasm32-unknown-unknown", cwd=ROOT, env=env)
    proof = target / "release/match-proof"
    artifacts = scratch / "web"
    artifacts.mkdir()
    run(Path.home() / ".cargo/bin/wasm-bindgen", "--target", "web", "--out-dir", artifacts,
        target / "wasm32-unknown-unknown/release/match_proof.wasm")
    shutil.copyfile(ROOT / "examples/match-proof/socket_player.js", artifacts / "socket_player.js")
    return proof, artifacts, json.loads(output(proof, "identity"))["crowd"]


def prepare(image, scratch, ready, evidence):
    ready.mkdir()
    assemble(image, scratch, ready / "package", evidence)
    proof, artifacts, rule_set = mac_build(scratch)
    shutil.copytree(artifacts, ready / "web")
    write_json(ready / "build.json", {"commit": revision(), "proof": str(proof),
                                     "rule_set": rule_set, "builder": image})


def deploy_prepared(scratch, ready, evidence, args):
    built = json.loads((ready / "build.json").read_text())
    assert built["commit"] == revision(), "prepare the service and players again for this revision"
    with tempfile.TemporaryDirectory(prefix="thrum-operator-package-") as outside:
        package = Path(outside).resolve()
        assert not package.is_relative_to(ROOT)
        shutil.copytree(ready / "package", package, symlinks=True, dirs_exist_ok=True)
        play(built["builder"], package, scratch, evidence, Path(built["proof"]), ready / "web", built["rule_set"],
             args.udp_bind_ip, args.advertised_ip)


def tcp_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def udp_ports():
    for _ in range(50):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as low, \
             socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as high:
            low.bind(("127.0.0.1", 0))
            base = low.getsockname()[1]
            try:
                high.bind(("127.0.0.1", base + 1))
            except (OSError, OverflowError):
                continue
            return base, base + 1
    raise RuntimeError("no loopback UDP pair available")


def await_value(action, label, timeout=30):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if result := action():
            return result
        time.sleep(0.1)
    raise RuntimeError(f"timed out waiting for {label}")


def request(port, path, body=None):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        args = {} if body is None else dict(body=json.dumps(body), headers={"Content-Type": "application/json"})
        connection.request("GET" if body is None else "POST", path, **args)
        with connection.getresponse() as answer:
            return answer.status, json.loads(answer.read())
    finally:
        connection.close()


def rows(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines(keepends=True)
            if line.startswith("{") and line.endswith("\n")]


def event(rows_, name):
    return [row for row in rows_ if row["event"] == name]


def digests(rows_):
    return {row["tick"]: row["digest"] for row in event(rows_, "digest")}


def state(path, prefix):
    return next((row for row in event(rows(path), "state") if row["state"].startswith(prefix)), None)


@contextmanager
def child(args, log, error):
    with log.open("w") as stdout, error.open("w") as stderr:
        process = subprocess.Popen(list(map(str, args)), stdout=stdout, stderr=stderr)
    try:
        yield process
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=6)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)


def host_events(log, port):
    prefix = f"host {port} stdout "
    return [json.loads(line[len(prefix):]) for line in log.read_text().splitlines(keepends=True)
            if line.startswith(prefix + "{") and line.endswith("\n")]


def compare(log, port, peers, start, evidence):
    ticks = range(start, start + TICKS)

    def complete():
        all_digests = [digests(host_events(log, port)), *(digests(rows(peer)) for peer in peers)]
        return all_digests if all(all(tick in values for tick in ticks) for values in all_digests) else None

    host, *players = await_value(complete, f"{TICKS} common consecutive ticks on host port {port}", 90)
    with (evidence / f"digests-{port}.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["tick", "linux-host", *(peer.stem for peer in peers)])
        for tick in ticks:
            writer.writerow([tick, host[tick], *(p[tick] for p in players)])
    assert all(host[tick] == player[tick] for player in players for tick in ticks), f"digest mismatch on {port}"
    assert not event(host_events(log, port), "divergence")
    return {"start": start, "end": ticks[-1], "ticks": TICKS, "players": [peer.stem for peer in peers]}


def inspect_image(cid, package, evidence):
    (evidence / "package-list.txt").write_text("\n".join(
        f"{path.relative_to(package)} {path.stat().st_size} bytes" for path in sorted(package.rglob("*"))
    ) + "\n")
    image_id = docker("inspect", "-f", "{{.Image}}", cid)
    image = json.loads(docker("image", "inspect", image_id))[0]
    assert (image["Os"], image["Architecture"]) == ("linux", "arm64")
    assert image["Config"]["User"] == "65532:65532"
    assert image["Config"]["Entrypoint"] == ["/match/thrum-matches"]
    write_json(evidence / "image.json", {
        "commit": revision(), "id": image_id, "os": image["Os"], "architecture": image["Architecture"],
        "bytes": image["Size"], "user": image["Config"]["User"], "entrypoint": image["Config"]["Entrypoint"],
        "env": image["Config"]["Env"], "layers": image["RootFS"]["Layers"],
    })
    deployed = json.loads(docker("inspect", cid))[0]
    assert not deployed["Mounts"]
    write_json(evidence / "ports.json", deployed["NetworkSettings"]["Ports"])
    with subprocess.Popen(["docker", "export", cid], stdout=subprocess.PIPE) as exported:
        with tarfile.open(fileobj=exported.stdout, mode="r|") as archive, (evidence / "image-list.txt").open("w") as listing:
            for member in archive:
                print(member.name, member.size, member.uid, member.gid, member.linkname, file=listing)
        assert exported.wait() == 0


def docker_sample(image, cid, pids):
    result = json.loads(docker("run", "--rm", f"--pid=container:{cid}", f"--network=container:{cid}",
                               "--entrypoint", "python3", image, "-c", PROC_SAMPLE, 1, *pids))
    assert all(sample["uid"] == 65532 for sample in result["samples"]), result
    assert result["samples"][0]["command"] == "/match/thrum-matches"
    assert all(sample["command"] == "host/host" for sample in result["samples"][1:])
    return result


def create(http, advertised, rule_set):
    status, payload = request(http, "/create", {"rule_set": rule_set})
    assert status == 200, (status, payload)
    ticket = payload["ticket"]
    _, address, cert = ticket.split("@")
    ip, port = address.rsplit(":", 1)
    assert ip == advertised and len(cert) == 64, address
    return payload["code"], ticket, int(port), cert


def play(image, package, scratch, evidence, proof, artifacts, rule_set, udp_bind, advertised):
    http, page = tcp_port(), tcp_port()
    while page == http:
        page = tcp_port()
    low, high = udp_ports()
    env = package / ".env"
    env.write_text(re.sub(r"^THRUM_(HTTP_PORT|UDP_BIND_IP|MATCH_PUBLIC_IP|MATCH_PORTS)=.*\n",
                          "", env.read_text(), flags=re.MULTILINE) + f"""
THRUM_HTTP_PORT={http}
THRUM_UDP_BIND_IP={udp_bind}
THRUM_MATCH_PUBLIC_IP={advertised}
THRUM_MATCH_PORTS={low}-{high}
THRUM_MATCH_ORIGINS=http://127.0.0.1:{page}
""")
    compose = ["docker", "compose", "-p", f"match-proof-{secrets.token_hex(4)}"]
    log = evidence / "service.log"
    cid = None
    try:
        run(*compose, "up", "--build", "-d", cwd=package)
        cid = output(*compose, "ps", "-q", cwd=package)
        assert cid
        inspect_image(cid, package, evidence)
        ports = json.loads((evidence / "ports.json").read_text())
        for port in (low, high):
            assert ports[f"{port}/udp"] == [{"HostIp": udp_bind, "HostPort": str(port)}], ports

        def healthy():
            try:
                return request(http, "/health") == (200, {"in_use": 0, "allowed": 8})
            except OSError:
                return False

        await_value(healthy, "HTTP through the published service port")
        with child(["docker", "logs", "--follow", cid], log, evidence / "service.stderr"):
            one, two = (create(http, advertised, rule_set) for _ in range(2))
            assert {one[2], two[2]} == {low, high} and one[0] != two[0] and one[3] != two[3]
            assert request(http, "/health") == (200, {"in_use": 2, "allowed": 8})
            pids = []
            for match in (one, two):
                start = await_value(lambda: re.search(rf"^host {match[2]} start pid=(\d+)$",
                                                     log.read_text(), flags=re.MULTILINE), "host PID")
                pids.append(start[1])
            results = join_and_stop(image, cid, pids, http, page, one, two, rule_set, proof, artifacts,
                                    scratch, evidence, log, compose, package)
            write_json(evidence / "container-match.json", {
                "commit": revision(), "time_utc": datetime.now(timezone.utc).isoformat(),
                "container": cid, "package_build_context": str(package), "proof_crowd_bodies": BODIES,
                "clients": ["mac-first", "chrome", "mac-second"],
                "published_ticket_addresses": [match[1].split("@")[1] for match in (one, two)],
                **results,
            })
    finally:
        if cid is not None:
            (evidence / "service-complete.log").write_text(docker("logs", cid) + "\n")
        run(*compose, "down", "--rmi", "local", cwd=package)


def join_and_stop(image, cid, pids, http, page, one, two, rule_set, proof, artifacts,
                  scratch, evidence, log, compose, package):
    mac1, mac2, chrome = [evidence / f"{peer}.jsonl" for peer in ("mac-first", "mac-second", "chrome")]
    for path in (mac1, mac2, chrome):
        path.write_text("")
    marker = scratch / "continue"
    page_control = scratch / "page-control"
    marker.touch()
    page_control.touch()

    def mac(match, destination):
        status, found = request(http, "/resolve", {"code": match[0], "rule_set": rule_set})
        assert (status, found) == (200, {"ticket": match[1]})
        return child([proof, "socket-client", found["ticket"], BODIES, "bbr", marker,
                      scratch / f"{destination.stem}.token", "seeded"],
                     destination, destination.with_suffix(".stderr"))

    web = ["node", ROOT / "scripts/session_socket_browser.mjs", scratch / "browser-profile",
           artifacts, chrome, marker, page_control, f"http://127.0.0.1:{http}", BODIES,
           "seeded", "hosted", one[0], rule_set, page]
    with mac(one, mac1), mac(two, mac2), child(web, evidence / "chrome-driver.log", chrome.with_suffix(".stderr")) as browser:
        playing = [await_value(lambda: state(path, "Playing"), f"{path.stem} playing", 45)
                   for path in (mac1, mac2, chrome)]
        assert playing[0]["slot"] != playing[2]["slot"]
        assert [row["ticket"] for row in event(rows(chrome), "resolve")] == [one[1]]
        before = docker_sample(image, cid, pids)
        write_json(evidence / "process-before.json", before)
        for port in (one[2], two[2]):
            assert any(line.split()[1:2] == [f"00000000:{port:04X}"] for line in before["udp"]), (port, before)
        first = compare(log, one[2], [mac1, chrome], max(playing[0]["tick"], playing[2]["tick"]) + 20, evidence)
        second = compare(log, two[2], [mac2], playing[1]["tick"] + 20, evidence)
        after = docker_sample(image, cid, pids)
        write_json(evidence / "process-after.json", after)
        run(*compose, "stop", cwd=package)
        ended = {path.stem: await_value(lambda: state(path, "Ended(Stopped,"), f"{path.stem} stopped", 10)
                 for path in (mac1, chrome, mac2)}
        assert all(not state(path, "Closed(") for path in (mac1, chrome, mac2))
        page_control.write_text("exit")
        assert browser.wait(timeout=10) == 0
    terminal = json.loads(docker("inspect", "-f", "{{json .State}}", cid))
    assert not terminal["Running"] and terminal["ExitCode"] == 0 and terminal["Pid"] == 0, terminal
    final_log = docker("logs", cid)
    for port in (one[2], two[2]):
        assert f"host {port} exit exit status: 0" in final_log, final_log[-4000:]
    a, b = before["samples"][1], after["samples"][1]
    wall = after["monotonic"] - before["monotonic"]
    cpu = (b["cpu_ticks"] - a["cpu_ticks"]) / after["cpu_ticks_per_second"]
    assert wall > 0 and cpu > 0
    return {"first_match": first, "second_match": second, "client_stop_reasons": ended,
            "terminal_container_state": terminal, "first_host_under_load": {
                "pid": a["pid"], "sample_seconds": wall, "cpu_seconds": cpu,
                "percent_of_one_cpu": 100 * cpu / wall, "rss_before": a["rss"], "rss_after": b["rss"],
            }}


def check_match_receipt(evidence):
    match = json.loads((evidence / "container-match.json").read_text())
    image = json.loads((evidence / "image.json").read_text())
    ports = json.loads((evidence / "ports.json").read_text())
    assert match["commit"] == image["commit"]
    assert proof_source_matches(match["commit"], conformance_only=False), "The container proof must be run on the changed inputs"
    assert (image["os"], image["architecture"], image["user"]) == ("linux", "arm64", "65532:65532")
    assert image["bytes"] > 0
    app_files = {line.split()[0].lstrip("./") for line in (evidence / "image-list.txt").read_text().splitlines()
                 if line.split()[0].lstrip("./").startswith("match/")}
    assert app_files == {"match/host", "match/host/host", "match/thrum-matches"}
    assert not Path(match["package_build_context"]).is_relative_to(ROOT)
    assert match["proof_crowd_bodies"] == BODIES
    for key, address in zip(("first_match", "second_match"), match["published_ticket_addresses"], strict=True):
        port = address.rsplit(":", 1)[1]
        assert ports[f"{port}/udp"][0]["HostPort"] == port
        group = match[key]
        with (evidence / f"digests-{port}.csv").open() as stream:
            data = list(csv.reader(stream))
        assert data[0] == ["tick", "linux-host", *group["players"]]
        assert len(data) == TICKS + 1 and group["end"] - group["start"] + 1 == TICKS
        for tick, row in enumerate(data[1:], group["start"]):
            assert row[0] == str(tick) and len(row) == len(data[0]) and len(set(row[1:])) == 1
    stopped = match["client_stop_reasons"]
    assert set(stopped) == {"mac-first", "chrome", "mac-second"}
    assert all(row["state"].startswith("Ended(Stopped,") for row in stopped.values())
    terminal = match["terminal_container_state"]
    assert not terminal["Running"] and terminal["ExitCode"] == terminal["Pid"] == 0
    assert match["first_host_under_load"]["cpu_seconds"] > 0
    for data in (evidence / "process-before.json", evidence / "process-after.json"):
        samples = json.loads(data.read_text())["samples"]
        assert len(samples) == 3 and samples[0]["pid"] == 1
        assert all(sample["uid"] == 65532 for sample in samples)
    print(f"Verified container match receipt from {match['commit']} against {revision()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("linux-conformance", "container-match", "conformance-receipt",
                                           "container-receipt", "prepare", "mac-build"))
    parser.add_argument("--evidence", required=True, type=Path)
    parser.add_argument("--prepared", type=Path, help="directory to save or reuse the build before taking the Chrome lock")
    parser.add_argument("--udp-bind-ip", default="127.0.0.1")
    parser.add_argument("--advertised-ip", default="127.0.0.1")
    args = parser.parse_args()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    if args.action == "conformance-receipt":
        receipt(evidence)
        return
    if args.action == "container-receipt":
        check_match_receipt(evidence)
        return
    scratch_root = ROOT / "tmp" / "match-hosting-linux"
    scratch_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch_root) as tmp:
        scratch = Path(tmp)
        if args.action == "mac-build":
            mac_build(scratch)
            return
        assert platform.system() == "Darwin" and platform.machine() == "arm64"
        if args.action == "container-match" and args.prepared is not None:
            deploy_prepared(scratch, args.prepared.resolve(), evidence, args)
            return
        image = builder_image()
        print(f"commit {revision()}, Linux builder image {image}", flush=True)
        if args.action == "linux-conformance":
            conformance(image, scratch, evidence)
        elif args.action == "prepare":
            if args.prepared is None:
                parser.error("prepare requires --prepared")
            prepare(image, scratch, args.prepared.resolve(), evidence)
        else:
            ready = scratch / "prepared"
            prepare(image, scratch, ready, evidence)
            deploy_prepared(scratch, ready, evidence, args)


if __name__ == "__main__":
    main()
