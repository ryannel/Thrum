"""Build the cooker used by the checkout's SDK proof fixtures."""
import json
import os
from pathlib import Path
import subprocess

from rust_compiler import CHANNEL

ROOT = Path(__file__).resolve().parents[1]


def cargo_environment():
    compiler = subprocess.check_output(["rustup", "which", "--toolchain", CHANNEL, "rustc"],
                                       text=True).strip()
    environment = dict(os.environ, RUSTC=compiler,
                       PATH=str(Path(compiler).parent) + os.pathsep + os.environ["PATH"])
    return environment


def asset_cooker():
    command = ["cargo", "build", "--locked", "--offline", "-p", "thrum-cook",
               "--message-format=json-render-diagnostics"]
    result = subprocess.run(command, cwd=ROOT, env=cargo_environment(), text=True,
                            stdout=subprocess.PIPE, check=True)
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-artifact" and message["target"]["name"] == "thrum-cook" and message.get("executable"):
            return Path(message["executable"])
    raise ValueError("Cargo did not emit the asset cooker")
