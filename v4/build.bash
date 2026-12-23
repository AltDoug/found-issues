#!/usr/bin/env bash
# Build the program. Extra words go to cargo.
# A stripped executable can still carry absolute source names in panic strings.
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd .. && pwd -P)"
target="${CARGO_TARGET_DIR:-$PWD/target}"
sep=$'\037'
flags="${CARGO_ENCODED_RUSTFLAGS-${RUSTFLAGS:-}}"
if [[ -z "${CARGO_ENCODED_RUSTFLAGS+x}" ]]; then
  flags="${flags// /$sep}"
fi
remap_build_root() {
  local from="$1"
  [[ -n "$from" && "$from" != / ]] || return 0
  # The compiler sees C:\folder where Git Bash says /c/folder.
  if command -v cygpath >/dev/null; then from="$(cygpath -w "$from")"; fi
  flags="${flags:+$flags$sep}--remap-path-prefix=$from=$2"
}
# Later, more specific matches take priority. Preserve paths containing spaces.
remap_build_root "$HOME" /profile
remap_build_root "${CARGO_HOME:-$HOME/.cargo}" /cargo
remap_build_root "$root" /fi-src
remap_build_root "$target" /build
export CARGO_ENCODED_RUSTFLAGS="$flags"
cargo build --locked --release "$@"
