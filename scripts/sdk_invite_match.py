#!/usr/bin/env python3
"""Prove invite-code matches on real targets (GAME-SDK WP26.3 and WP26.4).

The installed `thrum` tool makes the multiplayer template outside the engine checkout and names
MATCH-HOSTING's service at one loopback address and the game's Chrome build at another with
`.service(..).page(..)`. The service starts `thrum serve` hosts under its launch contract, each
behind TRANSPORT's A0 relay (`sdk_invite_relay_host.py`).

  three-target-relay  A Mac window hosts, Chrome opens the copied invite link, the simulator app
                      joins by the link, and all three play ten minutes through the relay with
                      one Chrome reload. Takes the simulator and chrome locks itself.
  lobby-and-busy      Chrome's clipboard copy, slow senders saturating the service, and lobby
                      captures for each state. Takes the chrome lock itself.

Builds run before any lock; the live part re-runs this script under the locks it needs.
"""
import argparse
from contextlib import ExitStack, contextmanager, nullcontext
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

import background_launch
import lease_build
import simulator_lifecycle
from sdk_outside_game import ROOT, capture_matching, installed, key, process, read_json, ready_window, run, wait_for, wake_display, window_process
from t2_writer_probe import package as rgba_to_png

EVIDENCE = ROOT / ".orchestrate/evidence/GAME-SDK/WP26"
PAGE_PATH = "/games/swarm/"
RUN_SECONDS = 600
CODE = re.compile(r"^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{8}$")


def free_port(kind=socket.SOCK_STREAM):
    with socket.socket(socket.AF_INET, kind) as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def free_range(count):
    for base in range(47400, 60000, 97):
        ports = range(base, base + count)
        try:
            for port in ports:
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
                    probe.bind(("127.0.0.1", port))
        except OSError:
            continue
        return f"{base}-{base + count - 1}"
    raise RuntimeError("no free UDP port range for match hosts")


def edit(path, old, new):
    text = path.read_text()
    assert old in text, (path, old)
    path.write_text(text.replace(old, new, 1))


# ---------------------------------------------------------------- build stage


