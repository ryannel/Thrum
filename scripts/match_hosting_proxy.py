#!/usr/bin/env python3
"""Prove the guide’s HTTPS admission rules against its Linux Compose recipe."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import secrets
import shutil
import subprocess
import tempfile

from match_hosting_linux import (
    ROOT, assemble, await_value, builder_image, docker, output, revision, run, tcp_port, udp_ports, write_json,
)

PROXY = ROOT / "crates/thrum-matches/deploy/proxy"
ORIGIN = "https://game.example"
# Linux source dependencies of the recipe's service and socket proof host.
SOURCES = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo", "crates/thrum-core",
           "crates/thrum-matches", "crates/thrum-network", "crates/thrum-sim2d",
           "crates/thrum-transport", "examples/crowd-2d", "examples/match-proof")
PACKAGE_INPUTS = (*SOURCES, "scripts/package_match_hosting.py")
PROOF_INPUTS = (*PACKAGE_INPUTS, "scripts/match_hosting_proxy.py", "scripts/match_hosting_linux.py",
                "docs/MATCH-HOSTING.md")
PROXY_PATHSPEC = ":(exclude)crates/thrum-matches/deploy/proxy"


def unchanged(commit, inputs, exclude_proxy=False):
    paths = [*inputs]
    if exclude_proxy:
        paths.append(PROXY_PATHSPEC)
    return not output("git", "diff", "--name-only", commit, "--", *paths, cwd=ROOT)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def content(config, values):
    """Replace active settings without inheriting the caller's environment."""
    return ("\n".join(line for line in config.splitlines() if line.partition("=")[0] not in values)
            + "\n" + "\n".join(f"{key}={value}" for key, value in values.items()) + "\n")


def tls(scratch):
    bundle = scratch / "run"
    bundle.mkdir()
    ext = scratch / "tls.ext"
    # The throwaway root is installed only in the proof clients' private trust pool.
    ext.write_text("subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n")
    with (scratch / "openssl.log").open("wb") as log:
        def openssl(*args):
            run("openssl", *args, cwd=bundle, stdout=log, stderr=log)
        openssl("req", "-new", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=Thrum WP6 local proof root", "-keyout", "../root.key", "-out", "root.pem")
        openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost",
                "-keyout", "edge.key", "-out", "../edge.csr")
        openssl("x509", "-req", "-in", "../edge.csr", "-CA", "root.pem", "-CAkey", "../root.key",
                "-CAcreateserial", "-CAserial", "../root.srl", "-days", "1", "-extfile", ext, "-out", "edge.pem")
    return bundle


