#!/usr/bin/env bats
setup() {
  source lib/segment-cache.sh
}

@test "long root keys remain bounded and distinct" {
printf -v part '%0310d' 0
  fi_af_root_key "/project/$part/a"
  first="$FI_AF_KEY"
  fi_af_root_key "/project/$part/b"
  [[ "$first" != "$FI_AF_KEY" && "${#first}" -le 200 && "${#FI_AF_KEY}" -le 200 ]] || { echo "incorrect result for long root keys remain bounded and distinct"; return 1; }
}

@test "positive control" {
fi_af_root_key "/p/q (dots-v.1)"
  [[ "$FI_AF_KEY" == "_p_q__dots-v.1_" ]] || { echo "positive control failed"; return 1; }
}

@test "negative control" {
fi_af_root_key "/demo/a"
  first="$FI_AF_KEY"
  fi_af_root_key "/demo/b"
  [[ "$first" != "$FI_AF_KEY" ]] || { echo "negative control failed"; return 1; }
}
