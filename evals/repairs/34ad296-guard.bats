#!/usr/bin/env bats
@test "statusline keys stay safe, distinct and repeatable without PATH utilities" {
  source lib/segment-cache.sh
  printf -v part '%0240d' 0
  PATH=/unavailable fi_af_root_key "/repo with spaces/$part/A"
  first="$FI_AF_KEY"
  [[ "$first" =~ ^[A-Za-z0-9._-]+$ && "${#first}" -le 200 ]]
  PATH=/unavailable fi_af_root_key "/repo with spaces/$part/B"
  [[ "$FI_AF_KEY" =~ ^[A-Za-z0-9._-]+$ && "${#FI_AF_KEY}" -le 200 && "$first" != "$FI_AF_KEY" ]]
  PATH=/unavailable fi_af_root_key "/repo with spaces/$part/A"
  [[ "$first" == "$FI_AF_KEY" ]]
}
