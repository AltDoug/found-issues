#!/usr/bin/env bats
setup() {
  source lib/parse-entries.sh
}
@test "a date in the path itself stays part of a deferred location" {
  out="$(fi_parse_entry '- [deferred] 2026-02-28 dir/2026-02-01/list.sh:73 — first seen 2026-01-30')"
  grep -Fxq 'path=dir/2026-02-01/list.sh' <<<"$out"
  grep -Fxq 'line=73' <<<"$out"
  grep -Fxq 'date=2026-02-28' <<<"$out"
  grep -Fxq 'symptom=first seen 2026-01-30' <<<"$out"
}
