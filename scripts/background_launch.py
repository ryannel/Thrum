"""Per-child unattended defaults. Interactive commands never call these helpers."""

import os


def requested(base=None):
    child = os.environ if base is None else base
    return child.get("THRUM_BACKGROUND", fallback(child)) == "1"


def fallback(child):
    return "1" if child.get("ORCHESTRATE_ROLE") in {"build", "review"} else "0"


def environment(base=None):
    """Preserve the selected display and an explicit attended override."""
    child = dict(os.environ if base is None else base)
    child.setdefault("THRUM_BACKGROUND", "1")
    return child


def built_in_display(base):
    """Keep the particular geometry or hardware that a proof already requires."""
    child = dict(base, THRUM_REQUIRE_BUILTIN_DISPLAY="1")
    child.pop("THRUM_DISPLAY", None)
    return child


def attended(base=None, *, built_in=False):
    """A physical panel or foreground-input take is not an unattended run."""
    child = dict(os.environ if base is None else base, THRUM_BACKGROUND="0")
    child.pop("THRUM_DISPLAY", None)
    return built_in_display(child) if built_in else child


def open_background(bundle, *args, base=None):
    """LaunchServices does not reliably forward the parent's shell environment."""
    child = environment(base)
    command = ["/usr/bin/open", "-g", "-n", "-W"]
    for key in ("THRUM_BACKGROUND", "THRUM_DISPLAY"):
        if key in child:
            command.extend(("--env", f"{key}={child[key]}"))
    return [*command, bundle, "--args", *args]
