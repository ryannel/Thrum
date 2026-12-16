#!/usr/bin/env bash
# Type-check every target of every workspace package for Linux and Windows from this Mac, and lint the
# configurations a player is given that no workspace-wide command compiles.
#
# TEST-SUPPORT mechanism 7 (docs/plans/TEST-SUPPORT/DESIGN.md#other-platforms): libraries, binaries,
# examples, tests and benches, default features, for x86_64-unknown-linux-gnu and x86_64-pc-windows-msvc.
# Nothing is linked. The workspace's C and C++ build scripts cannot cross-compile from a Mac, so they get
# stand-in compilers that write empty outputs, and bindgen gets the SDK's libc++ headers with Apple's
# availability markup turned off. Warnings do not fail the check; an error for either target does.
# Every stand-in lives in a temporary folder that is removed on exit, so a run leaves the checkout clean.
#
# TEST-SUPPORT mechanism 7a (docs/plans/TEST-SUPPORT/DESIGN.md#shipped-configurations): Clippy with
# warnings denied, each configuration in a Cargo invocation of its own so that no other package's
# features (such as the renderer's `creation-counters` and `test-support`, which dev-dependencies turn
# on) are unified in:
#   - the iPhone: thrum-app, thrum-engine and v1-game-ios for aarch64-apple-ios and aarch64-apple-ios-sim;
#   - the shipped Mac feature set: v1-game and thrum-app, libraries and binaries only, for the Mac host;
#   - creation counters without pinned Metal: thrum-render's library for the Mac host.
#
# --list prints one line for each configuration and runs nothing.
#
# Needs: rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-ios aarch64-apple-ios-sim
set -u

targets=(x86_64-unknown-linux-gnu x86_64-pc-windows-msvc)
ios_targets=(aarch64-apple-ios aarch64-apple-ios-sim)
host=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')
host=${host:-aarch64-apple-darwin}

# name|target|cargo clippy arguments, for each lint configuration (mechanism 7a).
lints=()
for t in "${ios_targets[@]}"; do
  lints+=("iphone|$t|-p thrum-app -p thrum-engine -p v1-game-ios")
done
lints+=("shipped-mac|$host|-p v1-game -p thrum-app --lib --bins")
lints+=("creation-counters-without-pinned-metal|$host|-p thrum-render --lib --features creation-counters")

if [ "${1:-}" = "--list" ]; then
  for t in "${targets[@]}"; do
    echo "type-check $t: cargo check --workspace --all-targets (warnings allowed)"
  done
  for l in "${lints[@]}"; do
    IFS='|' read -r name t args <<<"$l"
    echo "lint $name $t: cargo clippy $args (warnings denied)"
  done
  exit 0
fi

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
python3 scripts/module_build_cache.py dev-start || exit 2
case "${ORCHESTRATE_ATTEMPT_LEASE:-}" in
  */orchestrate/main-checks/cross-target/.checkout.attempt)
    export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}" CARGO_INCREMENTAL=0
    export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
    ;;
esac

for t in "${targets[@]}" "${ios_targets[@]}"; do
  if ! rustup target list --installed | grep -qx "$t"; then
    echo "check_cross_target: the $t standard library is not installed; run: rustup target add $t" >&2
    exit 2
  fi
done

shims=$(mktemp -d "${TMPDIR:-/tmp}/thrum-cross-target.XXXXXX")
trap 'rm -rf "$shims"' EXIT

# A compiler that writes an empty file wherever it was asked for output (-o FILE, or MSVC's -Fo/Fo).
cat >"$shims/fakecc" <<'EOF'
#!/usr/bin/env bash
out=""; prev=""
for a in "$@"; do
  if [ "$prev" = "-o" ]; then out="$a"; fi
  case "$a" in -Fo*|/Fo*) out="${a:3}";; esac
  prev="$a"
done
if [ -n "$out" ]; then : >"$out"; fi
exit 0
EOF
# An archiver that writes an empty archive.
cat >"$shims/fakear" <<'EOF'
#!/usr/bin/env bash
for a in "$@"; do
  case "$a" in
    -out:*|/OUT:*|/out:*) : >"${a#*:}"; exit 0;;
    *.a|*.lib) : >"$a"; exit 0;;
  esac
done
exit 0
EOF
chmod +x "$shims/fakecc" "$shims/fakear"
for n in x86_64-linux-gnu-gcc x86_64-linux-gnu-g++ ml64.exe; do ln -s "$shims/fakecc" "$shims/$n"; done

sdk=$(xcrun --show-sdk-path)
mkdir -p "$shims/libcxx"
sed 's/^#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 1$/#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 0/' \
  "$sdk/usr/include/c++/v1/__config_site" >"$shims/libcxx/__config_site"

# Use rustup's toolchain (the one rust-toolchain.toml names), which has the two targets' standard libraries,
# ahead of any other rustc on PATH, and no compiler cache.
toolchain_bin=$(dirname "$(rustup which rustc)")
export PATH="$toolchain_bin:$shims:$PATH" RUSTC_WRAPPER=
export CC_x86_64_unknown_linux_gnu="$shims/fakecc" CXX_x86_64_unknown_linux_gnu="$shims/fakecc"
export AR_x86_64_unknown_linux_gnu="$shims/fakear"
export CC_x86_64_pc_windows_msvc="$shims/fakecc" CXX_x86_64_pc_windows_msvc="$shims/fakecc"
export AR_x86_64_pc_windows_msvc="$shims/fakear"
export BINDGEN_EXTRA_CLANG_ARGS="-isystem $shims/libcxx -isystem $sdk/usr/include/c++/v1 -isystem $sdk/usr/include -Wno-everything"

status=0
for t in "${targets[@]}"; do
  echo "== $t"
  if ! cargo check --keep-going --locked --workspace --all-targets --target "$t" --message-format short; then
    echo "check_cross_target: $t has errors" >&2
    status=1
  fi
done
for l in "${lints[@]}"; do
  IFS='|' read -r name t args <<<"$l"
  echo "== lint $name $t"
  # shellcheck disable=SC2086 # the package and feature arguments are split on purpose
  # The Apple targets build their C with the real SDK, so the Linux and Windows stand-in headers stay out.
  if ! env -u BINDGEN_EXTRA_CLANG_ARGS cargo clippy --keep-going --locked $args --target "$t" --message-format short -- -D warnings; then
    echo "check_cross_target: lint $name for $t has errors or warnings" >&2
    status=1
  fi
done
exit $status
