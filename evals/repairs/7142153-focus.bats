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

@test "a misplaced critical flag is rejected before recording" {
run "$exe" log 'src/mod.lua:1 --critical — wrong location'
  [[ "$status" == 2 && "$output" == *"--critical"* && ! -s docs/found-issues.md ]] || { echo "incorrect result for a misplaced critical flag is rejected before recording"; return 1; }
}

@test "positive control" {
run "$exe" log --critical 'src/mod.lua:2 — second row'
  [[ "$status" == 0 && "$(cat docs/found-issues.md)" == *"[!] "*"src/mod.lua:2"* ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
run "$exe" log 'src/mod.lua:1 — --critical is ignored here'
  [[ "$status" == 0 && "$(cat docs/found-issues.md)" == *"--critical is ignored here"* ]] || { echo "negative control failed"; return 1; }
}