def prepare(mode, work, output):
    log = output / "build.log"
    tool, revision, env, binding = installed(work, log)
    if binding:
        (Path(env["PATH"]) / "wasm-bindgen").symlink_to(binding)
    service_port, page_port = free_port(), free_port()
    service = f"http://127.0.0.1:{service_port}"
    page = f"http://127.0.0.1:{page_port}{PAGE_PATH}"
    game = work / "swarm"
    run(log, [tool, "new", game, "--template", "multiplayer"], work, env)
    shutil.copyfile(ROOT / "Cargo.lock", game / "Cargo.lock")
    # Three seats: the relay run fills them; the lobby run's fourth joiner meets a full match.
    edit(game / "src/lib.rs", ".multiplayer(Multiplayer::players(1..=4))",
         f'.multiplayer(Multiplayer::players(1..=3).service("{service}").page("{page}"))')
    # Heroes survive the ten-minute run: the swarm still fights, but bites land once an hour.
    edit(game / "src/rules.rs", "enemies_hurt_heroes.every(seconds(0.35))", "enemies_hurt_heroes.every(seconds(3600.0))")
    # Optimised dependencies, as Rust game projects set: the ten-minute run shares a loaded Mac with other
    # work, and an unoptimised engine falls behind the host once the waves grow.
    with (game / "Cargo.toml").open("a") as manifest:
        manifest.write('\n[profile.dev.package."*"]\nopt-level = 3\n')
    run(log, [tool, "check"], game, env)
    builds = output / "lease-builds.jsonl"
    builds.unlink(missing_ok=True)
    # Mac windows run the game as one program (`--record`), as a shipped game runs.
    lease_build.prebuild([tool, "run", "--record", work / "prebuild.run"], game, env, builds)
    # The windowless host the service starts: build it by running one short contract host.
    # The service's hosts cook and build in a folder of their own: a running window holds its store.
    contract = dict(env, CARGO_TARGET_DIR=str(work / "serve-target"), CARGO_BUILD_BUILD_DIR=str(work / "serve-target"),
                    THRUM_HOST_BIND=f"127.0.0.1:{free_port(socket.SOCK_DGRAM)}",
                    THRUM_HOST_EMPTY_SECONDS="1", THRUM_HOST_LONGEST_SECONDS="30")
    # Input held open: a contract host whose input is closed stops before it reports.
    with log.open("a") as sink:
        sink.write(f"\n$ {tool} serve (launch contract)\n")
        sink.flush()
        host = subprocess.Popen([tool, "serve"], cwd=game, env=contract, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=sink, text=True)
        report = host.stdout.readline()
        host.stdin.close()
        host.wait(timeout=60)
        sink.write(report)
    assert '"event":"host"' in report, report
    web_env = dict(env, CARGO_TARGET_DIR=str(work / "web-target"))
    with process(output / "web-build.log", [tool, "run", "--web"], game, web_env) as server:
        wait_for(lambda: "THRUM_GAME_URL=" in (output / "web-build.log").read_text() or server.poll() is not None,
                 "web build", timeout=1800)
    other = None
    if mode == "three-target-relay":
        # Build the simulator app now; a device that is not booted stops the run after the build.
        # It builds and cooks in a folder of its own: the Mac window holds its store while it runs.
        ios_env = dict(ios_target(work, env), THRUM_IOS_DEVICE="prebuild-without-device")
        ios = run(log, [tool, "run", "--ios", "--join", page + "AAAAAAAA"], game, ios_env, expect=1)
        assert "simctl install failed" in ios, ios[-2000:]
    else:
        # Another build of the same game: one rule differs, so its rule-set identity differs.
        other = work / "swarm-other"
        shutil.copytree(game, other, ignore=shutil.ignore_patterns("target"))
        edit(other / "src/rules.rs", "interval: seconds(0.24)", "interval: seconds(0.25)")
        other_env = dict(env, CARGO_TARGET_DIR=str(work / "other-target"),
                         CARGO_BUILD_BUILD_DIR=str(work / "other-target"))
        lease_build.prebuild([tool, "run", "--record", work / "prebuild-other.run"], other, other_env, builds)
    matches = ROOT / "target/sdk-invite/release/thrum-matches"
    run(log, ["cargo", "build", "--locked", "--offline", "--release", "-p", "thrum-matches", "--bin",
              "thrum-matches", "--target-dir", ROOT / "target/sdk-invite"], ROOT)
    state = {"mode": mode, "revision": revision, "tool": str(tool), "env": env, "game": str(game),
             "other": other and str(other), "service": service, "service_port": service_port, "page": page,
             "page_port": page_port, "matches": str(matches), "builds": str(builds), "work": str(work)}
    (work / "state.json").write_text(json.dumps(state, indent=2))
    return state


# ---------------------------------------------------------------- servers


class PageProxy(http.server.BaseHTTPRequestHandler):
    """Serves the game's Chrome build under the configured page address and path."""

    upstream = ""
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def forward(self):
        path = self.path
        if path.startswith(PAGE_PATH):
            path = "/" + path[len(PAGE_PATH):]
        elif path == PAGE_PATH.rstrip("/"):
            path = "/"
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else None
        headers = {name: value for name, value in self.headers.items()
                   if name.lower() not in ("host", "origin", "referer", "connection")}
        request = urllib.request.Request(self.upstream + path, data=body, method=self.command, headers=headers)
        try:
            with urllib.request.urlopen(request, timeout=120) as response:
                status, reply, data = response.status, response.headers, response.read()
        except urllib.error.HTTPError as error:
            status, reply, data = error.code, error.headers, error.read()
        self.send_response(status)
        for name, value in reply.items():
            if name.lower() not in ("content-length", "connection", "transfer-encoding"):
                self.send_header(name, value)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_HEAD = forward


class Hold(socketserver.ThreadingTCPServer):
    """A plain TCP pass-through to the service that can hold new requests (the finding state)."""

    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, listen, upstream):
        self.upstream = upstream
        self.held = threading.Event()
        super().__init__(listen, HoldHandler)


class HoldHandler(socketserver.BaseRequestHandler):
    def handle(self):
        while self.server.held.is_set():
            time.sleep(0.02)
        with socket.create_connection(self.server.upstream) as upstream:
            def pipe(source, sink):
                try:
                    while data := source.recv(65536):
                        sink.sendall(data)
                except OSError:
                    pass
                try:
                    sink.shutdown(socket.SHUT_WR)
                except OSError:
                    pass
            back = threading.Thread(target=pipe, args=(upstream, self.request), daemon=True)
            back.start()
            pipe(self.request, upstream)
            back.join(timeout=30)


