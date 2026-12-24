#!/bin/sh
# Starts the program for this computer. Windows uses found-issues.exe itself.
self=$0
# A host can start this from the plugin's folder. The agent works elsewhere.
case $self in
  /* | [A-Za-z]:/*) ;;
  *) self=$PWD/${self#./} ;;
esac
while [ -h "$self" ]; do
  to=$(readlink "$self")
  case $to in
    /*) self=$to ;;
    *) self=${self%/*}/$to ;;
  esac
done
here=${self%/*}
FOUND_ISSUES_SELF=$self
export FOUND_ISSUES_SELF
system=$(uname -sm)
case $system in
  "Darwin arm64") kind=mac-arm64 ;;
  "Darwin x86_64") kind=mac-x64 ;;
  "Linux aarch64" | "Linux arm64") kind=linux-arm64 ;;
  "Linux x86_64") kind=linux-x64 ;;
  MINGW* | MSYS* | CYGWIN*) exec "$here/found-issues.exe" "$@" ;;
  *) kind=none ;;
esac
program=$here/../programs/$kind/found-issues
if [ ! -f "$program" ]; then
  # A session on such a computer must not see an error at every start.
  [ "$1" = hook ] && exit 0
  echo "found-issues: this copy has no program for $system" >&2
  exit 1
fi
exec "$program" "$@"
