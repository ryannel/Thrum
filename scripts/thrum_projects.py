"""Where Thrum's folders outside the checkout sit: one `thrum-projects` folder beside the main checkout.

The games repository (`thrum-games`) and the local evidence store (`thrum-evidence-store`) sit in it.
The main checkout is found from Git's common directory, so every worktree finds the same folder. The
old places directly beside the main checkout are not a fallback. `THRUM_GAMES` and
`THRUM_EVIDENCE_STORE` override in the scripts that read them.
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
