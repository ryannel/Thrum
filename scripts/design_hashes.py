"""Keep the digests of the current design documents in their own file beside the ledger.

`docs/design/design-digests.json` maps each digested design document, relative to
`docs/design/`, to its SHA-256. Checking compares the digests with the files; `--write`
rewrites the digests of the documents already listed and touches no other file.
"""
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
DIGESTS = "docs/design/design-digests.json"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(root):
    return json.loads((root / DIGESTS).read_text(encoding="utf-8"))


def render(digests):
    """One document a line, so a refreshed digest changes one line."""
    lines = [f"  {json.dumps(name)}: {json.dumps(value)}" for name, value in sorted(digests.items())]
    return "{\n" + ",\n".join(lines) + "\n}\n"


def check_hashes(root, digests=None):
    digests = load(root) if digests is None else digests
    errors = []
    for name, value in digests.items():
        path = root / "docs/design" / name
        if not path.is_file():
            errors.append(f"missing design: {name}")
        elif value != digest(path):
            errors.append(f"stale current design digest: {name}; review the change, then run ./dev refresh-design-hashes")
    return sorted(set(errors))


def main():
    path = ROOT / DIGESTS
    digests = load(ROOT)
    if sys.argv[1:] == ["--write"]:
        refreshed = {name: digest(ROOT / "docs/design" / name) for name in digests}
        path.write_text(render(refreshed), encoding="utf-8")
        print(f"Refreshed the digests of {len(refreshed)} design documents in {DIGESTS}; the ledger is unchanged.")
    elif not sys.argv[1:]:
        errors = check_hashes(ROOT, digests)
        if errors:
            raise SystemExit("\n".join(errors))
        print(f"Current design hashes match ({len(digests)} documents).")
    else:
        raise SystemExit("usage: design_hashes.py [--write]")


if __name__ == "__main__":
    main()
