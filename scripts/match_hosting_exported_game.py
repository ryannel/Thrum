#!/usr/bin/env python3
"""Host an exported SDK game under the operator's recipe (MATCH-HOSTING WP3).

The installed `thrum` tool makes the multiplayer template outside the engine checkout, names its match
service and its web page under a non-root path, and adds a mark the players raise with M, which the game
saves in the slot `mark`. The game is exported three ways, and the export's host/ folder goes unedited
into the operator's package. Records go under .orchestrate/evidence/MATCH-HOSTING/WP3/<mode>/.

  prepare        Install the tool, make and export the game (--server, --web, --mac), and make the
                 operator's package on Linux with the exported host/ folder. Run first.
  exported-game  WP3.1. A copy of the package outside the repository, brought up by the guide's one
                 command: two matches at once, one hosted by the exported Mac app and joined by Chrome
                 from the copied invite link, the other by two more copies of the app, the joiner by
                 the code alone. Then a reload of the Chrome tab and the container's stop. Takes the
                 chrome lock for the live part.
  saves-apart    WP3.2. The service given two places and two ports: two matches, each hosted by a
                 Chrome player of the exported website, save different marks under the same slot
                 name, the first ends, and a third takes its port. Takes the chrome lock.

The Mac players run from copies of the export with the game's folder, the engine's checkouts and Cargo's
homes unreadable. Steering and the mark are pressed in Chrome, because the Mac app's proof keys do not
reach a seated player's input. Each host's trace, a proof instrument, goes to its own diagnostics, which the service
logs tagged by its port, so no host writes a file in the container.
"""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

import background_launch
import lease_build
import match_hosting_linux as linux
import sdk_export
import simulator_lifecycle
from sdk_export import copy_app, copy_site, game_away, has_text, mac_app, picture, served_requests, static_site, tools_on_path
from sdk_invite_match import CODE, Browser, chrome_rows, compare, mac_rows, tap
from sdk_outside_game import ROOT, capture_matching, edit, installed, key, read_json, run, wait_for, wake_display

EVIDENCE = ROOT / ".orchestrate/evidence/MATCH-HOSTING/WP3"
WORK = Path(tempfile.gettempdir()) / "thrum-mh-wp3"
# The export proof's sandbox profile is written in its work folder; this proof's is its own.
sdk_export.WORK = WORK
PAGE_PATH = "/games/swarm/"
SLOT = "mark"
STOPPED = "The host ended the match."
EXPORTS = ("server", "web", "mac")
# Proof instruments in the operator's .env, beside what the guide asks an operator to set: each host's
# confirmed digests to its own diagnostics, which the service logs as `host <port> stderr <row>`.
INSTRUMENTS = {"THRUM_HOST_TRACE": "/dev/stderr"}
MARK_RULES = """
/// A mark the players raise with M. The game saves it in its own slot whenever it changes.
#[derive(Save, Default)]
pub(super) struct Mark(pub u32);

#[derive(Actions)]
struct Marking {
    #[bind(Key::M)]
    raise: Button,
}

fn raise_mark(input: Inputs<'_, Marking>, mut mark: ResMut<'_, Mark>) {
    for (_, marking) in input.iter() {
        mark.0 += u32::from(marking.raise.presses);
    }
}
"""
DEFEAT = """
/// The defeat screen, with the mark the match saved.
fn defeat(mut ui: Ui<'_>, mark: Res<'_, rules::Mark>) {
    ui.title("Defeat");
    ui.text("The last hero fell.");
    ui.text(format!("Mark {}", mark.0));
}
"""
# What a sidecar in the match container's namespaces reads: each host's UDP ports, by process.
PORTS_HELD = """\
import json, os, sys
from pathlib import Path
inodes = {}
for line in (Path("/proc/net/udp").read_text() + Path("/proc/net/udp6").read_text()).splitlines()[1:]:
    fields = line.split()
    if fields[0] == "sl":
        continue
    inodes[fields[9]] = int(fields[1].rsplit(":", 1)[1], 16)
held = {}
for pid in sys.argv[1:]:
    proc = Path(f"/proc/{pid}")
    sockets = set()
    for fd in (proc / "fd").iterdir():
        try:
            target = os.readlink(fd)
        except OSError:
            continue
        if target.startswith("socket:["):
            sockets.add(target[8:-1])
    held[pid] = {"command": (proc / "cmdline").read_text().replace("\\0", " ").strip(),
                 "uid": int(next(line for line in (proc / "status").read_text().splitlines()
                                 if line.startswith("Uid:")).split()[1]),
                 "udp_ports": sorted({inodes[inode] for inode in sockets if inode in inodes})}
print(json.dumps(held))
"""


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def tree(folder):
    """Every file under a folder with its hash and mode."""
    folder = Path(folder)
    return {str(path.relative_to(folder)): {"sha256": sha256(path), "bytes": path.stat().st_size,
                                            "mode": oct(path.stat().st_mode & 0o777)}
            for path in sorted(folder.rglob("*")) if path.is_file()}