@contextmanager
def serving(server):
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield server
    finally:
        server.shutdown()
        server.server_close()


def services(stack, state, output, **limits):
    """The web build behind the page address, and the match service (optionally behind a hold)."""
    tool, game, env = state["tool"], Path(state["game"]), state["env"]
    work = Path(state["work"])
    web_log = output / "web-tool.log"
    web_log.unlink(missing_ok=True)
    web_env = dict(env, CARGO_TARGET_DIR=str(work / "web-target"))
    server = stack.enter_context(process(web_log, [tool, "run", "--web"], game, web_env))
    def announced():
        if server.poll() is not None:
            raise RuntimeError(f"web tool exited: {web_log}")
        return next((line.split("=", 1)[1].rstrip("/") for line in web_log.read_text().splitlines()
                     if line.startswith("THRUM_GAME_URL=")), None)
    upstream = wait_for(announced, "web tool", timeout=600)
    PageProxy.upstream = upstream
    stack.enter_context(serving(http.server.ThreadingHTTPServer(("127.0.0.1", state["page_port"]), PageProxy)))
    hold = None
    listen_port = state["service_port"]
    if limits.pop("hold", False):
        listen_port = free_port()
        hold = stack.enter_context(serving(Hold(("127.0.0.1", state["service_port"]), ("127.0.0.1", listen_port))))
    relays = output / "relays"
    relays.mkdir(exist_ok=True)
    trace = output / "host-trace.jsonl"
    page_origin = state["page"].split(PAGE_PATH)[0]
    service_env = dict(env, CARGO_TARGET_DIR=str(work / "serve-target"), CARGO_BUILD_BUILD_DIR=str(work / "serve-target"),
                       THRUM_MATCH_LISTEN=f"127.0.0.1:{listen_port}", THRUM_MATCH_BIND_IP="127.0.0.1",
                       THRUM_MATCH_PUBLIC_IP="127.0.0.1", THRUM_MATCH_HOST=sys.executable,
                       THRUM_MATCH_PORTS=free_range(8), THRUM_MATCH_ORIGINS=page_origin,
                       THRUM_MATCH_EMPTY_SECONDS="300", THRUM_MATCH_LONGEST_SECONDS="3600",
                       THRUM_MATCH_HOST_LOGS="true",
                       THRUM_MATCH_REQUEST_LOGS="true", THRUM_INVITE_RELAY_DIR=str(relays),
                       **{f"THRUM_MATCH_{name.upper()}": str(value) for name, value in limits.items()})
    service_log = output / "match-service.log"
    service_log.unlink(missing_ok=True)
    # The service runs the windowless host the prepare stage built through `thrum serve`, as an operator
    # runs an exported host: `thrum serve` checks and builds before each start, too slow for a player's wait.
    host = work / "serve-target/debug" / game.name
    stack.enter_context(process(service_log, [state["matches"], ROOT / "scripts/sdk_invite_relay_host.py", host,
                                              "--thrum-serve", "127.0.0.1:0", "--thrum-match-trace", trace],
                                game, service_env))
    wait_for(lambda: _listening(listen_port), "match service", timeout=30)
    return {"web": upstream, "trace": trace, "hold": hold, "listen_port": listen_port, "relays": relays}


def _listening(port):
    try:
        socket.create_connection(("127.0.0.1", port), timeout=1).close()
        return True
    except OSError:
        return False


# ---------------------------------------------------------------- targets


