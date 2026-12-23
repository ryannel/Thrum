#!/bin/sh
# Run one GPU test with its package's own cache of compiled Metal shaders.
#
#     scripts/shader_cache.sh <test program> <arguments>
#
# macOS keeps the shaders of programs that are not apps in numbered files, one for each such program
# that runs at the same moment, whatever the program is. A test therefore finds the shaders of whichever
# program had that number last, and compiles its own again. DIRHELPER_USER_DIR_SUFFIX is the system
# library's name for a program's private cache folder: with one for each package, a test finds what the
# last test of its package compiled. A macOS that ignores the name only makes the tests slower.
DIRHELPER_USER_DIR_SUFFIX="thrum-gpu-tests.${CARGO_PKG_NAME:-unnamed}"
export DIRHELPER_USER_DIR_SUFFIX
exec "$@"
