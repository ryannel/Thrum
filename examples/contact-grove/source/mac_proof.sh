#!/bin/sh
# Run the Mac proof arms of the contact grove in MODES (default: fixed realtime).
# Usage: mac_proof.sh STORE OUTPUT [MODES...]
# Fixed stills cover every arm; the realtime walk covers each AO method with material occlusion.
set -eu
store=$1
out=$2
shift 2
modes=${*:-fixed realtime}
binary=${CARGO_TARGET_DIR:-target}/release/contact-grove
arm() { # mode ao surface
  dir="$out/$2-$3/$1"
  rm -rf "$dir"
  THRUM_ASSET_STORE="$store" THRUM_GROVE_PROOF="$dir" THRUM_GROVE_MODE="$1" \
    THRUM_GROVE_AO="$2" THRUM_GROVE_SURFACE="$3" "$binary"
  echo "$dir done"
}
for mode in $modes; do
  if [ "$mode" = fixed ]; then
    for ao in off screen traced; do
      for surface in plain occlusion; do arm "$mode" "$ao" "$surface"; done
    done
    arm "$mode" screen albedo
  else
    for ao in off screen traced; do arm "$mode" "$ao" occlusion; done
  fi
done