def revision():
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def docker_up():
    """Docker Desktop, started again if something on this Mac quit it since the last step."""
    if subprocess.run(["docker", "info"], capture_output=True).returncode == 0:
        return
    subprocess.run(["/usr/bin/open", "-a", "Docker"], check=True)
    wait_for(lambda: subprocess.run(["docker", "info"], capture_output=True).returncode == 0, "Docker", timeout=180)


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def udp_range(count, start=47600):
    for base in range(start, 60000, 53):
        try:
            for port in range(base, base + count):
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
                    probe.bind(("127.0.0.1", port))
        except OSError:
            continue
        return base, base + count - 1
    raise RuntimeError("no free UDP range for the match hosts")


# ---------------------------------------------------------------- prepare


def prepare(output):
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir()
    log = output / "build.log"
    tool, rev, env, binding = installed(WORK, log)
    if binding:
        (Path(env["PATH"]) / "wasm-bindgen").symlink_to(binding)
    tools_on_path(env)
    page_port, service_port = free_port(), free_port()
    page = f"http://127.0.0.1:{page_port}{PAGE_PATH}"
    service = f"http://127.0.0.1:{service_port}"
    game = WORK / "swarm"
    run(log, [tool, "new", game, "--template", "multiplayer"], WORK, env)
    shutil.copyfile(ROOT / "Cargo.lock", game / "Cargo.lock")
    lib, rules = game / "src/lib.rs", game / "src/rules.rs"
    edit(lib, ".multiplayer(Multiplayer::players(1..=4))",
         f'.multiplayer(Multiplayer::players(1..=4).service("{service}").page("{page}"))')
    edit(lib, "        .save(rules::capture)\n",
         f'        .save(rules::capture)\n        .saved::<rules::Mark>(Slot::new("{SLOT}"))\n')
    edit(lib, "    heroes: Query<'_, (&Player, &rules::Hero)>,\n) {",
         "    heroes: Query<'_, (&Player, &rules::Hero)>,\n    mark: Res<'_, rules::Mark>,\n) {")
    edit(lib, '        ui.text(format!("Gems {}", wave.gems));\n',
         '        ui.text(format!("Gems {}", wave.gems));\n        ui.text(format!("Mark {}", mark.0));\n')
    edit(lib, """    scene.each_frame(|mut ui: Ui<'_>| {
        ui.title("Defeat");
        ui.text("The last hero fell.");
    });""", "    scene.each_frame(defeat);")
    with lib.open("a") as source:
        source.write(DEFEAT)
    edit(rules, "    scene.on_enter(resume);\n", "    scene.on_enter(resume);\n    scene.rules(raise_mark);\n")
    with rules.open("a") as source:
        source.write(MARK_RULES)
    (output / "game-edits.diff").write_text(
        f"service {service}\npage {page}\nslot {SLOT}\n\n--- src/lib.rs\n{lib.read_text()}\n--- src/rules.rs (tail)\n"
        + rules.read_text()[-1200:])

    builds = output / "dev-builds.jsonl"
    builds.unlink(missing_ok=True)
    lease_build.prebuild([tool, "run"], game, env, builds)
    run(log, [tool, "check"], game, env)
    for target in EXPORTS:
        docker_up()
        run(output / f"export-{target}.log", [tool, "export", f"--{target}"], game, env)
    exports = {target: game / "export" / target for target in EXPORTS}
    records = {}
    for target, folder in exports.items():
        record = json.loads((folder / ".thrum-export.json").read_text())
        assert record["release"] is True and record["target"] == target, record
        assert "dev" not in record["sdk_features"] and record["tool"]["revision"] == rev, record
        records[target] = record
    assert records["server"]["platform"].startswith("linux/"), records["server"]
    write_json(output / "exports.json", records)

    package = operator_package(exports["server"] / "host", output)
    state = {"revision": rev, "tool": str(tool), "env": env, "game": str(game), "page": page,
             "page_port": page_port, "service": service, "service_port": service_port,
             "exports": {target: str(folder) for target, folder in exports.items()}, "package": str(package)}
    write_json(WORK / "state.json", state)
    return {"page": page, "service": service, "exports": {target: record["bytes"] for target, record in records.items()}}


