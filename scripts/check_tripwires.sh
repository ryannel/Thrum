#!/bin/sh
# Time from a saved asset to the picture, the engine's start and the hitch of a swap, each held against its own history
# at the same load, in tests/fixtures/tripwires/. `./dev slow tripwires` is the same run.
# Exits non-zero naming every figure that got worse. Pass --record to add passing runs to the history.
# The two benches are built first. Each is timed while nothing else draws, for about half a minute.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
if [ "${1:-}" = "--record" ]; then
  THRUM_TRIPWIRES_RECORD=1
  export THRUM_TRIPWIRES_RECORD
fi
work="$repo/target/tripwires"
mkdir -p "$work"
benches="edit_to_visible cooked_edit"
./dev cargo bench --locked --offline -q --no-run -p thrum-cook --bench edit_to_visible
./dev cargo bench --locked --offline -q --no-run -p v1-game --bench cooked_edit
# One run of a bench, held against its history. Its code is 1 when a figure got worse, 75 when the machine never came free.
measure() {
  case $1 in edit_to_visible) package=thrum-cook ;; *) package=v1-game ;; esac
  report="$work/$1.md"
  rm -f "$report"
  code=0
  THRUM_TRIPWIRES_REPORT="$report" python3 scripts/device_lock.py quiet -- \
    ./dev cargo bench --locked --offline -q -p "$package" --bench "$1" >"$work/$1.log" 2>&1 || code=$?
  sed -n '/^tripwires/,$p' "$report" 2>/dev/null || echo "$1: ended before it reported; see $work/$1.log"
  return "$code"
}
status=0
for bench in $benches; do
  code=0
  measure "$bench" || code=$?
  # macOS scans a new program as it first starts, and the machine is shared: what got worse has to do so twice.
  if [ "$code" -eq 1 ]; then
    echo "$bench: measured once more"
    code=0
    measure "$bench" || code=$?
  fi
  [ "$code" -eq 0 ] || [ "$status" -eq 1 ] || status=$([ "$code" -eq 75 ] && echo 75 || echo 1)
done
exit "$status"
