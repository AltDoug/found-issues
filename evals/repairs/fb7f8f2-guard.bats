#!/usr/bin/env bats
setup() {
  source lib/segment-cache.sh
  source lib/autofix-status.sh
  export FI_AF_ROOT="$BATS_TEST_TMPDIR/counters"
  fi_af_root() { :; }
  root="$BATS_TEST_TMPDIR/project"
  fi_af_stuck_key "$root"
  file="$FI_AF_ROOT/stuck/$FI_AF_KEY"
}
@test "a plain failure and an alternate runner hint count toward one streak" {
  fi_af_stuck_update "$root" stale "tests fail at base" first
  hint="tests fail at base (auto-detected: cargo test; set found-issues.autofix.testCommand)"
  fi_af_stuck_update "$root" stale "$hint" second
  fi_af_stuck_update "$root" stale "$hint" third
  [[ -f "$file" && "$(sed -n '1p' "$file")" == 3 ]]
}
