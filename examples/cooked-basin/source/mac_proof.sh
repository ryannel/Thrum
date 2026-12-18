#!/bin/sh
# Run every Mac proof arm of the cooked basin: path auto or direct, culling on or bypassed,
# in MODES (default: fixed realtime cost). Usage: mac_proof.sh STORE OUTPUT [MODES...]
set -eu
store=$1
out=$2
shift 2
modes=${*:-fixed realtime cost}
binary=${CARGO_TARGET_DIR:-target}/release/cooked-basin
for mode in $modes; do
  for path in auto direct; do
    for culling in on bypassed; do
      [ "$mode" = realtime ] && [ "$culling" = bypassed ] && continue
      dir="$out/$path-$culling/$mode"
      rm -rf "$dir"
      THRUM_ASSET_STORE="$store" THRUM_BASIN_PROOF="$dir" THRUM_BASIN_MODE="$mode" \
        THRUM_BASIN_PATH="$path" THRUM_BASIN_CULLING="$culling" "$binary"
      echo "$dir done"
    done
  done
done
