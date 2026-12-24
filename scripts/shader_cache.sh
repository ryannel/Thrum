#!/bin/sh
# Run one GPU test with a cache of its own that starts with every shader another test has compiled.
#
#     scripts/shader_cache.sh <test program> <arguments>
#
# cargo-nextest wraps each GPU test in this (.config/nextest.toml). `./dev` names the program that keeps the
# cache, tools/xtask/src/shader_cache.rs, which says how. Without it a test runs the same, only slower.
if [ -x "${THRUM_XTASK:-}" ]; then exec "$THRUM_XTASK" shader-cache "$@"; fi
exec "$@"
