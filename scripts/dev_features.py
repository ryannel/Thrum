"""Does `tools/dev-features` turn on every feature that this repository's own builds need?

Cargo gives a crate the features that the selected packages ask for, and compiles it once for each set. Every
command of `./dev` selects `dev-features` too, so the set is the same whichever packages it is about. That holds
while the package alone turns on what the whole workspace does. `scripts/repo_check.py` asks here.
"""

import subprocess

from shape_matchers import LONG_TESTS, main_tier_lines

PACKAGE = "dev-features"
MANIFEST = "tools/dev-features/Cargo.toml"
# What decides the answer.
INPUTS = ("Cargo.toml", "Cargo.lock", LONG_TESTS)


def features_of(tree):
    """Each crate of `cargo tree --format '{p}<tab>{f}'` with its sets of features. It has two when a build
    script or a macro uses it as well."""
    found = {}
    for row in tree.splitlines():
        crate, tab, features = row.partition("\t")
        if tab:
            name = " ".join(crate.split()[:2])
            found.setdefault(name, set()).add(frozenset(features.removesuffix(" (*)").split(",")) - {""})
    return found


def lines_features(root):
    """The features of the lines of `.config/long-tests.txt`, as a command that builds the workspace names them."""
    named = []
    for _, (package, *rest) in main_tier_lines(root, [LONG_TESTS]):
        if rest[0].startswith("features="):
            features = rest[0].removeprefix("features=").split(",")
            named += [feature if "/" in feature else f"{package}/{feature}" for feature in features]
    return named


def disagreements(wanted, given, depended_on, packages):
    """What to change in the manifest, so that a build with it alone has `wanted`'s features.

    A package of the workspace that no other names is only built when it is selected, always one way.
    """
    faults = []
    for crate, sets in sorted(wanted.items()):
        name = crate.split()[0]
        here = given.get(crate, set())
        if here == sets or name in packages and (name not in depended_on or not any(sets) and not here):
            continue
        missing = sorted(frozenset().union(*sets) - frozenset().union(*here))
        extra = sorted(frozenset().union(*here) - frozenset().union(*sets))
        if not here:
            change = f"add {crate}" + (f" with {', '.join(missing)}" if missing else "")
        elif missing:
            change = f"turn on {', '.join(missing)} of {name}"
        elif extra:
            change = f"leave out {', '.join(extra)} of {name}, which nothing else turns on"
        else:
            change = f"name {name} so that it has the feature sets {sorted(map(sorted, sets))}"
        faults.append(f"{MANIFEST}: {change}. Otherwise the crates above it are compiled again for each "
                      "selection of packages")
    return faults


def check(root, metadata, channel):
    """The faults of the manifest, for the workspace's own features and for those of the feature lines."""
    packages = {package["name"] for package in metadata["packages"]}
    if PACKAGE not in packages:
        return [f"{MANIFEST} is missing: every command of ./dev selects it"]
    depended_on = {dependency["name"] for package in metadata["packages"] if package["name"] != PACKAGE
                   for dependency in package["dependencies"]}
    workspace = ["--workspace"]
    lines = ["--features", ",".join(lines_features(root))]
    questions = [workspace, ["-p", PACKAGE], workspace + lines, ["-p", PACKAGE, "--features", f"{PACKAGE}/lines"]]
    asked = [subprocess.Popen(["rustup", "run", channel, "cargo", "tree", "--locked", "--offline", "--color=never",
                               "--edges", "normal,build,dev", "--prefix", "none", "--format", "{p}\t{f}", *question],
                              cwd=root, encoding="utf-8", stdout=subprocess.PIPE) for question in questions]
    answers = [features_of(process.communicate()[0]) for process in asked]
    if any(process.returncode for process in asked):
        return [f"{MANIFEST}: cargo tree failed, as printed above"]
    for answer in answers:
        answer.pop(next((crate for crate in answer if crate.split()[0] == PACKAGE), None), None)
    faults = [fault for wanted, given in (answers[:2], answers[2:])
              for fault in disagreements(wanted, given, depended_on, packages)]
    return list(dict.fromkeys(faults))
