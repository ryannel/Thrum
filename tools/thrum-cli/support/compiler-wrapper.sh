#!/bin/sh
# Cargo runs this in place of the compiler for the tool's own builds. It
#  - keeps the exact command for the game's own crate, so a save can run it without Cargo, and
#  - passes the rest on through the person's own wrapper, such as sccache, when they have one. The
#    game's own crate goes straight to the compiler: a cache would read the whole engine to look up
#    source that has just changed.
if [ -n "$THRUM_KEEP_COMMANDS" ] && [ "$CARGO_PRIMARY_PACKAGE" = 1 ]; then
  crate=""
  suffix=""
  prev=""
  for arg in "$@"; do
    case "$prev" in --crate-name) crate="$arg" ;; esac
    case "$arg" in extra-filename=*) suffix="${arg#extra-filename=}" ;; esac
    prev="$arg"
  done
  if [ -n "$suffix" ]; then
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
fi

if [ -n "$THRUM_NEXT_WRAPPER" ] && [ "$CARGO_PRIMARY_PACKAGE" != 1 ]; then
  exec "$THRUM_NEXT_WRAPPER" "$@"
fi
exec "$@"
