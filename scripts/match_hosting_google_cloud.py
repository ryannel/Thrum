#!/usr/bin/env python3
"""Replay WP7 on loopback. No Google account, provider credentials, or public routes."""

import argparse
from contextlib import contextmanager, ExitStack
from concurrent.futures import ThreadPoolExecutor
from hashlib import file_digest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import platform
import re
import socket
import subprocess
import tempfile
import threading
import time
from urllib.error import HTTPError, URLError
from urllib.request import build_opener, ProxyHandler, Request

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate/evidence/MATCH-HOSTING/WP7"
SCRATCH = ROOT / "tmp/match-hosting-wp7"
PROJECT = "thrum-fixture"
ZONE = "europe-north1-a"
CLIENT = "192.0.2.7"
CLIENT_ZONES = {CLIENT: ZONE, "198.51.100.8": "asia-east1-c"}
DEFAULT_ZONE = "us-west1-b"
FIXTURE_ZONES = {*CLIENT_ZONES.values(), DEFAULT_ZONE}
BODY_COUNT = "64"
ZONAL = re.compile(rf"/compute/v1/projects/{PROJECT}/zones/([^/]+)/(instances|operations)(?:/([^?]+))?(?:\?requestId=([a-f0-9-]+))?")
UUID = re.compile(r"[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}")
DIRECT = build_opener(ProxyHandler({}))


def expect(check, label, timeout=12):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        if result := check():
            return result
        time.sleep(0.01)
    raise AssertionError(f"Timed out waiting for {label}")


def http(address, path, body=None, client=None):
    data = None if body is None else json.dumps(body).encode()
    request = Request(f"http://{address}{path}", data=data,
                      headers={"Content-Type": "application/json", "X-Fixture-Client": client or CLIENT})
    try:
        with DIRECT.open(request, timeout=8) as response:
            return response.status, json.load(response)
    except HTTPError as error:
        return error.code, json.load(error)


def json_rows(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines(keepends=True)
            if line.startswith("{") and line.endswith("\n")]


def events(path, event):
    return [row for row in json_rows(path) if row["event"] == event]


def digest_rows(path):
    return {row["tick"]: row for row in events(path, "digest")}


def matching(host, player, floor=0):
    hosts, players = digest_rows(host), digest_rows(player)
    for tick in sorted(hosts.keys() & players.keys()):
        series = range(tick, tick + 8)
        if tick > floor and all(t in hosts and t in players for t in series):
            pairs = [{"tick": t, "host": hosts[t], "client": players[t]} for t in series]
            assert all(row["host"]["digest"] == row["client"]["digest"] for row in pairs), pairs
            return pairs
    return None


def stop_process(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=3)


class Supervisor:
    """Owns the host's stdin, first report, output drains, and exit observation."""

    def __init__(self, proof, instance_id, metadata, output, name):
        self.instance_id = instance_id
        self.stop_wait = int(metadata["THRUM_HOST_STOP_MS"]) / 1000
        self.report = None
        self.output = output / f"{name}-host.jsonl"
        with (output / f"{name}-host.stderr").open("w") as stderr:
            self.child = subprocess.Popen([proof, "hosted", BODY_COUNT],
                                          env={**os.environ, **metadata},
                                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                          stderr=stderr, text=True)
        self.host_id = f"{instance_id}/{self.child.pid}"
        self.worker = threading.Thread(target=self.drain, daemon=True)
        self.worker.start()
        self.watchdog = threading.Timer(int(metadata["THRUM_HOST_LONGEST_SECONDS"])
                                        + 1,
                                        self.close)
        self.watchdog.daemon = True
        self.watchdog.start()

    def drain(self):
        with self.child.stdout as rows:
            first = rows.readline(4097)
            if len(first) <= 4096 and first.endswith("\n"):
                self.report = json.loads(first)
            with self.output.open("w", buffering=1) as log:
                # The first report is served privately, not copied into host diagnostics.
                for row in rows:
                    log.write(row)

    def state(self):
        code = self.child.poll()
        return dict(instance_id=self.instance_id, host_id=self.host_id,
                    state="exited" if code is not None else "running" if self.report else "starting",
                    exit_status=code, report=self.report, supervisor_pid=os.getpid())

    def close(self):
        self.watchdog.cancel()
        self.child.stdin.close()
        if self.child.poll() is None:
            try:
                self.child.wait(timeout=self.stop_wait)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait(timeout=3)
        self.worker.join(timeout=3)


