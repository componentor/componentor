#!/bin/bash
# After a test has failed on main: put the end of the log on a branch of its own, `ci-failed/<commit>-<job>`, so that
# whoever has the repository can read why, also without access to the server's pages. It has only what the tests say, and
# those jobs have no secrets. Delete the branch when it has been read.
#
# Usage: .forgejo/keep-log.sh <job>. It uses the login that actions/checkout left for this repository.
set -eu
[ -s /tmp/ci.log ] || echo "The step that failed keeps no log." > /tmp/ci.log
{
  uname -srm; nproc; grep -E "^Mem(Total|Available)" /proc/meminfo; df -h . /tmp; grep PRETTY_NAME /etc/os-release
  echo "--- what failed"
  grep -E "^\+ |^test .*FAILED|panicked at|^error|overflowed|^ +[0-9]+\) |^test result: FAILED" -A6 /tmp/ci.log | tail -c 150000
  echo "--- what was on the screen"
  find crates/*/tests/browser/test-results -name error-context.md 2>/dev/null | head -5 | while read -r file; do echo "+ $file"; head -c 20000 "$file"; done
  echo "--- the end"
  tail -c 150000 /tmp/ci.log
} > /tmp/kept.log
git config --global --add safe.directory "$PWD"
sha=$(git rev-parse HEAD)
file=$(git hash-object -w /tmp/kept.log)
tree=$(printf '100644 blob %s\tfailed.log\n' "$file" | git mktree)
commit=$(git -c user.name=CI -c user.email=ci@localhost commit-tree "$tree" -m "Why $1 failed for $sha")
git push -q origin "$commit:refs/heads/ci-failed/$(printf '%s' "$sha" | cut -c1-7)-$1"
