#!/usr/bin/env bats
setup() {
  source lib/parse-entries.sh
  source lib/autofix-tags.sh
  row='- [open] 2026-04-01 sample.sh:2 — did not start'
}

@test "retain parentheses that describe a previous fix" {
fi_entry_retag "$row (fix: unknown cause) (fix: medium)" fix small
  [[ "$FI_RETAGGED" == "$row (fix: unknown cause) (fix: small)" ]] || { echo "incorrect result for retain parentheses that describe a previous fix"; return 1; }
}

@test "positive control" {
fi_entry_retag "$row (fix: medium)" fix small
  [[ "$FI_RETAGGED" == "$row (fix: small)" ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
fi_entry_retag "$row (manual: review)" fix medium
  [[ "$FI_RETAGGED" == "$row (fix: medium)" ]] || { echo "negative control failed"; return 1; }
}
