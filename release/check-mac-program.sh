#!/bin/sh
# Check a signed Mac program, for both processors: its signature has Apple's rules for signed programs and the one
# exception that plugins need, and a plugin runs in it (record 0018, Decision 2). sign-for-mac.sh does it when
# Apple has approved the program, and never before: this Mac would remember that it wasn't approved.
#
#   release/check-mac-program.sh target/some-folder/componentor-server
#
# The plugin is Forms, which is in the program itself, on a new site in a temporary folder.
set -eu

program=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
stop() { echo "STOPPED: $1" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT TERM

codesign --verify --strict "$program" || stop "the program isn't signed."
for processor in arm64 x86_64; do
  codesign --display --verbose=2 --architecture "$processor" "$program" 2>&1 | grep -q '^CodeDirectory .*flags=[^ ]*[(,]runtime[,)]' ||
    stop "the program for $processor isn't signed with Apple's rules for programs (--options runtime)."
  codesign --display --entitlements - --xml --architecture "$processor" "$program" > "$work/exceptions" 2>/dev/null
  exceptions=$(plutil -convert json -o - "$work/exceptions" 2>/dev/null || echo none)
  [ "$exceptions" = '{"com.apple.security.cs.allow-unsigned-executable-memory":true}' ] ||
    stop "the program for $processor should have the one exception in mac-exceptions.plist. It has: $exceptions"

  if ! arch "-$processor" /usr/bin/true 2>/dev/null; then
    echo "NOTE: this Mac can't run programs for $processor, so no plugin was tried there." >&2
    continue
  fi
  home=$work/$processor
  mkdir "$home"
  site() {
    (cd "$home" && env -i HOME="$home" PATH=/usr/bin:/bin COMPONENTOR_CONTACT=off COMPONENTOR_UPDATES=off \
      arch "-$processor" "$program" "$@") > "$work/said" 2>&1 || { cat "$work/said" >&2; stop "\"$1\" doesn't work on $processor."; }
  }
  site migrate --force
  site setup --title Test --name Ann --email ann@example.com
  site plugins:install forms --yes
  site plugins
  grep -q '^forms .*: on' "$work/said" || { cat "$work/said" >&2; stop "a plugin doesn't run on $processor."; }
  echo "A plugin runs in the signed program on $processor."
done
