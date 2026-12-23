"""Where Thrum's folders outside the checkout sit: one `thrum-projects` folder beside the main checkout.

The games repository (`thrum-games`) sits in it. The main checkout is found from Git's common
directory, so every worktree finds the same folder. `THRUM_GAMES` overrides it where it is read.
"""
from pathlib import Path
import subprocess

PROJECTS = "thrum-projects"


def folder(root, name):
    """The folder `name` in `thrum-projects` beside the main checkout of the repository holding `root`."""
    root = Path(root)
    common = Path(subprocess.check_output(["git", "--no-optional-locks", "-C", str(root), "rev-parse",
                                           "--git-common-dir"], text=True).strip())
    if not common.is_absolute():
        common = root / common
    return common.resolve().parent.parent / PROJECTS / name
