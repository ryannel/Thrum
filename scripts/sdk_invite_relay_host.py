#!/usr/bin/env python3
"""Proof-only match-service host: runs a contract host behind TRANSPORT's A0 relay.

The match service starts this program as its host with the launch contract's three values. It
starts the real host (its arguments: the game's built windowless host, as an operator runs an exported
one) on another loopback port, passing the contract as the launch options `thrum serve` would pass, puts `transport_relay.py` on the
port the service assigned, and reports the real host's ticket readdressed to that port. Every
player then reaches the match through the relay's A0 conditions, while the service, the contract
and the host are unchanged. Closing this program's input closes the real host's input.
"""
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import threading
import time

SCRIPTS = Path(__file__).resolve().parent


def free_udp_port(host):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        probe.bind((host, 0))
        return probe.getsockname()[1]


def contract_options(bind):
    return ["--thrum-host-bind", bind,
            "--thrum-host-empty-seconds", os.environ["THRUM_HOST_EMPTY_SECONDS"],
            "--thrum-host-longest-seconds", os.environ["THRUM_HOST_LONGEST_SECONDS"]]


def main():
    bind = os.environ["THRUM_HOST_BIND"]
    if os.environ.get("THRUM_INVITE_NO_RELAY"):
        os.execvp(sys.argv[1], sys.argv[1:] + contract_options(bind))
    host, port = bind.rsplit(":", 1)
    folder = Path(os.environ.get("THRUM_INVITE_RELAY_DIR", "."))
    folder.mkdir(parents=True, exist_ok=True)
    stamp = f"{port}-{os.getpid()}"
    inner = f"{host}:{free_udp_port(host)}"
    child = subprocess.Popen(sys.argv[1:] + contract_options(inner), stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    relay_log = folder / f"relay-{stamp}.jsonl"
    relay = subprocess.Popen(
        [sys.executable, SCRIPTS / "transport_relay.py", "--host", inner, "--listen", bind,
         "--seed", str(int(port)), "--output", folder / f"relay-{stamp}.json"],
        stdout=relay_log.open("w"), stderr=subprocess.STDOUT)

    def stop_relay():
        if relay.poll() is None:
            relay.send_signal(signal.SIGTERM)
            try:
                relay.wait(timeout=5)
            except subprocess.TimeoutExpired:
                relay.kill()

    def forward_input():
        # Closed input means stop: pass the close on.
        for line in sys.stdin.buffer:
            try:
                child.stdin.write(line)
                child.stdin.flush()
            except OSError:
                return
        try:
            child.stdin.close()
        except OSError:
            pass

    def terminate(*_):
        if child.poll() is None:
            child.terminate()
        stop_relay()
        sys.exit(143)

    signal.signal(signal.SIGTERM, terminate)
    deadline = time.monotonic() + 10
    while not relay_log.read_text().strip():
        if relay.poll() is not None or time.monotonic() > deadline:
            child.stdin.close()
            child.wait()
            return 1
        time.sleep(0.02)
    first = child.stdout.readline()
    try:
        report = json.loads(first)
        version, address, fingerprint = report["ticket"].split("@")
        assert address == inner, (address, inner)
        report["ticket"] = "@".join((version, bind, fingerprint))
        line = json.dumps(report, separators=(",", ":")) + "\n"
    except (ValueError, KeyError, AssertionError):
        line = first.decode(errors="replace")
    (folder / f"host-{stamp}.json").write_text(json.dumps(
        {"assigned": bind, "inner": inner, "reported": first.decode(errors="replace").strip(),
         "readdressed": line.strip(), "relay_pid": relay.pid, "host_pid": child.pid}) + "\n")
    sys.stdout.write(line)
    sys.stdout.flush()
    threading.Thread(target=forward_input, daemon=True).start()
    for rest in child.stdout:
        sys.stderr.buffer.write(rest)
    code = child.wait()
    stop_relay()
    return code


if __name__ == "__main__":
    sys.exit(main())