class Browser:
    def __init__(self, stack, work, output):
        self.output = output
        # A fresh profile: a kept one holds a stale DevTools port and earlier stays.
        shutil.rmtree(work / "chrome", ignore_errors=True)
        log = (output / "browser-driver.log").open("a")
        self.child = stack.enter_context(subprocess.Popen(
            ["/usr/bin/caffeinate", "-di", "node", ROOT / "scripts/sdk_invite_browser.mjs", output, work / "chrome"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, text=True, cwd=ROOT))
        stack.callback(self.quit)

    def __call__(self, action, **fields):
        self.child.stdin.write(json.dumps({"do": action, **fields}) + "\n")
        self.child.stdin.flush()
        line = self.child.stdout.readline()
        if not line:
            raise RuntimeError(f"Chrome driver exited: {self.output / 'browser-driver.log'}")
        reply = json.loads(line)
        if not reply.pop("ok"):
            raise RuntimeError(f"Chrome {action} {fields}: {reply}")
        return reply

    def quit(self):
        if self.child.poll() is None:
            try:
                self.child.stdin.write('{"do":"quit"}\n')
                self.child.stdin.flush()
                self.child.wait(timeout=30)
            except (OSError, subprocess.TimeoutExpired):
                self.child.kill()

    def picture(self, name, label, until=None):
        if until:
            self("until", name=name, timeout=60000, **until)
        raw = self.output / f"{label}.rgba"
        reply = self("capture", name=name, file=str(raw))
        record = reply["record"]
        rgba_to_png(raw.read_bytes(), self.output / f"{label}.png", record["width"], record["height"])
        raw.unlink()
        (self.output / f"{label}.json").write_text(json.dumps(reply, indent=2) + "\n")
        return reply


def ios_target(work, env):
    folder = str(Path(work) / "ios-target")
    return dict(env, CARGO_TARGET_DIR=folder, CARGO_BUILD_BUILD_DIR=folder)


def mac_window(stack, state, log, folder, env, *args):
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir()
    (folder / "slots").mkdir()
    witness = folder / "pid.txt"
    recording = folder.with_suffix(".run")
    child = stack.enter_context(window_process(log, ["/usr/bin/caffeinate", "-di", state["tool"], "run", *args,
        "--record", recording,
        "--proof-window", folder, "--slot-directory", folder / "slots", "--window-witness", witness],
        env.get("THRUM_GAME", state["game"]), env, witness))
    ready_window(log, folder, child)
    return child


def tap(folder, button):
    key(folder, f"down {button}")
    key(folder, f"up {button}")


def lobby_picture(folder, child, output, label, *text, timeout=60):
    record = capture_matching(folder, child, label,
                              lambda frame: all(any(value in line for line in frame["world"]["ui_text"]) for value in text),
                              timeout=timeout)
    picture = folder / record["picture"]
    shutil.copyfile(picture, output / f"{label}.png")
    shutil.copyfile(picture.with_suffix(".json"), output / f"{label}.json")
    return record


def mac_rows(folder):
    # Only ticks the window played seated: its solo world before joining shares tick numbers with the match.
    rows = {}
    for file in folder.glob("trace.world-*.json"):
        row = read_json(file)
        if row and row.get("match") and row["match"].get("local_seat") is not None:
            rows[row["match"]["commit_tick"]] = row["match"]
    return rows


def mac_timeline(folder, output, name):
    """Each change of the Mac window's lobby text or roster, for a run that went wrong."""
    rows = sorted(((row["commit_tick"], row) for file in folder.glob("trace.world-*.json")
                   if (row := read_json(file))), key=lambda pair: pair[0])
    changes, previous = [], None
    for tick, row in rows:
        match = row.get("match") or {}
        key_ = (tuple(row.get("ui_text", [])[:6]), json.dumps(match.get("roster")), match.get("local_seat"))
        if key_ != previous:
            changes.append({"tick": tick, "ui_text": row.get("ui_text"), "match": match})
            previous = key_
    (output / f"{name}-timeline.json").write_text(json.dumps(changes[:400], indent=2) + "\n")


def host_rows(trace):
    rows = {}
    for line in trace.read_text().splitlines():
        if line.endswith("}"):
            row = json.loads(line)
            if "commit_tick" in row:
                rows[row["commit_tick"]] = row
    return rows


def host_divergences(trace):
    """Every report of a replica that found its world unequal to the host's."""
    return [row["divergence"] for line in trace.read_text().splitlines()
            if line.endswith("}") and "divergence" in (row := json.loads(line))]


def chrome_rows(output, name):
    rows = {}
    for line in (output / f"chrome-{name}.jsonl").read_text().splitlines():
        row = json.loads(line)
        # Seated rows only: a page's own world before it joins shares tick numbers with the match.
        if row.get("match") and row["match"].get("local_seat") is not None:
            rows.setdefault(row["match"]["commit_tick"], row["match"])
    return rows


class SimulatorWitness:
    """Samples the simulator app's witness file; it is rewritten every frame."""

    def __init__(self, path, record=None):
        self.path = path
        self.record = record and record.open("a")
        self.recorded = None
        self.rows = {}
        self.latest = None
        self.stop = threading.Event()
        self.thread = threading.Thread(target=self.sample, daemon=True)
        self.thread.start()

    def sample(self):
        while not self.stop.is_set():
            row = read_json(self.path)
            if row and row.get("match"):
                self.latest = row
                match = row["match"]
                if self.record and match.get("commit_tick") != self.recorded:
                    self.recorded = match.get("commit_tick")
                    self.record.write(json.dumps({"wall_ms": int(time.time() * 1000), "match": match}) + "\n")
                # Seated rows only, as for the other machines.
                if match.get("local_seat") is not None:
                    self.rows.setdefault(match["commit_tick"], match)
            time.sleep(0.05)

    def close(self):
        self.stop.set()
        self.thread.join(timeout=5)
        if self.record:
            self.record.close()
            self.record = None


def compare(name, rows, host, tick_rate=60):
    """Every confirmed digest this machine committed equals the host's at the same tick."""
    played = {tick: row for tick, row in rows.items() if tick in host and row.get("scene_type")}
    mismatched = [(tick, row["digest"], host[tick]["digest"]) for tick, row in sorted(played.items())
                  if row["digest"] != host[tick]["digest"]]
    ticks = sorted(played)
    return {"machine": name, "compared": len(ticks), "first_tick": ticks[0] if ticks else None,
            "last_tick": ticks[-1] if ticks else None,
            "span_seconds": (ticks[-1] - ticks[0]) / tick_rate if ticks else 0,
            "mismatched": mismatched[:20], "mismatch_count": len(mismatched),
            "per_minute": {str(minute): sum(1 for tick in ticks if (tick - ticks[0]) // (60 * tick_rate) == minute)
                           for minute in range(11)}}


# ---------------------------------------------------------------- WP26.3


def damage_of(ui_text, seat):
    line = next(line for line in ui_text if line.startswith("Damage ["))
    return json.loads(line.removeprefix("Damage "))[seat]


def three_target_relay(state, output):
    env = state["env"]
    work = Path(state["work"])
    builds = Path(state["builds"])
    with ExitStack() as stack:
        served = services(stack, state, output)
        stack.enter_context(background_launch.native_entry())
        window_env = lease_build.guard(background_launch.with_lease(env), builds)
        wake_display(output / "window.log")
        mac_folder = work / "mac-window"
        stack.callback(mac_timeline, mac_folder, output, "mac-window")
        mac = mac_window(stack, state, output / "mac-window.log", mac_folder, window_env)
        lobby_picture(mac_folder, mac, output, "mac-fresh-lobby", "Host", "Join")
        (mac_folder / "trace.request").write_text("trace")
        tap(mac_folder, "H")
        hosting = lobby_picture(mac_folder, mac, output, "mac-invite-code", "Invite code", "Copy invite link", timeout=180)
        lines = hosting["world"]["ui_text"]
        code = lines[lines.index("Invite code") + 1]
        assert CODE.match(code), lines
        tap(mac_folder, "Y")
        lobby_picture(mac_folder, mac, output, "mac-link-copied", "Invite link copied.")
        link = subprocess.check_output(["/usr/bin/pbpaste"], text=True, timeout=5)
        assert link == state["page"] + "#" + code, (link, state["page"], code)
        (output / "clipboard-link.txt").write_text(link + "\n")

        browser = Browser(stack, work, output)
        opened = browser("open", name="tab", url=link)
        assert opened["url"] == link, opened
        seated = browser("until", name="tab", seated=True, text=code, timeout=180000)["row"]
        chrome_seat = seated["match"]["local_seat"]
        # The Mac window's roster catches up with Chrome's within a few ticks.
        seats = [entry["seat"] for entry in seated["match"]["roster"]]

        def mac_with_chrome():
            rows = mac_rows(mac_folder)
            latest = rows[max(rows)] if rows else None
            return latest if latest and [entry["seat"] for entry in latest["roster"]] == seats else None
        mac_latest = wait_for(mac_with_chrome, "the Mac roster with Chrome's seat", timeout=30)
        (output / "chrome-joined.json").write_text(json.dumps({"code": code, "chrome": seated, "mac": mac_latest}, indent=2) + "\n")
        assert chrome_seat == 1, seated
        assert code in seated["ui_text"], seated["ui_text"]
        lobby_picture(mac_folder, mac, output, "mac-two-seated", "Seats 2 / 3")
        browser.picture("tab", "chrome-joined-lobby")

        with simulator_lifecycle.supervise(seconds=1500) as turn:
            witness = work / "ios-witness.json"
            ios_env = dict(ios_target(work, env), THRUM_IOS_DEVICE=turn.udid, THRUM_IOS_WITNESS=str(witness))
            # A kept work folder holds the last run's witness: this run's app writes a fresh one.
            witness.unlink(missing_ok=True)
            ios_tool = stack.enter_context(process(output / "ios-tool.log",
                                                   [state["tool"], "run", "--ios", "--join", link],
                                                   Path(state["game"]), ios_env))
            simulator = SimulatorWitness(witness, output / "ios-witness.jsonl")
            stack.callback(simulator.close)

            def ios_seated():
                if simulator.latest and simulator.latest["match"].get("local_seat") == 2:
                    return True
                if ios_tool.poll() not in (None, 0):
                    raise RuntimeError("thrum run --ios failed: " + (output / "ios-tool.log").read_text()[-2000:])
                return False
            wait_for(ios_seated, "the simulator app in the third seat", timeout=600)
            (output / "ios-joined.json").write_text(json.dumps(simulator.latest, indent=2) + "\n")
            lobby_picture(mac_folder, mac, output, "mac-three-seated", "Seats 3 / 3")
            tap(mac_folder, "F")
            browser("until", name="tab", scene="::Arena", timeout=60000)
            wait_for(lambda: simulator.latest["match"]["scene_type"].endswith("::Arena"), "the simulator in play", timeout=60)
            started = time.monotonic()
            # Score for the reload: Chrome's seat takes one damage upgrade at the first offer.
            browser("until", name="tab", text="More damage", timeout=60000)
            browser("key", name="tab", code="KeyU")
            upgraded = browser("until", name="tab", text="Damage [1, 2, 1, 0]", timeout=30000)["row"]
            assert damage_of(upgraded["ui_text"], chrome_seat) == 2, upgraded["ui_text"]
            lobby_picture(mac_folder, mac, output, "mac-play", "Wave ")
            while time.monotonic() - started < RUN_SECONDS / 2:
                time.sleep(1)
                assert mac.poll() is None and simulator.latest is not None
            before = browser("until", name="tab", scene="::Arena")["row"]
            reloaded_at = time.time()
            reload = browser("reload", name="tab")
            assert reload["url"] == link, reload
            # The reloaded document's first seated row in play: the driver dropped the old page's rows.
            answer = browser("until", name="tab", seat=chrome_seat, scene="::Arena", here=True, timeout=60000)
            assert answer["document"] == reload["document"], (answer["document"], reload)
            back = answer["row"]
            recovered = answer["wall_ms"] / 1000
            assert damage_of(back["ui_text"], chrome_seat) == damage_of(before["ui_text"], chrome_seat) == 2, back
            hero = lambda row: next(entry for entry in row["match"]["roster"] if entry["seat"] == chrome_seat)
            assert hero(back)["hero"] == hero(before)["hero"], (before, back)
            (output / "chrome-reload-seat.json").write_text(json.dumps({
                "reloaded_wall_s": reloaded_at, "recovered_wall_s": recovered,
                "seconds_to_seat": recovered - reloaded_at, "seat_before": before["match"]["local_seat"],
                "seat_after": back["match"]["local_seat"], "hero_before": hero(before), "hero_after": hero(back),
                "damage_before": damage_of(before["ui_text"], chrome_seat),
                "damage_after": damage_of(back["ui_text"], chrome_seat), "document_before": reload["document"] - 1,
                "document_after": answer["document"], "page_ms_after": answer["page_ms"], "before": before, "after": back,
            }, indent=2) + "\n")
            while time.monotonic() - started < RUN_SECONDS:
                time.sleep(1)
                assert mac.poll() is None
            ended = time.monotonic() - started
            browser.picture("tab", "chrome-play")
            simulator.close()
            (mac_folder / "trace.request").unlink()
            ios_rows = dict(simulator.rows)
        host = host_rows(served["trace"])
        divergences = host_divergences(served["trace"])
        digests = [compare("mac", mac_rows(mac_folder), host), compare("chrome", chrome_rows(output, "tab"), host),
                   compare("ios-sim", ios_rows, host)]
        (output / "digest-log.json").write_text(json.dumps({
            "host_ticks": len(host), "first_host_tick": min(host), "last_host_tick": max(host),
            "run_seconds": ended, "machines": digests, "divergences": divergences}, indent=2) + "\n")
        assert not divergences, divergences
        for row in digests:
            assert row["mismatch_count"] == 0, row
            assert row["span_seconds"] >= RUN_SECONDS * 0.9, row
    # Each relay writes its record when it stops, after the service has stopped its match.
    relays = wait_for(lambda: [read_json(file) for file in served["relays"].glob("relay-*.json")] or None,
                      "the relays' records", timeout=30)
    (output / "relay-trace.json").write_text(json.dumps(relays, indent=2) + "\n")
    assert relays and all(relay["one_way_ms"] == 50 and relay["loss"] == 0.02 for relay in relays), relays
    assert sum(relay["directions"][0]["forwarded"] for relay in relays) > 0
    # The service writes its match trace into the output folder already.
    assert Path(served["trace"]) == output / "host-trace.jsonl", served["trace"]
    return {"code": code, "link": link}


# ---------------------------------------------------------------- WP26.4


@contextmanager
def slow_senders(port, count):
    """Connections that start a request and never finish it: they hold unfinished-request slots."""
    sockets = []
    try:
        for _ in range(count):
            held = socket.create_connection(("127.0.0.1", port), timeout=5)
            held.sendall(b"POST /resolve HTTP/1.1\r\nHost: 127.0.0.1\r\n")
            sockets.append(held)
        time.sleep(0.5)
        yield sockets
    finally:
        for held in sockets:
            held.close()


def paste(folder, text):
    key(folder, f"paste {text}")


def lobby_and_busy(state, output):
    env = state["env"]
    work = Path(state["work"])
    builds = Path(state["builds"])
    with ExitStack() as stack:
        served = services(stack, state, output, hold=True, max_matches=1, unfinished=4, unfinished_per_ip=2,
                          proxies="127.0.0.1/32", proxy_header="x-forwarded-for", request_ms=300000)
        stack.enter_context(background_launch.native_entry())
        window_env = lease_build.guard(background_launch.with_lease(env), builds)
        wake_display(output / "window.log")
        host_folder = work / "mac-host"
        mac = mac_window(stack, state, output / "mac-host.log", host_folder, window_env)
        lobby_picture(host_folder, mac, output, "mac-fresh-lobby", "Host", "Join")
        tap(host_folder, "H")
        hosting = lobby_picture(host_folder, mac, output, "code-display-mac", "Invite code", "Copy invite link", timeout=180)
        lines = hosting["world"]["ui_text"]
        code = lines[lines.index("Invite code") + 1]
        assert CODE.match(code), lines
        link = state["page"] + "#" + code

        # Finding: the service holds Chrome's request while the lobby shows it is asking.
        browser = Browser(stack, work, output)
        served["hold"].held.set()
        browser("open", name="friend", url=link, context="friend")
        browser.picture("friend", "finding-chrome", until={"text": "Asking the match service…"})
        served["hold"].held.clear()
        joined = browser("until", name="friend", seated=True, text=code, timeout=120000)["row"]
        browser.picture("friend", "code-display-chrome")
        browser("key", name="friend", code="KeyY")
        browser("until", name="friend", text="Invite link copied.", timeout=10000)
        clipboard = browser("clipboard", name="friend")["text"]
        (output / "chrome-clipboard.json").write_text(json.dumps(
            {"expected": link, "clipboard": clipboard, "equal": clipboard == link}, indent=2) + "\n")
        assert clipboard == link, (clipboard, link)
        browser.picture("friend", "copied-chrome")

        # Build mismatch and no room for another match, from another build of the game.
        other_env = dict(window_env, CARGO_TARGET_DIR=str(work / "other-target"),
                         CARGO_BUILD_BUILD_DIR=str(work / "other-target"), THRUM_GAME=state["other"])
        other_folder = work / "mac-other"
        other = mac_window(stack, state, output / "mac-other.log", other_folder, other_env)
        tap(other_folder, "J")
        paste(other_folder, code)
        mismatch = lobby_picture(other_folder, other, output, "build-mismatch-mac",
                                 "This match runs a different version of the game.", "Update to the host's version", "Back")
        # Asking again cannot change another build's answer: the lobby offers only Back.
        assert "Join again" not in mismatch["world"]["ui_text"], mismatch["world"]["ui_text"]
        tap(other_folder, "B")
        lobby_picture(other_folder, other, output, "other-back", "Host", "Join")
        tap(other_folder, "H")
        lobby_picture(other_folder, other, output, "service-full-mac", "no room for another match", "Host again")
        tap(other_folder, "B")

        # Total saturation: Chrome reloads into an unreadable answer, a Mac joining the same code is busy.
        trace = {"slots": 4, "started_wall_s": time.time()}
        with slow_senders(served["listen_port"], 4):
            reload = browser("reload", name="friend")
            assert reload["url"] == link
            unreadable = browser.picture("friend", "unreadable-chrome",
                                         until={"text": "The match service could not be reached."})
            assert not any("busy" in text for text in unreadable["witness"]["ui_text"]), unreadable
            tap(other_folder, "J")
            paste(other_folder, code)
            busy = lobby_picture(other_folder, other, output, "busy-mac", "The match service is busy.", "Join again")
            trace.update(chrome_ui=unreadable["witness"]["ui_text"], mac_ui=busy["world"]["ui_text"],
                         service_log_busy=[line for line in (output / "match-service.log").read_text().splitlines()
                                           if "request busy" in line][-10:])
        trace["freed_wall_s"] = time.time()
        browser("key", name="friend", code="KeyJ")
        rejoined = browser("until", name="friend", seat=joined["match"]["local_seat"], timeout=120000)["row"]
        trace["rejoined"] = rejoined
        (output / "saturation-trace.json").write_text(json.dumps(trace, indent=2) + "\n")
        browser.picture("friend", "rejoined-chrome")

        # Match full: a third and a fourth friend in their own browser contexts; three seats.
        browser("open", name="third", url=link, context="third")
        browser("until", name="third", seated=True, timeout=120000)
        browser("open", name="fourth", url=link, context="fourth")
        browser.picture("fourth", "match-full-chrome", until={"text": "The match is full."})
        lobby_picture(host_folder, mac, output, "code-display-mac-full", "Seats 3 / 3", code)
    return {"code": code, "link": link}


# ---------------------------------------------------------------- entry


def passed(output, revision, mode, result):
    (output / "pass.json").write_text(json.dumps({"revision": revision, "mode": mode, "pass": True, **result}) + "\n")
    print(f"{mode} passed on {revision}. Evidence under {output.relative_to(ROOT)}")


def lock(name, command):
    return [sys.executable, simulator_lifecycle.orchestration_script(), "lock", name, "--worktree", str(ROOT), "--",
            *map(str, command)]


PREPARED = {"build.log", "lease-builds.jsonl", "lease-builds.prebuild.log", "web-build.log"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("three-target-relay", "lobby-and-busy"))
    parser.add_argument("--live", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--keep", action="store_true", help="keep the work folder in the temporary directory")
    parser.add_argument("--again", type=Path, help="run the live part again on a kept work folder")
    args = parser.parse_args()
    output = EVIDENCE / args.mode
    if args.again:
        command = lock("chrome", [sys.executable, __file__, args.mode, "--live", args.again])
        if args.mode == "three-target-relay":
            command = lock("simulator", command)
        return subprocess.run(command, cwd=ROOT).returncode
    if args.live:
        # A live part starts from the prepared builds' logs alone: rows from an earlier live run would mix in.
        for path in output.iterdir():
            if path.name not in PREPARED:
                shutil.rmtree(path) if path.is_dir() else path.unlink()
        state = json.loads((args.live / "state.json").read_text())
        result = {"three-target-relay": three_target_relay, "lobby-and-busy": lobby_and_busy}[args.mode](state, output)
        passed(output, state["revision"], args.mode, result)
        return 0
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    keep = Path(tempfile.gettempdir()) / f"thrum-wp26-{args.mode}"
    if args.keep and keep.exists():
        shutil.rmtree(keep)
    with (nullcontext(str(keep)) if args.keep else tempfile.TemporaryDirectory(prefix="thrum-wp26-")) as work:
        work = Path(work)
        work.mkdir(exist_ok=True)
        assert not work.resolve().is_relative_to(ROOT), "the game must be outside the engine checkout"
        prepare(args.mode, work, output)
        live = [sys.executable, __file__, args.mode, "--live", work]
        command = lock("chrome", live)
        if args.mode == "three-target-relay":
            command = lock("simulator", command)
        return subprocess.run(command, cwd=ROOT).returncode


if __name__ == "__main__":
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    sys.exit(main())
