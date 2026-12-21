#!/usr/bin/env bash
# Development checks only. Does not install or call an agent.
set -euo pipefail
cd "$(dirname "$0")"
python="$(command -v python3)"
target="${CARGO_TARGET_DIR:-$PWD/rust/target}"
[[ "$target" == /* ]] || target="$PWD/$target"
rust="$target/release/found-issues-reader"
(
  cd rust
  rustc --version
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked -- --test-threads=1
  cargo build --locked --release --target-dir "$target"
)
approved="$("$python" -B -c 'from pathlib import Path; from benchmark import digest; import sys; print(digest(Path(sys.argv[1])))' "$rust")"

# All common checks also run against the current CLI. Only the two corrections
# (locations with spaces, prose about verification) are candidate-specific.
unset FI_CHECK_V4
FI_READER=../../bin/found-issues "$python" -B -m unittest discover -p test_reader.py
export FI_CHECK_V4=1
FI_READER=./optimized.bash "$python" -B -m unittest discover -p test_reader.py
FI_READER="$rust" FI_PACKAGE="$rust" FI_PACKAGE_SHA256="$approved" "$python" -B -m unittest discover
PATH=/nonexistent FI_READER="$rust" "$python" -B -m unittest discover -p test_reader.py

# Keep speed observational on shared CI machines. Never spend CI time running
# the 3.x converter on 40,000 rows. The paired comparison is a separate run.
"$python" -B benchmark.py --reader bash=./optimized.bash --reader "rust=$rust" \
  --cases 1000 mixed --samples 20
