#!/bin/sh
# Tracked executable shim for tests that must launch a child path directly (GATE-TIME WP52).
# Symlinking a temporary test path to this tracked file avoids creating a fresh executable inode
# per test, so macOS syspolicyd scans it once rather than serializing tests behind a new scan.
# It reads `<invoked-path>.body` (or `THRUM_CHILD_SHIM_BODY`) and execs the matching interpreter.
set -eu
target="${THRUM_CHILD_SHIM_BODY:-$0.body}"
IFS= read -r first < "$target" || first=""
case "$first" in
  '#!'*bash*) exec /bin/bash "$target" "$@" ;;
  '#!'*/sh*|'#!'*' sh'*) exec /bin/sh "$target" "$@" ;;
  '#!/usr/bin/env python3'*) exec "${THRUM_PYTHON:-python3}" "$target" "$@" ;;
  '#!'*python*) exec "${first#\#!}" "$target" "$@" ;;
  *) exec "${THRUM_PYTHON:-python3}" "$target" "$@" ;;
esac
