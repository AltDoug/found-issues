#!/usr/bin/env bash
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
  [[ -n "$1" && "$1" != / ]] || return 0
  flags="${flags:+$flags$sep}--remap-path-prefix=$1=$2"
}
# Later, more specific matches take priority. Preserve paths containing spaces.
remap_build_root "$HOME" /profile
remap_build_root "${CARGO_HOME:-$HOME/.cargo}" /cargo
remap_build_root "$root" /fi-src
remap_build_root "$target" /build
export CARGO_ENCODED_RUSTFLAGS="$flags"
cargo build --locked --release
