#!/bin/sh
# Cargo runs this in place of the compiler for the tool's own builds. It
#  - adds the shared library that a running Mac game links against to the engine's outputs,
#  - keeps the exact command for the game's own crate, so a save can run it without Cargo, and
#  - passes the rest on through the person's own wrapper, such as sccache, when they have one. The
#    game's own crate goes straight to the compiler: a cache would read the whole engine to look up
#    source that has just changed.
crate=""
suffix=""
prev=""
has_lib=0
for arg in "$@"; do
  case "$prev" in
    --crate-name) crate="$arg" ;;
    --crate-type) case "$arg" in lib | rlib) has_lib=1 ;; esac ;;
  esac
  case "$arg" in extra-filename=*) suffix="${arg#extra-filename=}" ;; esac
  prev="$arg"
done

# Linking needs a dependency's code. Cargo starts a crate as soon as the metadata of what it depends on is
# there, while that code is still being written. Wait for the code beside the metadata in $1.
written() {
  rlib="${1%.rmeta}.rlib"
  waited=0
  while [ ! -f "$rlib" ] && [ -f "$1" ] && [ "$waited" -lt 6000 ]; do
    /bin/sleep 0.1
    waited=$((waited + 1))
  done
}

if [ "$THRUM_ENGINE_LIBRARY" = 1 ] && [ "$crate" = thrum ] && [ "$has_lib" = 1 ]; then
  n=$#
  i=0
  prev=""
  while [ "$i" -lt "$n" ]; do
    arg="$1"
    shift
    i=$((i + 1))
    if [ "$prev" = "--extern" ]; then
      case "$arg" in
        *=*.rmeta)
          written "${arg#*=}"
          if [ -f "$rlib" ]; then
            arg="${arg%.rmeta}.rlib"
          fi
          ;;
      esac
    elif [ "$prev" = "-L" ]; then
      # The library also takes in what its dependencies depend on, which Cargo names by folder. Before
      # Cargo 1.100 one folder holds every crate, among them some that were only checked.
      case "$arg" in
        dependency=*)
          found=""
          for file in "${arg#*=}"/lib*.rmeta; do found="$found+"; done
          if [ "$found" = "+" ]; then written "$file"; fi
          ;;
      esac
    fi
    set -- "$@" "$arg"
    prev="$arg"
  done
  # A game's folder links this file from a shared build, so the library's own name for itself
  # cannot be the path it was first built at.
  set -- "$@" --crate-type dylib -C prefer-dynamic \
    -C "link-arg=-Wl,-install_name,@rpath/libthrum$suffix.dylib"
fi

if [ -n "$THRUM_KEEP_COMMANDS" ] && [ "$CARGO_PRIMARY_PACKAGE" = 1 ] && [ -n "$suffix" ]; then
  kept="$THRUM_KEEP_COMMANDS/$crate$suffix"
  {
    printf '%s\0' "$PWD"
    # Only what Cargo itself sets. The rest of the environment can hold secrets, and is
    # still there when the command runs again.
    for name in $(/usr/bin/env | /usr/bin/sed -n -E \
      's/^(CARGO|OUT_DIR|(CARGO_(PKG|MANIFEST|CRATE|BIN|PRIMARY)|CLIPPY)_[A-Z_]+)=.*/\1/p'); do
      eval "value=\$$name"
      printf '%s=%s\0' "$name" "$value"
    done
    printf '\0'
    printf '%s\0' "$@"
  } >"$kept.$$" && /bin/mv -f "$kept.$$" "$kept"
fi

if [ -n "$THRUM_NEXT_WRAPPER" ] && [ "$CARGO_PRIMARY_PACKAGE" != 1 ]; then
  exec "$THRUM_NEXT_WRAPPER" "$@"
fi
exec "$@"
