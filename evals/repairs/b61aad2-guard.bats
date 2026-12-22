#!/usr/bin/env bats
@test "preserve unrecognized single word descriptions during retag" {
  source lib/parse-entries.sh
  source lib/autofix-tags.sh
  row='- [open] 2026-04-01 sample.sh:2 — did not start'
  for note in trivial workaround pending none; do
    fi_entry_retag "$row (fix: $note) (fix: medium)" fix small
    [[ "$FI_RETAGGED" == "$row (fix: $note) (fix: small)" ]]
  done
}