def live(scratch, evidence, prepared, package_commit, linux_image):
    assert unchanged(revision(), PROOF_INPUTS), "commit changed proof inputs before running on the target"
    assert (platform.system(), platform.machine()) == ("Darwin", "arm64")
    assert docker("info", "--format", "{{.OSType}}/{{.Architecture}}") == "linux/aarch64"
    package = scratch / "operator-package"
    image = linux_image or builder_image()
    if prepared is None:
        package_commit = revision()
        assemble(image, scratch, package, evidence)
    else:
        assert package_commit and unchanged(package_commit, PACKAGE_INPUTS, exclude_proxy=True), (
            "prepared package must come from the current Linux build inputs"
        )
        shutil.copytree(prepared, package, symlinks=True)

    # Compile the exact checked-out edge and witness for the Linux arm64 target.
    bundle = tls(scratch)
    run("go", "test", "-c", "-o", bundle / "edge-proof", cwd=PROXY,
        env=os.environ | {"GOOS": "linux", "GOARCH": "arm64", "CGO_ENABLED": "0", "GOTOOLCHAIN": "local"})
    tag = f"match-proxy-{secrets.token_hex(4)}"
    service = None
    proof = None
    docker("network", "create", tag)
    env = package / ".env"
    base = package / "compose.yaml"
    override = package / "proof.compose.yaml"
    override.write_text(f"networks:\n  default:\n    name: {tag}\n    external: true\n")
    compose = ["docker", "compose", "-p", tag, "-f", base, "-f", override]

    # Compose's shell environment otherwise overrides substitutions in .env.
    compose_env = {key: val for key, val in os.environ.items() if not key.startswith(("THRUM_", "COMPOSE_"))}
    try:
        # Keep the trust boundary exact, rather than trusting the entire bridge CIDR.
        proof = docker("run", "-d", "--network", tag, "--entrypoint", "sleep", image, "infinity")
        ip = docker("inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", proof)
        port = tcp_port()
        low, high = udp_ports()
        values = {
            "THRUM_HTTP_BIND_IP": "127.0.0.1",
            "THRUM_HTTP_PORT": str(port),
            "THRUM_MATCH_PORTS": f"{low}-{high}",
            "THRUM_MATCH_ORIGINS": ORIGIN,
            "THRUM_MATCH_PROXIES": ip,
            "THRUM_MATCH_PROXY_HEADER": "X-Thrum-Client-IP",
            "THRUM_MATCH_UNFINISHED": "3",
            "THRUM_MATCH_UNFINISHED_PER_IP": "2",
            "THRUM_MATCH_REQUEST_MS": "8000",
            "THRUM_MATCH_REQUEST_LOGS": "true",
        }
        env.write_text(content(env.read_text(), values))
        (evidence / "compose.yaml").write_text(output(*compose, "config", cwd=package, env=compose_env) + "\n")
        run(*compose, "up", "--build", "-d", cwd=package, env=compose_env)
        service = output(*compose, "ps", "-q", cwd=package, env=compose_env)
        upstream = "http://matches:8080"
        await_value(lambda: "listening 0.0.0.0:8080" in docker("logs", service, stderr=subprocess.STDOUT),
                    "Linux match service listener")
        identity = docker("exec", proof, "uname", "-s", "-m")
        assert identity == "Linux aarch64"
        service_image = docker("inspect", "-f", "{{.Image}}", service)
        runtime = docker("image", "inspect", "-f", "{{.Os}}/{{.Architecture}} {{.Config.User}}", service_image)
        assert runtime == "linux/arm64 65532:65532"
        run("docker", "cp", str(bundle) + "/.", f"{proof}:/tmp")
        rule = json.loads(output("docker", "exec", service, "/match/host/host", "identity"))["crowd"]
        config = {
            "commit": revision(), "package_commit": package_commit, "time_utc": datetime.now(timezone.utc).isoformat(),
            "target": "Linux aarch64 Docker on Apple Silicon Mac", "kernel": identity, "runtime": runtime,
            "docker_server": docker("version", "--format", "{{.Server.Version}}"), "runtime_image": service_image,
            "go": output("go", "version"), "service_sha256": sha(package / "thrum-matches"),
            "host_sha256": sha(package / "host/host"), "witness_binary_sha256": sha(bundle / "edge-proof"),
            "tls_root_sha256": sha(bundle / "root.pem"), "tls_leaf_sha256": sha(bundle / "edge.pem"),
            "proxy": {"upstream": upstream, "origin": ORIGIN, "per_client": 2, "protocol": "HTTP/1.1 over TLS"},
            "service": values,
        }
        options = dict(PROOF_UPSTREAM=upstream, PROOF_RULE=rule, PROOF_CERT="/tmp/edge.pem",
                       PROOF_KEY="/tmp/edge.key", PROOF_CA="/tmp/root.pem")
        command = ["docker", "exec", *(arg for item in options.items() for arg in ("-e", "=".join(item))),
                   proof, "/tmp/edge-proof", "-test.v", "-test.timeout=30s"]
        result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        (evidence / "proxy-test.log").write_text(result.stdout)
        if result.returncode:
            raise RuntimeError(result.stdout)
        raw, = (line.removeprefix("PROXY-PROOF ") for line in result.stdout.splitlines()
                if line.startswith("PROXY-PROOF "))
        config.update(json.loads(raw))
        config["service_log"] = docker("logs", service, stderr=subprocess.STDOUT).splitlines()
        verify(config)
        write_json(evidence / "proxy-admission.json", config)
    finally:
        if service:
            (evidence / "service.log").write_text(docker("logs", service, stderr=subprocess.STDOUT) + "\n")
        try:
            run(*compose, "down", "--rmi", "local", cwd=package, env=compose_env)
        finally:
            if proof:
                docker("rm", "-f", proof)
            docker("network", "rm", tag)


