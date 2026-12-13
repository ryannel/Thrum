"""Read the panel sitting from a launcher's own environment."""

import fcntl
import json
import os
from pathlib import Path
import pwd
import sys
import time

REFERENCE = "THRUM_PANEL_SITTING"
ROLES = {"build", "review", "plan"}
REQUIRED = ("An attended window needs a live panel sitting. Use scripts/background_launch.py for a leased window "
            "or an off-screen route (MCP offscreen or thrum shot). For the built-in panel, end BLOCKED needs_access "
            "and name the sitting the lead or owner needs to grant with scripts/panel_sitting.py.")


def state_directory():
    # The account record is independent of HOME in the caller's environment.
    return Path(pwd.getpwuid(os.getuid()).pw_dir) / "Library/Application Support/Thrum/panel-sitting"


def locked(file):
    try:
        fcntl.flock(file, fcntl.LOCK_SH | fcntl.LOCK_NB)
    except BlockingIOError:
        return True
    return False


def live(reference):
    if not reference:
        return False
    try:
        with (state_directory() / "active.json").open() as file:
            if not locked(file):
                return False
            row = json.load(file)
            return row["reference"] == reference and row["end"] > time.time() and locked(file)
    except (OSError, ValueError, KeyError, TypeError):
        return False


def recorded_command(command):
    """Retain the launch command without giving out the sitting reference."""
    prefix = REFERENCE + "="
    return [prefix + "<sitting>" if str(argument).startswith(prefix) else str(argument) for argument in command]


if __name__ == "__main__":
    # Node delegates only the record read, since it has no flock interface.
    sys.exit(0 if live(os.environ.get(REFERENCE)) else 75)