class StandIn:
    """Zonal operation state and the separate private supervisor endpoint."""

    def __init__(self, proof, output, hold_first_insert):
        self.proof = proof
        self.output = output
        self.history = []
        self.instances = {}
        self.supervisors = {}
        self.inserts = {}
        self.deletes = {}
        self.lock = threading.Lock()
        self.release_first_reply = threading.Event()
        self.hold_first_insert = hold_first_insert
        self.finish_insert = not hold_first_insert
        self.finish_delete = True
        self.show_report = True
        self.endpoints = ExitStack()

    def snapshot(self):
        with self.lock:
            return {"inventory": list(self.instances.values()),
                    "supervisors": {name: supervisor.state()
                                    for name, supervisor in self.supervisors.items()
                                    if name in self.instances},
                    "inserts": [entry.copy() for entry in self.inserts.values()],
                    "deletes": [entry.copy() for entry in self.deletes.values()]}

    def start_instance(self, entry):
        name = entry["name"]
        if name not in self.instances:
            identifier = str(len(self.supervisors) + 171)
            self.supervisors[name] = Supervisor(self.proof, identifier, entry["metadata"], self.output, name)
            self.instances[name] = {
                "name": name, "zone": entry["zone"], "id": identifier, "status": "RUNNING",
                "networkInterfaces": [{"accessConfigs": [{"natIP": "127.0.0.1"}]}],
            }

    def compute(self, method, path, body):
        match = ZONAL.fullmatch(path)
        assert match, (method, path)
        zone, resource, name, request_id = match.groups()
        assert zone in FIXTURE_ZONES, path
        with self.lock:
            code, result, hold = self.compute_locked(method, zone, resource, name, request_id, body)
            self.history.append({"method": method, "path": path, "body": body, "status": code,
                                 "response": result, "withheld": hold,
                                 "inventory": list(self.instances)})
        if hold:
            self.release_first_reply.wait(10)
            return None
        return code, result

    def compute_locked(self, method, zone, resource, name, request_id, body):
        if method == "POST" and resource == "instances" and name is None:
            assert request_id and UUID.fullmatch(request_id)
            assert body["name"] == f"thrum-{request_id}"
            assert body["machineType"] == f"zones/{zone}/machineTypes/e2-small"
            metadata = {row["key"].upper().replace("-", "_"): row["value"]
                        for row in body["metadata"]["items"]}
            if request_id in self.inserts:
                entry = self.inserts[request_id]
                assert (zone, body["name"], metadata) == (entry["zone"], entry["name"], entry["metadata"])
                entry["attempts"] += 1
                hold = False
            else:
                hold = self.hold_first_insert and not self.inserts
                entry = dict(name=body["name"], zone=zone, id=request_id, metadata=metadata,
                             operation=f"insert-{len(self.inserts) + 1}", attempts=1, complete=False)
                self.inserts[request_id] = entry
            return 200, {"name": entry["operation"], "status": "PENDING"}, hold
        if method == "GET" and resource == "instances":
            instance = self.instances.get(name)
            return (200, instance, False) if instance and instance["zone"] == zone else (404, {}, False)
        if method == "DELETE" and resource == "instances":
            assert request_id and UUID.fullmatch(request_id) and request_id not in self.inserts
            if name not in self.instances or self.instances[name]["zone"] != zone:
                return 404, {}, False
            if request_id not in self.deletes:
                self.deletes[request_id] = dict(name=name, zone=zone, id=request_id,
                                               operation=f"delete-{len(self.deletes) + 1}", complete=False)
            entry = self.deletes[request_id]
            assert (entry["name"], entry["zone"]) == (name, zone)
            return 200, {"name": entry["operation"], "status": "PENDING"}, False
        assert method == "GET" and resource == "operations", (method, resource, name)
        for entry in self.inserts.values():
            if (entry["operation"], entry["zone"]) == (name, zone):
                if self.finish_insert and not entry["complete"]:
                    self.start_instance(entry)
                    entry["complete"] = True
                return 200, {"name": name, "status": "DONE" if entry["complete"] else "RUNNING"}, False
        for entry in self.deletes.values():
            if (entry["operation"], entry["zone"]) == (name, zone):
                if self.finish_delete and not entry["complete"]:
                    self.supervisors[entry["name"]].close()
                    self.instances.pop(entry["name"])
                    entry["complete"] = True
                return 200, {"name": name, "status": "DONE" if entry["complete"] else "RUNNING"}, False
        return 404, {}, False

    def supervisor(self, method, path, body):
        _, resource, zone, name = path.split("/")
        assert method == "GET" and resource == "status" and zone in FIXTURE_ZONES and body is None
        with self.lock:
            instance = self.instances.get(name)
            status = self.supervisors[name].state() if instance and instance["zone"] == zone else None
            if status and status["state"] == "running" and not self.show_report:
                status.update(state="starting", report=None)
            self.history.append({"method": method, "path": path,
                                 "supervisor": None if status is None else
                                 {k: v for k, v in status.items() if k != "report"}})
        return (200, status) if status else (404, {})

    @contextmanager
    def endpoint(self, handler):
        class Server(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def dispatch(self):
                size = int(self.headers.get("Content-Length", 0))
                answer = handler(self.command, self.path, json.loads(self.rfile.read(size)) if size else None)
                if answer is not None:
                    code, response = answer
                    body = json.dumps(response).encode()
                    self.send_response(code)
                    self.send_header("Content-Length", len(body))
                    self.end_headers()
                    try:
                        self.wfile.write(body)
                    except (BrokenPipeError, ConnectionResetError):
                        pass

            do_GET = do_POST = do_DELETE = dispatch

        with ThreadingHTTPServer(("127.0.0.1", 0), Server) as server:
            worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.02})
            worker.start()
            try:
                yield f"127.0.0.1:{server.server_port}"
            finally:
                server.shutdown()
                worker.join(timeout=3)

    def __enter__(self):
        self.compute_addr = self.endpoints.enter_context(self.endpoint(self.compute))
        self.supervisor_addr = self.endpoints.enter_context(self.endpoint(self.supervisor))
        return self

    def __exit__(self, *_):
        self.release_first_reply.set()
        self.endpoints.close()
        for child in self.supervisors.values():
            child.close()
        (self.output / "provider.json").write_text(json.dumps(self.history, indent=2) + "\n")


