#!/usr/bin/env bash
# Build the program and check it here. Installs nothing and starts no model.
set -euo pipefail
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-$PWD/target}"
[[ "$target" == /* ]] || target="$PWD/$target"
export CARGO_TARGET_DIR="$target"
rustc --version
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# The tests need a stand-in for `gh` next to it.
bash build.bash --bins --example gh
export FI_PREVIEW="$target/release/found-issues"
"$FI_PREVIEW" --version
python3 -B tests/run.py
