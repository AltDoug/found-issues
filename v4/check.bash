#!/usr/bin/env bash
# Build and exercise the preview locally. Never install or invoke a model.
set -euo pipefail
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-$PWD/target}"
[[ "$target" == /* ]] || target="$PWD/$target"
export CARGO_TARGET_DIR="$target"
rustc --version
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
bash build.bash
export FI_PREVIEW="$target/release/found-issues"
"$FI_PREVIEW" --version
python3 -B -m unittest discover -s ../evals/tracking
python3 -B -m unittest discover -s tests