def verify(record):
    assert record["kernel"] == "Linux aarch64" and record["runtime"] == "linux/arm64 65532:65532"
    assert record["proxy"]["per_client"] == 2
    assert record["service"]["THRUM_MATCH_UNFINISHED"] == "3"
    assert record["service"]["THRUM_MATCH_UNFINISHED_PER_IP"] == "2"
    assert record["peak_forwarded_per_client"] == {
        "127.0.0.2": 2, "127.0.0.3": 1, "127.0.0.4": 1, "127.0.0.5": 1,
    }
    events = record["events"]
    by_side = {(e["side"], e["request"]): (i, e) for i, e in enumerate(events)}
    assert len(by_side) == len(events)
    assert all(by_side["forward", e["request"]][1]["client"] == e["client"]
               for e in events if e["side"] == "https" and not e["request"].startswith("excess-"))

    def check(side, name, status, origin=None, body=None):
        i, e = by_side[side, name]
        got = e["answer"]
        assert got["status"] == status, e
        assert got["headers"].get("Access-Control-Allow-Origin") == ([origin] if origin else None), e
        if body is not None:
            assert json.loads(got["body"]) == body, e
        return i

    for n in range(1, 5):
        for side in ("https", "upstream"):
            check(side, f"preflight-{n}", 204, ORIGIN)
    created = json.loads(by_side["direct", "create"][1]["answer"]["body"])
    assert by_side["direct", "create"][1]["answer"]["status"] == 200 and created["code"] and created["ticket"]
    ticket = {"ticket": created["ticket"]}
    check("direct", "original", 200, ORIGIN, ticket)
    friend = check("https", "friend", 200, ORIGIN, ticket)
    check("upstream", "friend", 200, ORIGIN, ticket)
    busy = {"reason": "busy"}
    for n in (1, 2):
        name = f"excess-{n}"
        held = f"shared-held-{n}"
        assert by_side["head-written-body-pending", held][0] < friend < check("https", held, 200, ORIGIN, ticket)
        assert by_side["proxy-refusal-pending", name][0] < friend < check("https", name, 503, ORIGIN, busy)
        assert ("forward", name) not in by_side
    global_busy = check("https", "total-busy", 503, body=busy)
    check("upstream", "total-busy", 503, body=busy)
    recovered = check("https", "after-release", 200, ORIGIN, ticket)
    check("upstream", "after-release", 200, ORIGIN, ticket)
    for n in (1, 2, 3):
        name = f"total-held-{n}"
        assert by_side["head-written-body-pending", name][0] < global_busy
        assert global_busy < check("https", name, 200, ORIGIN, ticket) < recovered
    assert sum("request busy unfinished=3" in row for row in record["service_log"]) == 1
    assert any("request answered unfinished=3" in row for row in record["service_log"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("proxy-admission", "receipt"))
    parser.add_argument("--evidence", required=True, type=Path)
    parser.add_argument("--prepared", type=Path, help="already built operator's package (requires --package-commit)")
    parser.add_argument("--package-commit")
    parser.add_argument("--linux-image", help="reuse a local Linux arm64 builder image")
    args = parser.parse_args()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    if args.action == "receipt":
        record = json.loads((evidence / "proxy-admission.json").read_text())
        assert unchanged(record["commit"], PROOF_INPUTS), "live proof predates a change to its inputs"
        verify(record)
        print(f"Verified Linux arm64 HTTPS admission proof from {record['commit']} against {revision()}")
    else:
        tmp = ROOT / "tmp" / "match-hosting-proxy"
        tmp.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=tmp) as scratch:
            live(Path(scratch), evidence, args.prepared, args.package_commit, args.linux_image)


if __name__ == "__main__":
    main()
