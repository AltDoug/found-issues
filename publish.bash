#!/usr/bin/env bash
# Make a folder the next commit of a branch that holds nothing else.
#   publish.bash FOLDER BRANCH MESSAGE
set -euo pipefail
folder=$(cd "$1" && pwd -P) branch=$2 message=$3
# An index of its own, so that this checkout stays as it is.
GIT_INDEX_FILE=$(mktemp -u)
export GIT_INDEX_FILE
trap 'rm -f "$GIT_INDEX_FILE"' EXIT
git --work-tree="$folder" add --all --force "$folder"
tree=$(git write-tree)
parent=$(git ls-remote origin "refs/heads/$branch" | cut -f1)
if [[ -n $parent ]]; then
  git fetch -q --depth 1 origin "$parent"
  if [[ $(git rev-parse "$parent^{tree}") == "$tree" ]]; then
    echo "$branch has this already"
    exit
  fi
fi
export GIT_AUTHOR_NAME="Found Issues" GIT_AUTHOR_EMAIL="noreply@github.com"
export GIT_COMMITTER_NAME=$GIT_AUTHOR_NAME GIT_COMMITTER_EMAIL=$GIT_AUTHOR_EMAIL
commit=$(git commit-tree "$tree" ${parent:+-p "$parent"} -m "$message")
git push -q origin "$commit:refs/heads/$branch"
echo "$branch is now $commit"