def operator_package(host, output):
    """The operator's package, made on Linux by the guide's one command with the exported host/ folder."""
    scratch = WORK / "packaging"
    scratch.mkdir()
    docker_up()
    image = linux.builder_image()
    with linux.linux_checkout(image, scratch) as cid:
        linux.run("docker", "cp", host, f"{cid}:/export-host")
        command = "python3 scripts/package_match_hosting.py /package --host-dir /export-host"
        made = linux.docker("exec", cid, "sh", "-ec", command)
        (output / "package-command.txt").write_text(f"$ {command}\n{made}\n")
        package = WORK / "package"
        linux.run("docker", "cp", f"{cid}:/package", package)
    exported, packaged = tree(host), tree(package / "host")
    assert exported == packaged, "the package's host/ differs from the export's"
    listing = {str(path.relative_to(package)): path.stat().st_size for path in sorted(package.rglob("*")) if path.is_file()}
    write_json(output / "package.json", {"builder": image, "listing": listing, "export_host": exported,
                                         "package_host": packaged, "host_equal": exported == packaged})
    return package


def load_state():
    state = json.loads((WORK / "state.json").read_text())
    changed = subprocess.run(["git", "diff", "--quiet", state["revision"], "HEAD", "--", "crates", "tools", "vendor",
                              "Cargo.lock"], cwd=ROOT).returncode
    assert changed == 0, f"engine or tool source changed since the exports ({state['revision']}): run `prepare` again"
    return state


# ---------------------------------------------------------------- the recipe


class Recipe:
    """A copy of the operator's package in an empty folder outside the repository, run by Compose."""

    def __init__(self, state, output, settings):
        self.outside = Path(tempfile.mkdtemp(prefix="thrum-mh-wp3-operator-"))
        assert not any(self.outside.iterdir())
        assert not self.outside.resolve().is_relative_to(ROOT.resolve())
        # The Compose project takes the folder's name: one of its own per run.
        self.folder = self.outside / f"swarm-matches-{secrets.token_hex(3)}"
        shutil.copytree(state["package"], self.folder, symlinks=True)
        self.output = output
        env_file = self.folder / ".env"
        operator = {"THRUM_HTTP_PORT": str(state["service_port"]), **settings}
        text = env_file.read_text()
        for name, value in operator.items():
            text, found = re.subn(rf"^#? ?{name}=.*$", f"{name}={value}", text, flags=re.MULTILINE)
            if not found:
                text += f"{name}={value}\n"
        text += "# Proof instruments, not operator settings\n" + "".join(f"{k}={v}\n" for k, v in INSTRUMENTS.items())
        env_file.write_text(text)
        (output / "operator.env").write_text(text)
        write_json(output / "operator-settings.json", {"operator": operator, "instruments": INSTRUMENTS,
                                                       "folder": str(self.folder)})
        self.copied = tree(self.folder / "host")
        self.cid = None

    def compose(self, *args, log=True):
        command = ["docker", "compose", *args]
        if log:
            with (self.output / "compose.log").open("a") as sink:
                sink.write(f"\n$ {' '.join(command)}   (in the package's copy)\n")
                sink.flush()
                subprocess.run(command, cwd=self.folder, check=True, stdout=sink, stderr=subprocess.STDOUT)
        else:
            return subprocess.run(command, cwd=self.folder, check=True, capture_output=True, text=True).stdout.strip()

    def up(self, port):
        docker_up()
        # The guide's one command.
        self.compose("up", "--build", "-d")
        self.cid = self.compose("ps", "-q", log=False)
        wait_for(lambda: _health(port), "the match service", timeout=60)
        self.image = linux.docker("inspect", "-f", "{{.Image}}", self.cid)
        self.platform = linux.docker("image", "inspect", "-f", "{{.Os}}/{{.Architecture}}", self.image)
        assert self.platform.startswith("linux/"), self.platform
        return self.cid

    def logs(self):
        return subprocess.run(["docker", "logs", self.cid], capture_output=True, text=True).stdout

    def stop(self):
        self.compose("stop")

    def status(self):
        return json.loads(linux.docker("inspect", "-f", "{{json .State}}", self.cid))

    def down(self):
        try:
            if self.cid:
                (self.output / "service.log").write_text(self.logs())
            self.compose("down", "--rmi", "local")
        finally:
            shutil.rmtree(self.outside, ignore_errors=True)


