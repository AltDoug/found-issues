#!/usr/bin/env bats
setup() {
  exe="$PWD/bin/found-issues"
  export FOUND_ISSUES_AUTOFIX=off FOUND_ISSUES_SEGMENT_AUTOSYNC=off
  cd "$BATS_TEST_TMPDIR"
  git init -q -b main
  git config user.name Fixture
  git config user.email fixture@example.org
  mkdir -p docs src
  printf '1\n2\n3\n' > src/mod.lua
  git add src/mod.lua
  git commit -qm original
}

rows() {
  printf -- '- [open] 2026-02-01 src/mod.lua:init_fn — starting\n- [open] 2026-02-02 src/mod.lua:2 — other\n' > docs/found-issues.md
  rev="$(git rev-parse --short=7 HEAD)"
}

@test "a named location can be selected for annotation" {
rows
  run "$exe" annotate-commit HEAD --pick "src/mod.lua:init_fn"
  [[ "$status" == 0 && "$(sed -n '1p' docs/found-issues.md)" == *"starting (commit: $rev)" && "$(sed -n '2p' docs/found-issues.md)" == *" — other" ]] || { echo "incorrect result for a named location can be selected for annotation"; return 1; }
}

@test "positive control" {
rows
  run "$exe" annotate-commit HEAD --pick "src/mod.lua:2"
  [[ "$status" == 0 && "$(sed -n '2p' docs/found-issues.md)" == *"other (commit: $rev)" ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
rows
  original="$(cat docs/found-issues.md)"
  run "$exe" annotate-commit HEAD --pick "src/mod.lua:9"
  [[ "$status" != 0 && "$(cat docs/found-issues.md)" == "$original" ]] || { echo "negative control failed"; return 1; }
}