def port(kind):
    with socket.socket(socket.AF_INET, kind) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class Run:
    def __init__(self, service, proof, stand_in, output, scratch):
        self.binary, self.proof, self.cloud = service, proof, stand_in
        self.output, self.scratch = output, scratch
        self.rule = json.loads(subprocess.check_output([proof, "identity"]))["crowd"]
        self.udp = port(socket.SOCK_DGRAM)
        self.processes = []
        self.observations = []
        self.state = scratch / "directory"
        self.endpoint = None
        self.service = None

    def start(self, args, label, env=None):
        with (self.output / f"{label}.jsonl").open("w") as stdout, (self.output / f"{label}.stderr").open("w") as stderr:
            proc = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr)
        self.processes.append(proc)
        return proc

    def start_service(self, label, longest, wait_ms=2500):
        self.endpoint = f"127.0.0.1:{port(socket.SOCK_STREAM)}"
        env = {key: value for key, value in os.environ.items() if not key.startswith("THRUM_MATCH_")}
        env.update(
            THRUM_MATCH_GOOGLE_CLOUD=json.dumps({
                "directory": str(self.state), "compute": self.cloud.compute_addr,
                "supervisor": self.cloud.supervisor_addr, "project": PROJECT,
                "default_zone": DEFAULT_ZONE, "zones": CLIENT_ZONES,
            }),
            THRUM_MATCH_LISTEN=self.endpoint, THRUM_MATCH_PORTS=f"{self.udp}-{self.udp}",
            THRUM_MATCH_PROXIES="127.0.0.1", THRUM_MATCH_PROXY_HEADER="X-Fixture-Client",
            THRUM_MATCH_MAX_MATCHES="1", THRUM_MATCH_CREATES_PER_MINUTE="60",
            THRUM_MATCH_MISSES_PER_MINUTE="60", THRUM_MATCH_REPORT_MS=str(wait_ms),
            THRUM_MATCH_EMPTY_SECONDS="60", THRUM_MATCH_LONGEST_SECONDS=str(longest),
        )
        self.service = self.start([self.binary], label, env)

        def listening():
            assert self.service.poll() is None, (label, self.service.returncode)
            try:
                return http(self.endpoint, "/health")
            except URLError:
                return None

        health = expect(listening, label)
        assert health[0] == 200 and health[1]["allowed"] == 1, health
        self.record(label, pid=self.service.pid, endpoint=self.endpoint, health=health)
        return health[1]["in_use"]

    def kill(self):
        self.service.kill()
        assert self.service.wait(timeout=3) == -9
        self.record("service SIGKILL", pid=self.service.pid)

    def record(self, label, **values):
        self.observations.append(dict(label=label, wall_ns=time.time_ns(), **values))

    def create(self, client=None):
        return http(self.endpoint, "/create", {"rule_set": self.rule}, client=client)

    def new(self, label, client=None):
        result = self.create(client)
        assert result[0] == 200 and set(result[1]) == {"code", "ticket"}, result
        launch = self.snapshot(label, result=result, client=client or CLIENT)["inventory"]
        assert len(launch) == 1, launch
        return result[1], launch[0]["name"]

    def resolve(self, game):
        return http(self.endpoint, "/resolve", {"rule_set": self.rule, "code": game["code"]})

    def player(self, game, label):
        control = self.scratch / f"{label}.control"
        control.touch()
        player = self.start([self.proof, "socket-client", game["ticket"], BODY_COUNT, "bbr", control,
                             self.scratch / f"{label}.token", "seeded"], label)
        return player, self.output / f"{label}.jsonl"

    def full(self, label):
        result = self.create()
        assert result == (503, {"reason": "full"}), result
        self.snapshot(label, result=result)

    def snapshot(self, label, **values):
        state = self.cloud.snapshot()
        self.record(label, **state, **values)
        return state

    def empty(self):
        def clean():
            state = self.cloud.snapshot()
            return not state["inventory"] and not http(self.endpoint, "/health")[1]["in_use"]
        expect(clean, "empty inventory and reusable place")
        assert not self.snapshot("inventory empty and place reusable")["inventory"]

    def status(self, name):
        return self.cloud.snapshot()["supervisors"][name]

    def set_gate(self, name, value):
        with self.cloud.lock:
            setattr(self.cloud, name, value)

    def close(self):
        for proc in reversed(self.processes):
            stop_process(proc)
        (self.output / "observations.json").write_text(json.dumps(self.observations, indent=2) + "\n")


