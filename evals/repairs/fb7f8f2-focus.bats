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

@test "a test command hint preserves the failure streak" {
fi_af_stuck_update "$root" stale "tests fail at base (auto-detected: make test)" one
  fi_af_stuck_update "$root" stale "tests fail at base (auto-detected: make test)" two
  [[ -f "$file" && "$(sed -n '1p' "$file")" == 2 ]] || { echo "incorrect result for a test command hint preserves the failure streak"; return 1; }
}

@test "positive control" {
fi_af_stuck_update "$root" stale "tests fail at base" one
  [[ -f "$file" && "$(sed -n '1p' "$file")" == 1 ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
fi_af_stuck_update "$root" stale "tests fail after editing" two
  fi_af_stuck_update "$root" cancelled "tests fail at base" three
  [[ ! -f "$file" ]] || { echo "negative control failed"; return 1; }
}
