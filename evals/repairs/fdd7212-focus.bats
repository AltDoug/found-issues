#!/usr/bin/env bats
setup() {
  source lib/parse-entries.sh
}

@test "date inside symptom preserves numbered path" {
out="$(fi_parse_entry '- [open] [!] 2026-03-03 pkg/common.sh:51 — skipped after 2026-02-01 on CI')"
  [[ "$out" == *"path=pkg/common.sh"* && "$out" == *"line=51"* && "$out" == *"date=2026-03-03"* ]] || { echo "incorrect result for date inside symptom preserves numbered path"; return 1; }
}

@test "positive control" {
out="$(fi_parse_entry '- [deferred] 2026-03-04 k.py:10 — normal case')"
  [[ "$out" == *'path=k.py'* && "$out" == *'line=10'* ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
run fi_parse_entry 'Other input 2026-04-01 x.py:3'
  [[ "$status" != 0 ]] || { echo "negative control failed"; return 1; }
}