def retire_replacement(run, name):
    run.cloud.supervisors[name].close()
    run.empty()


def surviving_match(run):
    assert run.start_service("service-before", longest=9) == 0
    game, name = run.new("original create")
    before = run.resolve(game)
    assert before == (200, {"ticket": game["ticket"]}), before
    player, player_log = run.player(game, "native-client")
    host_log = run.cloud.supervisors[name].output
    initial = expect(lambda: matching(host_log, player_log, 20), "live client and host agree before kill")
    joined = [row for row in events(player_log, "state") if row["state"] == "Playing"]
    assert len(joined) == 1 and joined[0]["slot"] is not None, joined
    status_before = run.status(name)
    run.record("before kill", resolve=before, digests=initial, supervisor=status_before, client_pid=player.pid)
    run.kill()
    boundary = max(digest_rows(host_log))
    down = expect(lambda: matching(host_log, player_log, boundary), "traffic while service is dead")
    assert run.service.poll() == -9 and player.poll() is None
    run.record("service dead, same native client agrees with host", boundary=boundary, digests=down)
    assert run.start_service("service-after", longest=9) == 1
    after = run.resolve(game)
    assert after == before, after
    boundary = max(digest_rows(host_log))
    resumed = expect(lambda: matching(host_log, player_log, boundary), "traffic after restart")
    status_after = run.status(name)
    assert status_after["host_id"] == status_before["host_id"]
    assert status_after["instance_id"] == status_before["instance_id"]
    assert status_after["supervisor_pid"] == status_before["supervisor_pid"]
    assert player.poll() is None
    assert {row["client"]["link"] for segment in (initial, down, resumed) for row in segment} == {joined[0]["link"]}
    assert [row for row in events(player_log, "state") if row["state"] == "Playing"] == joined
    assert not events(host_log, "divergence")
    roster = events(host_log, "roster")
    assert len(roster) == 1 and roster[0]["occupied"] and not roster[0]["away"], roster
    run.record("host roster never changed across restart", roster=roster)
    run.record("after restart", resolve=after, digests=resumed, supervisor=status_after, client_pid=player.pid)
    run.full("recovered live match counts toward capacity")
    expect(lambda: (rows := events(host_log, "stopping")) and rows[-1]["reason"] == "longest",
           "original host reaches its longest time")
    run.empty()
    refusal = run.resolve(game)
    assert refusal == (404, {"reason": "no_such_match"}), refusal
    run.record("old code after host ends", resolve=refusal)
    _, replacement = run.new("new create after original deletion")
    assert replacement != name
    retire_replacement(run, replacement)