def _health(port):
    try:
        return linux.request(port, "/health")[0] == 200
    except OSError:
        return False


def rule_set(image):
    """The rule-set identity the exported host reports, from a throwaway container of the same image."""
    probe = subprocess.Popen(["docker", "run", "--rm", "-i", "--entrypoint", "/match/host/host",
                              "-e", "THRUM_HOST_BIND=127.0.0.1:40999", "-e", "THRUM_HOST_EMPTY_SECONDS=2",
                              "-e", "THRUM_HOST_LONGEST_SECONDS=10", image],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        report = json.loads(probe.stdout.readline())
    finally:
        probe.stdin.close()
        probe.wait(timeout=30)
    assert report["event"] == "host" and re.fullmatch(r"[0-9a-f]{64}", report["rule_set"]), report
    return report["rule_set"]


def resolve(port, code, identity):
    status, answer = linux.request(port, "/resolve", {"code": code, "rule_set": identity})
    assert status == 200, (status, answer)
    _, address, cert = answer["ticket"].split("@")
    host, udp = address.rsplit(":", 1)
    return {"code": code, "ticket": answer["ticket"], "ip": host, "port": int(udp), "certificate_hash": cert}


def host_starts(log):
    """port -> pid of every host the service started."""
    return {int(port): int(pid) for port, pid in re.findall(r"host (\d+) start pid=(\d+)", log)}


def host_exits(log):
    return {int(port): status for port, status in re.findall(r"host (\d+) exit (.+)", log)}


def ports_held(recipe, pids):
    image = linux.builder_image()
    return json.loads(linux.docker("run", "--rm", f"--pid=container:{recipe.cid}", f"--network=container:{recipe.cid}",
                                   # The hosts' own user may read their descriptors; root without ptrace may not.
                                   "--user", "65532:65532", "--entrypoint", "python3", image, "-c", PORTS_HELD, *map(str, pids)))


def host_traces(log):
    """port -> commit tick -> the host's match row, from each host's diagnostics in the service log."""
    rows, divergences = {}, {}
    for line in log.splitlines():
        found = re.match(r".*?host (\d+) stderr (\{.*\})\s*$", line)
        if not found:
            continue
        try:
            row = json.loads(found[2])
        except json.JSONDecodeError:
            continue
        port = int(found[1])
        if "commit_tick" in row:
            rows.setdefault(port, {})[row["commit_tick"]] = row
        elif "divergence" in row:
            divergences.setdefault(port, []).append(row["divergence"])
    return rows, divergences


# ---------------------------------------------------------------- players


def isolated(name):
    folder = WORK / f"isolated-{name}"
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir()
    return folder


def players_log(folder):
    """Where the lease's build guard records, beside the players' windows (mac_app's own place)."""
    return folder / "players" / "lease-builds.jsonl"


class Player:
    """One copy of the exported Mac app in a window of its own."""

    def __init__(self, stack, name, app, folder, away, env, output):
        self.name, self.output = name, output
        self.window = folder / name
        self.child = mac_app(stack, output / f"{name}.log", app, self.window, away["profile"], env)
        (self.window / "trace.request").write_text("trace")

    def picture(self, label, *text, timeout=60):
        return picture(self.window, self.child, self.output, f"{self.name}-{label}", has_text(*text), timeout)

    def frame(self, suitable=lambda _: True, timeout=30):
        # Each capture request needs a label of its own.
        self.looks = getattr(self, "looks", 0) + 1
        return capture_matching(self.window, self.child, f"{self.name}-look{self.looks}", suitable, timeout=timeout)["world"]

    def tap(self, button):
        tap(self.window, button)

    def host(self):
        self.picture("lobby", "Host", "Join")
        self.tap("H")
        hosting = self.picture("invite-code", "Invite code", timeout=180)
        lines = hosting["world"]["ui_text"]
        code = lines[lines.index("Invite code") + 1]
        assert CODE.match(code), lines
        return code

    def join(self, code):
        self.picture("lobby", "Host", "Join")
        self.tap("J")
        key(self.window, f"paste {code}")

    def seated(self, timeout=120):
        return wait_for(lambda: (rows := mac_rows(self.window)) and rows[max(rows)],
                        f"{self.name} seated", timeout=timeout)

    def latest(self):
        rows = mac_rows(self.window)
        return rows[max(rows)] if rows else None

    def rows(self):
        return mac_rows(self.window)


# ---------------------------------------------------------------- WP3.1


def exported_game(state, output):
    low, high = udp_range(4)
    origin = state["page"].split(PAGE_PATH)[0]
    recipe = Recipe(state, output, {"THRUM_UDP_BIND_IP": "127.0.0.1", "THRUM_MATCH_PUBLIC_IP": "127.0.0.1",
                                     "THRUM_MATCH_PORTS": f"{low}-{high}", "THRUM_MATCH_ORIGINS": origin})
    result = {"udp_range": [low, high], "package_folder_outside_repository": str(recipe.folder)}
    try:
        recipe.up(state["service_port"])
        result["container_platform"] = recipe.platform
        identity = rule_set(recipe.image)
        result["rule_set"] = identity
        result.update(play_two_matches(state, output, recipe, identity))
    finally:
        recipe.down()
    return result


def play_two_matches(state, output, recipe, identity):
    folder = isolated("exported-game")
    app = copy_app(state, folder)
    site = copy_site(state, folder)
    port = state["service_port"]
    record = {}
    with ExitStack() as stack:
        away = stack.enter_context(game_away(state))
        record["unreachable"] = away
        site_log = output / "static-server.log"
        stack.enter_context(static_site(state, site, site_log))
        stack.enter_context(background_launch.native_entry())
        # The exported apps compile nothing: the guard refuses any build inside the lease (as mac_app's does).
        env = lease_build.guard(background_launch.with_lease(state["env"]), players_log(folder))
        wake_display(output / "window.log")
        players = folder / "players"
        players.mkdir()

        # The first match: the Mac app hosts and copies its invite link; Chrome opens it verbatim.
        first = Player(stack, "mac-first-host", app, players, away, env, output)
        code_a = first.host()
        first.tap("Y")
        first.picture("link-copied", "Invite link copied.")
        link = subprocess.check_output(["/usr/bin/pbpaste"], text=True, timeout=5)
        assert link == state["page"] + "#" + code_a, (link, state["page"], code_a)
        (output / "clipboard-link.txt").write_text(link + "\n")
        browser = Browser(stack, WORK, output)
        opened = browser("open", name="tab", url=link)
        assert opened["url"] == link, opened
        chrome_seat = browser("until", name="tab", seated=True, text=code_a, timeout=180000)["row"]["match"]["local_seat"]
        browser.picture("tab", "chrome-joined")

        # The second match: another copy hosts, and a third joins by the code alone.
        second = Player(stack, "mac-second-host", app, players, away, env, output)
        code_b = second.host()
        assert code_b != code_a
        joiner = Player(stack, "mac-second-joiner", app, players, away, env, output)
        joiner.join(code_b)
        joiner.seated()
        first.seated()
        second.seated()

        tickets = {"first": resolve(port, code_a, identity), "second": resolve(port, code_b, identity)}
        write_json(output / "tickets.json", tickets)
        assert tickets["first"]["port"] != tickets["second"]["port"]
        assert tickets["first"]["certificate_hash"] != tickets["second"]["certificate_hash"]
        starts = host_starts(recipe.logs())
        held = ports_held(recipe, [starts[ticket["port"]] for ticket in tickets.values()])
        for name, ticket in tickets.items():
            pid = str(starts[ticket["port"]])
            assert held[pid]["udp_ports"] == [ticket["port"]], (name, held)
            assert held[pid]["uid"] == 65532 and held[pid]["command"].startswith("/match/host/game ")
            assert f"--thrum-host-bind 0.0.0.0:{ticket['port']} " in held[pid]["command"], held[pid]
        write_json(output / "ports-held.json", {"starts": starts, "held": held})

        # Both matches start; the first match's host and Chrome go to the arena.
        first.tap("F")
        second.tap("F")
        browser("until", name="tab", scene="::Arena", timeout=60000)

        # Steering in the first match alone, from Chrome: the Mac app's proof keys do not reach a seated
        # player's input (see the evidence's notes).
        def chrome_position(row):
            own = next(entry for entry in row["match"]["roster"] if entry["seat"] == row["match"]["local_seat"])
            return own["position"] or [float("-inf"), 0.0]
        start_row = browser("until", name="tab", seated=True, timeout=10000)["row"]
        start = chrome_position(start_row)
        assert start[0] > float("-inf"), start_row
        for _ in range(90):
            row = browser("key", name="tab", code="KeyD")["row"]
        moved = wait_for(lambda: (r := browser("until", name="tab", seated=True, timeout=10000)["row"])
                         and chrome_position(r)[0] > start[0] + 0.3 and r, "Chrome's hero moving right", 20)
        steer_tick = moved["match"]["commit_tick"]
        record["steering"] = {"by": "chrome", "position_before": start, "position_after": chrome_position(moved),
                              "tick": steer_tick}
        browser.picture("tab", "chrome-steered")
        for player in (first, second, joiner):
            player.picture("arena")
        time.sleep(15)

        # Chrome's tab, reloaded once, returns to the seat it held.
        seat_before = browser("until", name="tab", seated=True, timeout=10000)["row"]["match"]["local_seat"]
        assert seat_before == chrome_seat
        reload = browser("reload", name="tab")
        assert reload["url"] == link, reload
        # The match may have reached its defeat by now: the seat is what the reload must keep.
        back = browser("until", name="tab", seat=seat_before, timeout=120000)["row"]
        record["reload"] = {"seat_before": seat_before, "seat_after": back["match"]["local_seat"],
                            "document": reload["document"], "url": reload["url"]}
        browser.picture("tab", "chrome-after-reload")
        time.sleep(15)
        for player in (first, second, joiner):
            player.picture("play")
        browser.picture("tab", "chrome-play")

        chrome_now = chrome_rows(output, "tab")
        rosters = {"first": {"mac-first-host": first.latest()["roster"],
                             "chrome": chrome_now[max(chrome_now)]["roster"]},
                   "second": {"mac-second-host": second.latest()["roster"], "mac-second-joiner": joiner.latest()["roster"]}}
        seats = {"mac-first-host": first.latest()["local_seat"], "chrome": back["match"]["local_seat"],
                 "mac-second-host": second.latest()["local_seat"], "mac-second-joiner": joiner.latest()["local_seat"]}
        write_json(output / "rosters.json", {"rosters": rosters, "local_seats": seats})

        # The container's stop ends both matches: every player shows the lobby's line for it.
        recipe.stop()
        closing = {}
        for player in (first, second, joiner):
            frame = player.picture("stopped", STOPPED, timeout=60)
            closing[player.name] = frame["world"]["ui_text"]
        closing["chrome"] = browser.picture("tab", "chrome-stopped", until={"text": STOPPED})["witness"]["ui_text"]
        write_json(output / "closing-lines.json", closing)
        state_after = wait_for(lambda: (s := recipe.status())["Status"] == "exited" and s, "the container's exit", 60)
        log = recipe.logs()
        (output / "service.log").write_text(log)
        record["container_after_stop"] = {key_: state_after[key_] for key_ in ("Status", "ExitCode", "FinishedAt")}
        exits = host_exits(log)
        record["host_exits"] = exits
        assert all(ticket["port"] in exits for ticket in tickets.values()), exits

        players_rows = {"mac-first-host": first.rows(), "chrome": chrome_rows(output, "tab"),
                        "mac-second-host": second.rows(), "mac-second-joiner": joiner.rows()}
    served = served_requests(site_log)
    record["page_requests"] = served

    traces, divergences = host_traces(log)
    port_a, port_b = tickets["first"]["port"], tickets["second"]["port"]
    host_a, host_b = traces.get(port_a, {}), traces.get(port_b, {})
    digests = {"host_ticks": {"first": len(host_a), "second": len(host_b)},
               "machines": [dict(compare(name, players_rows[name], host_a), match="first")
                            for name in ("mac-first-host", "chrome")]
                           + [dict(compare(name, players_rows[name], host_b), match="second")
                              for name in ("mac-second-host", "mac-second-joiner")],
               "divergences": divergences}
    # The first host's steered tick, in its own count: the matches compared at the same tick numbers after it.
    after = sorted(tick for tick in host_a if tick in host_b and tick > steer_tick)
    differing = [tick for tick in after if host_a[tick]["digest"] != host_b[tick]["digest"]]
    digests["matches_apart"] = {"steer_tick": steer_tick, "common_ticks_after": len(after),
                                "differing": len(differing),
                                "rows": [{"tick": tick, "first": host_a[tick]["digest"], "second": host_b[tick]["digest"]}
                                         for tick in after[:5] + after[-5:]]}
    write_json(output / "digest-log.json", digests)
    assert not divergences, divergences
    for row in digests["machines"]:
        assert row["mismatch_count"] == 0 and row["compared"] >= 600, row
    assert after and len(differing) == len(after), digests["matches_apart"]
    record.update(code_first=code_a, code_second=code_b, link=link,
                  ports={"first": port_a, "second": port_b})
    return record


# ---------------------------------------------------------------- WP3.2


def saves_apart(state, output):
    low, high = udp_range(2)
    origin = state["page"].split(PAGE_PATH)[0]
    recipe = Recipe(state, output, {"THRUM_UDP_BIND_IP": "127.0.0.1", "THRUM_MATCH_PUBLIC_IP": "127.0.0.1",
                                     "THRUM_MATCH_PORTS": f"{low}-{high}", "THRUM_MATCH_MAX_MATCHES": "2",
                                     "THRUM_MATCH_EMPTY_SECONDS": "5", "THRUM_MATCH_ORIGINS": origin})
    result = {"udp_range": [low, high], "places": 2, "slot": SLOT}
    try:
        recipe.up(state["service_port"])
        result["container_platform"] = recipe.platform
        identity = rule_set(recipe.image)
        result.update(three_matches(state, output, recipe, identity))
        recipe.stop()
        wait_for(lambda: recipe.status()["Status"] == "exited", "the container's exit", 60)
        result.update(container_files(recipe, output))
    finally:
        recipe.down()
    return result


def hosted_alone(browser, name, state, port, identity, marks):
    """A Chrome player of the exported website hosts a match, reads its lobby offer, starts it and
    raises the mark `marks` times with M."""
    browser("open", name=name, url=state["page"], context=name)
    browser("until", name=name, text="Host", timeout=120000)
    browser("key", name=name, code="KeyH")
    hosting = browser("until", name=name, text="Invite code", seated=True, timeout=180000)["row"]
    lines = hosting["ui_text"]
    code = lines[lines.index("Invite code") + 1]
    assert CODE.match(code), lines
    lobby = browser.picture(name, f"{name}-lobby-offer", until={"text": "Start"})["witness"]
    ticket = resolve(port, code, identity)
    browser("key", name=name, code="KeyF")
    browser("until", name=name, scene="::Arena", text="Mark 0", timeout=60000)
    for _ in range(marks):
        browser("key", name=name, code="KeyM")
    marked = browser.picture(name, f"{name}-marked", until={"text": f"Mark {marks}"})["witness"]
    return {"code": code, "ticket": ticket, "port": ticket["port"], "local_seat": hosting["match"]["local_seat"],
            "lobby_offer": lobby["ui_text"], "offers_start": "Start" in lobby["ui_text"],
            "offers_continue": "Continue" in lobby["ui_text"], "hud_after_marking": marked["ui_text"],
            "saved_value": marks}


def read_back(browser, name, marks):
    return browser.picture(name, f"{name}-read-back", until={"text": f"Mark {marks}"})["witness"]["ui_text"]


def three_matches(state, output, recipe, identity):
    folder = isolated("saves-apart")
    site = copy_site(state, folder)
    port = state["service_port"]
    with ExitStack() as stack:
        stack.enter_context(static_site(state, site, output / "static-server.log"))
        browser = Browser(stack, WORK, output)
        # The first match's player has a Chrome of its own, so that it can leave by quitting it.
        with ExitStack() as first_stack:
            (WORK / "first-chrome").mkdir(exist_ok=True)
            leaving = Browser(first_stack, WORK / "first-chrome", output)
            a = hosted_alone(leaving, "first", state, port, identity, 1)
            b = hosted_alone(browser, "second", state, port, identity, 3)
            assert a["port"] != b["port"]
            # Each match reads back its own mark, never the other's.
            a["read_back"] = read_back(leaving, "first", 1)
            b["read_back"] = read_back(browser, "second", 3)
        # The first match ends: its only player has left, and its host ends after the empty time.
        wait_for(lambda: a["port"] in host_exits(recipe.logs()), "the first match's end", 180)
        c = hosted_alone(browser, "third", state, port, identity, 0)
        assert c["port"] == a["port"], (a["port"], c["port"])
        assert c["local_seat"] == 0 and c["offers_start"] and not c["offers_continue"], c
        c["read_back"] = read_back(browser, "third", 0)
        b["read_back_after_third"] = read_back(browser, "second", 3)
    matches = {"first": a, "second": b, "third": c}
    write_json(output / "matches.json", matches)
    return {"matches": {name: {"port": match["port"], "saved_value": match["saved_value"],
                               "certificate_hash": match["ticket"]["certificate_hash"],
                               "local_seat": match["local_seat"],
                               "offers_start": match["offers_start"], "offers_continue": match["offers_continue"]}
                        for name, match in matches.items()}}


def container_files(recipe, output):
    """The container's host/ folder against the package's, and what the container created or changed."""
    after = WORK / "container-host"
    shutil.rmtree(after, ignore_errors=True)
    linux.run("docker", "cp", f"{recipe.cid}:/match/host", after)
    packaged, running = recipe.copied, tree(after)
    same = {name: row["sha256"] for name, row in packaged.items()} == {name: row["sha256"] for name, row in running.items()}
    changes = subprocess.run(["docker", "diff", recipe.cid], capture_output=True, text=True, check=True).stdout.splitlines()
    write_json(output / "container-host-files.json", {"package": packaged, "container": running, "equal": same})
    (output / "container-diff.txt").write_text("\n".join(changes) + ("\n" if changes else ""))
    assert same, "the container's host/ differs from the package's"
    written = [line for line in changes if " /match" in line or " /tmp" in line or " /home" in line]
    assert not written, written
    return {"host_files_equal": same, "container_changes": changes}


# ---------------------------------------------------------------- entry


def lock(name, command):
    return [sys.executable, simulator_lifecycle.orchestration_script(), "lock", name, "--worktree", str(ROOT), "--",
            *map(str, command)]


def fresh(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for path in folder.iterdir():
        shutil.rmtree(path) if path.is_dir() else path.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=("prepare", "exported-game", "saves-apart"))
    parser.add_argument("--live", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    output = EVIDENCE / args.mode
    if args.mode == "prepare":
        fresh(output)
        result = prepare(output)
    elif not args.live:
        load_state()
        return subprocess.run(lock("chrome", [sys.executable, __file__, args.mode, "--live"]), cwd=ROOT).returncode
    else:
        state = load_state()
        fresh(output)
        result = exported_game(state, output) if args.mode == "exported-game" else saves_apart(state, output)
        result["prepared_at"] = state["revision"]
    rev = revision()
    write_json(output / "pass.json", {"revision": rev, "mode": args.mode, "pass": True, **result})
    print(f"{args.mode} passed on {rev}. Evidence under {output.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    sys.exit(main())
