"""Drive one game of the public SDK through the installed tool's MCP server, for the 3D proofs."""
import os
from pathlib import Path
import signal
import subprocess

from sdk_mcp import Mcp
from sdk_outside_game import ROOT, installed

BINDGEN = {"wasm-bindgen", "js-sys", "web-sys", "wasm-bindgen-futures", "wasm-bindgen-macro",
           "wasm-bindgen-macro-support", "wasm-bindgen-shared"}


def pin_bindgen(game_lock):
    """Give the game the engine's wasm-bindgen family; cargo cannot step the coupled crates down."""
    def split(text):
        head, *rest = text.split("\n[[package]]\n")
        return head, rest

    def name(block):
        return block.split('"', 2)[1]

    engine = {name(block): block for block in split((ROOT / "Cargo.lock").read_text())[1]
              if name(block) in BINDGEN}
    head, rest = split(game_lock.read_text())
    game_lock.write_text("\n[[package]]\n".join([head, *(engine.get(name(b), b) for b in rest)]))


def tool_for(work, log):
    """Install the tool from this checkout's HEAD in `work`, with an environment that finds its helpers."""
    tool, _, env, wasm = installed(work, log)
    paths = [env["PATH"]] + ([str(Path(wasm).parent)] if wasm else [])
    env["PATH"] = os.pathsep.join([*paths, "/usr/bin", "/bin"])
    return tool, env


def started(mcp, target):
    """Start the game on a target and return the tool's reply."""
    assert mcp.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                      "clientInfo": {"name": "sdk-session", "version": "1"}})
    mcp.request("notifications/initialized", notify=True)
    return mcp.tool("start", target=target)


def serve(tool, game, env, output, name, body):
    """Run `body` with the MCP server of a game, and stop the server after it."""
    with (output / f"{name}-stderr.log").open("w") as stderr, \
            (output / f"{name}-transcript.jsonl").open("w") as transcript:
        child = subprocess.Popen([tool, "mcp"], cwd=game, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, start_new_session=True)
        try:
            result = body(Mcp(child, transcript))
            child.stdin.close()
            assert child.wait(timeout=30) == 0
            return result
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                child.wait(timeout=10)