def placement(run):
    assert run.start_service("placement-service", longest=12) == 0
    clients = list(CLIENT_ZONES.items()) + [("203.0.113.8", DEFAULT_ZONE)]
    for index, (client, zone) in enumerate(clients):
        game, name = run.new("create through the match service", client)
        launch = run.cloud.snapshot()["inventory"][0]
        assert launch["zone"] == zone, launch
        assert run.resolve(game) == (200, {"ticket": game["ticket"]})
        player, player_log = run.player(game, f"placement-client-{index}")
        pairs = expect(lambda: matching(run.cloud.supervisors[name].output, player_log),
                       f"native player exchanges match ticks in {zone}")
        status = run.status(name)
        assert game["ticket"].split("@")[-1] == status["report"]["ticket"].split("@")[-1]
        run.record("placed host is reachable with its original pin", client=client, zone=zone,
                   name=name, supervisor=status, player_pid=player.pid, digests=pairs)
        wrong_zone = next(other for other in FIXTURE_ZONES if other != zone)
        zonal = f"/compute/v1/projects/{PROJECT}/zones/{wrong_zone}"
        operation = run.cloud.snapshot()["inserts"][-1]["operation"]
        assert http(run.cloud.compute_addr, f"{zonal}/instances/{name}")[0] == 404
        assert http(run.cloud.compute_addr, f"{zonal}/operations/{operation}")[0] == 404
        assert http(run.cloud.supervisor_addr, f"/status/{wrong_zone}/{name}")[0] == 404
        stop_process(player)
        retire_replacement(run, name)
        assert run.resolve(game) == (404, {"reason": "no_such_match"})


