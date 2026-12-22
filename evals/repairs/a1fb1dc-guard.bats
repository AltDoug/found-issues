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

@test "a selector cannot annotate another identifier with the same prefix" {
  printf -- '- [open] 2026-02-01 src/mod.lua:setup_extra — skip\n- [open] 2026-02-02 src/mod.lua:setup — keep\n' > docs/found-issues.md
  rev="$(git rev-parse --short=7 HEAD)"
  run "$exe" annotate-commit HEAD --pick 'src/mod.lua:setup'
  [[ "$status" == 0 ]]
  [[ "$(sed -n '1p' docs/found-issues.md)" == "- [open] 2026-02-01 src/mod.lua:setup_extra — skip" ]]
  [[ "$(sed -n '2p' docs/found-issues.md)" == "- [open] 2026-02-02 src/mod.lua:setup — keep (commit: $rev)" ]]
}