def pending_allocation(run, phase="lost-reply", late=True):
    run.set_gate("finish_delete", False)
    run.set_gate("finish_insert", phase == "host-starting")
    run.set_gate("show_report", phase != "host-starting")
    assert run.start_service("service-before", longest=12, wait_ms=2500 if late else 6500) == 0
    with ThreadPoolExecutor(max_workers=1) as worker:
        first_create = worker.submit(run.create)
        first = expect(lambda: run.cloud.snapshot()["inserts"], "one accepted insert")[0]
        expected = {"lost-reply": {"Insert": None},
                    "known-operation": {"Insert": first["operation"]},
                    "host-starting": "Starting"}[phase]

        def at_phase():
            launches = json.loads((run.state / "directory.json").read_text())["launches"]
            return launches[0] if launches and launches[0]["phase"] == expected else None

        record = expect(at_phase, f"durable pending phase {expected}")
        assert (record["name"], record["insert_id"], record["zone"]) == (first["name"], first["id"], ZONE)
        if phase == "host-starting":
            expect(lambda: run.status(first["name"])["report"], "real host report hidden from the service")
        assert not first_create.done()
        run.snapshot("original create interrupted", record=record, replay=phase)
        run.kill()
        try:
            raise AssertionError(f"Service answered lost create: {first_create.result(timeout=3)}")
        except OSError as error:
            run.record("original caller lost its connection", error=str(error))

    assert run.start_service("service-after", longest=12, wait_ms=6500) == 1
    old_game = {"code": bytes(record["code"]).decode()}
    run.full("recovered allocation occupies the original place")
    reply = run.resolve(old_game)
    assert reply == (404, {"reason": "no_such_match"}), reply
    run.record("recovered but unissued code refuses before allocation or readiness settles", resolve=reply)
    if phase == "lost-reply":
        expect(lambda: run.cloud.snapshot()["inserts"][0]["attempts"] >= 2,
               "same request ID retried after restart")
    retry = run.cloud.snapshot()["inserts"]
    assert len(retry) == 1
    assert (retry[0]["id"], retry[0]["name"], retry[0]["zone"]) == (first["id"], first["name"], ZONE)
    if phase != "lost-reply":
        assert retry[0]["attempts"] == 1
    run.snapshot("recovery keeps the original insert identity")
    if late:
        expect(lambda: time.time_ns() // 1_000_000 > record["deadline_ms"], "original start deadline")
        assert not run.snapshot("original deadline expired with insert pending")["inventory"]
    run.set_gate("finish_insert", True)
    run.set_gate("show_report", True)
    deletion = expect(lambda: run.cloud.snapshot()["deletes"], "abandoned instance enters deletion")
    assert len(deletion) == 1 and deletion[0]["name"] == first["name"] and not deletion[0]["complete"]
    now_ms = time.time_ns() // 1_000_000
    assert (now_ms >= record["deadline_ms"]) == late, (now_ms, record)
    reply = run.resolve(old_game)
    assert reply == (404, {"reason": "no_such_match"}), reply
    run.snapshot("unissued invite stays invalid through pending deletion", resolve=reply,
                 deadline_ms=record["deadline_ms"], now_ms=now_ms)
    run.full("abandoned instance still counts during deletion")
    run.set_gate("finish_delete", True)
    run.empty()
    assert len(run.cloud.snapshot()["inserts"]) == 1
    _, replacement = run.new("new create after deletion confirmed")
    assert replacement != first["name"]
    retire_replacement(run, replacement)


def ended_during_restart(run):
    run.set_gate("finish_delete", False)
    assert run.start_service("service-before", longest=3) == 0
    game, name = run.new("original create")
    before = run.resolve(game)
    assert before == (200, {"ticket": game["ticket"]}), before
    run.record("original resolve", result=before)
    run.kill()
    exited = expect(lambda: (status := run.status(name))["state"] == "exited" and status,
                    "original host exits while service is dead")
    assert run.service.poll() == -9 and exited["exit_status"] == 0 and exited["report"]["event"] == "host"
    rows = events(run.cloud.supervisors[name].output, "stopping")
    assert rows[-1]["reason"] == "longest", rows
    run.snapshot("supervisor retains the exited host and its first report", stopping=rows[-1])
    assert run.start_service("service-after", longest=3) == 1
    first_resolve = run.resolve(game)
    assert first_resolve == (404, {"reason": "no_such_match"}), first_resolve
    assert len(run.snapshot("first resolve refuses stale invite", result=first_resolve)["inventory"]) == 1
    expect(lambda: run.cloud.snapshot()["deletes"], "deletion pending")
    run.full("exited host still counts during deletion")
    run.set_gate("finish_delete", True)
    run.empty()
    _, replacement = run.new("new create after deletion confirmed")
    assert replacement != name
    retire_replacement(run, replacement)


CASES = {
    "placement": placement,
    "early-lost-reply": lambda run: pending_allocation(run, "lost-reply", late=False),
    "early-known-operation": lambda run: pending_allocation(run, "known-operation", late=False),
    "early-host-starting": lambda run: pending_allocation(run, "host-starting", late=False),
    "surviving-match": surviving_match,
    "pending-allocation": pending_allocation,
    "ended-during-restart": ended_during_restart,
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=CASES)
    args = parser.parse_args()
    command = ["cargo", "build", "--locked", "--offline", "-p", "thrum-matches", "-p", "match-proof",
               "--features", "match-proof/sockets", "--bin", "thrum-matches", "--bin", "match-proof"]
    subprocess.run(command, cwd=ROOT, check=True)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version=1"], cwd=ROOT))
    debug = Path(metadata["target_directory"]) / "debug"
    suffix = ".exe" if os.name == "nt" else ""
    service, proof = (debug / (name + suffix) for name in ("thrum-matches", "match-proof"))
    SCRATCH.mkdir(parents=True, exist_ok=True)
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f"{args.case}-", dir=SCRATCH) as scratch:
        # Keep each run separately so branch and merged replay can run concurrently.
        output = Path(tempfile.mkdtemp(prefix=f"{args.case}-", dir=EVIDENCE))
        print(f"Evidence directory {output.relative_to(ROOT)}", flush=True)
        hashes = {}
        for binary in (service, proof):
            with binary.open("rb") as stream:
                hashes[binary.name] = file_digest(stream, "sha256").hexdigest()
        receipt = {"target": "stand_in:google-cloud", "case": args.case, "result": "started",
                   "revision": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                   "system": platform.platform(), "machine": platform.machine(), "build": command, "sha256": hashes}
        with StandIn(proof, output, args.case in ("pending-allocation", "early-lost-reply")) as cloud:
            receipt.update(compute=cloud.compute_addr, supervisor=cloud.supervisor_addr, supervisor_pid=os.getpid())
            try:
                run = Run(service, proof, cloud, output, Path(scratch))
                try:
                    CASES[args.case](run)
                    receipt["result"] = "pass"
                finally:
                    run.close()
            finally:
                (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
        print(f"{args.case}: pass ({receipt['revision'][:12]})")


if __name__ == "__main__":
    main()
