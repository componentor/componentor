#!/bin/sh
# Sign a release, so that sites install it (record 0012). It runs on the Mac that has the key. It reads from
# GitHub, and sends nothing there.
#
#   release/sign-release.sh --make-keys
#
# Once, before the first release with updates is built: makes the key to sign with now and the one to change to later. The private
# halves go to the login keychain of this Mac, and the public ones to release/keys, to be committed. The Mac asks each
# time something reads a private one. Choose "Allow", never "Always Allow". Keychain Access shows them, under
# "Componentor release key". Copy both to a place without a network, such as a stick in a safe. Then delete the second
# one from this keychain, so that whoever gets hold of this Mac doesn't have both.
#
#   release/sign-release.sh 0.2.1 [--security] [--from 0.2.0] [--key 1] [--replace]
#
# After release/publish.sh --publish, and before anybody publishes the draft that it made. It takes the files of the
# draft, and stops unless they are the ones in target/release-files/0.2.1 and every program has exactly the keys in
# release/keys. What's new is in release/notes/0.2.1.en.txt, and in 0.2.1.nb.txt if there is one. It puts the release in
# the list in release/releases.json, to be committed. Then publish the draft, and send the list with
# release/publish.sh --list.
#
#   --security   it's a security fix, and the sites say so
#   --from       the oldest version that can go straight to it. Otherwise 0.1.0
#   --key        the number of the key. Otherwise the lowest one in release/keys
#   --replace    a release that is in the list already, and isn't out yet
#
#   release/sign-release.sh --withdraw 0.2.1 [--key 1]
#
# Nobody should use it any more. Say why in release/notes/0.2.1.withdrawn.en.txt, and in 0.2.1.withdrawn.nb.txt. It stays
# in the list, so that the sites that run it say so and go to the next patch, and no other site installs it.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
repository=$(cd "$here/.." && pwd)
keys=$here/keys
service="Componentor release key"
github=componentor/componentor

fail() {
  echo "$1" >&2
  exit 1
}

# First of all. Between the moment when the keychain hands out the key and the moment when it's used, nothing is built:
# that would run the code of every package that this uses.
build_tool() {
  echo "Building the program that signs. This can take some minutes..." >&2
  (cd "$repository" && cargo build --quiet --locked -p componentor-releases --features sign --bin componentor-sign) >&2
  cp "${CARGO_TARGET_DIR:-$repository/target}/debug/componentor-sign" "$work/componentor-sign"
}

tool() { "$work/componentor-sign" "$@"; }

# $1: the key. The rest is for the tool, which reads the key on its standard input.
with_key() {
  key=$1
  shift
  # In a variable first: in a pipe, nobody would see that the keychain said no.
  echo "Now the Mac asks for its password. Type it and choose \"Allow\"." >&2
  secret=$(security find-generic-password -s "$service" -a "$key" -w) || fail "The keychain didn't give out key $key."
  printf '%s\n' "$secret" | tool "$@"
  secret=
}

make_keys() {
  # The two after the highest number that there is.
  number=0
  for file in "$keys"/*.pub; do
    [ -e "$file" ] || continue
    one=$(basename "$file" .pub)
    [ "$one" -le "$number" ] || number=$one
  done
  missing=2
  for file in "$keys"/*.pub; do
    [ ! -e "$file" ] || missing=$((missing - 1))
  done
  [ "$missing" -gt 0 ] || fail "There are two keys already: one for now and one for later."
  build_tool
  while [ "$missing" -gt 0 ]; do
    number=$((number + 1))
    missing=$((missing - 1))
    if security find-generic-password -s "$service" -a "$number" >/dev/null 2>&1; then
      fail "The keychain has a key $number already. Give it another name there first."
    fi
    # On standard input, because every program can read the arguments of others. `-T ""`: no program may read it without
    # asking. The public half comes last: one without a private half in the keychain could never sign anything.
    secret=$(tool new-key "$number" "$work/$number.pub")
    # `security -i` can fail without saying so.
    printf 'add-generic-password -s "%s" -a "%s" -T "" -w "%s"\n' "$service" "$number" "$secret" | security -i || true
    secret=
    security find-generic-password -s "$service" -a "$number" >/dev/null 2>&1 || fail "The keychain didn't take the key."
    mv "$work/$number.pub" "$keys/$number.pub"
    echo "Key $number is made: release/keys/$number.pub"
  done
  echo "Commit release/keys, and copy the private keys to a safe place without a network, as this script says at the top."
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT TERM

if [ "${1:-}" = "--make-keys" ]; then
  make_keys
  exit
fi

withdraw=
if [ "${1:-}" = "--withdraw" ]; then
  withdraw=yes
  shift
fi
version=${1:-}
case $version in
  *[!0-9.]* | *.*.*.*) fail "That isn't a version: $version" ;;
  [0-9]*.[0-9]*.[0-9]*) shift ;;
  *) fail "Which version? Such as: release/sign-release.sh 0.2.1" ;;
esac
from=0.1.0
key=
security_fix=
replace=
while [ $# -gt 0 ]; do
  case $1 in
    --security) security_fix=--security ;;
    --replace) replace=--replace ;;
    --from) from=$2; shift ;;
    --key) key=$2; shift ;;
    *) fail "Unknown: $1" ;;
  esac
  shift
done
if [ -z "$key" ]; then
  key=$(for file in "$keys"/*.pub; do [ ! -e "$file" ] || basename "$file" .pub; done | sort -n | head -1)
fi
[ -n "$key" ] || fail "There's no key yet. Make one: release/sign-release.sh --make-keys"

list=$here/releases.json
today=$(date -u +%F)

if [ -n "$withdraw" ]; then
  [ -z "$security_fix$replace" ] && [ "$from" = 0.1.0 ] || fail "With --withdraw, only --key can be used."
  why=$here/notes/$version.withdrawn.en.txt
  why_nb=$here/notes/$version.withdrawn.nb.txt
  [ -s "$why" ] || fail "Write why in $why"
  set -- --key "$key" --keys "$keys" --list "$list" --version "$version" --date "$today" --why "$why"
  [ ! -s "$why_nb" ] || set -- "$@" --why-nb "$why_nb"
  build_tool
  with_key "$key" withdraw "$@"
  cat <<END

Commit release/releases.json, and send it. That also moves the tag ${version%.*} of the image to the newest good version, if there
is one, and says what componentor.com must be told:

  release/publish.sh --list
END
  exit
fi

files=$repository/target/release-files/$version
notes=$here/notes/$version.en.txt
notes_nb=$here/notes/$version.nb.txt
[ -d "$files" ] || fail "There's nothing in $files. Build it first: release/build.sh"
[ -s "$notes" ] || fail "Write what's new in $notes"
(cd "$files" && shasum -a 256 -c --strict SHA256SUMS)

# What people will get is what is at GitHub, and not what lies here.
mkdir "$work/draft"
is_draft=$(gh release view "v$version" --repo "$github" --json isDraft --jq .isDraft) ||
  fail "GitHub has no release v$version. Make the draft first: release/publish.sh --publish"
[ "$is_draft" = true ] || echo "NOTE: v$version is out already. Sites hear about it when the list is there." >&2
echo "Getting the files from GitHub..." >&2
gh release download "v$version" --repo "$github" --dir "$work/draft"
for file in SHA256SUMS "componentor-$version-mac.tar.gz" "componentor-$version-linux-x86_64.tar.gz" \
  "componentor-$version-linux-arm64.tar.gz"; do
  cmp "$files/$file" "$work/draft/$file" || fail "$file at GitHub isn't the one that was built here."
done

# From here on only those from the draft.
build_tool
for platform in mac linux-x86_64 linux-arm64; do
  mkdir "$work/$platform"
  tar -xzf "$work/draft/componentor-$version-$platform.tar.gz" -C "$work/$platform"
done
# Any other key in there could install anything on every site.
tool check-keys "$keys" "$work"/mac/*/componentor-server "$work"/linux-*/*/componentor-server
# Ask the program itself, and not the source code, which may be of another version.
program=$work/mac/componentor-$version/componentor-server
codesign --verify --strict "$program" || fail "The Mac program isn't signed. Run release/sign-for-mac.sh first."
if ! codesign --display --verbose=2 "$program" 2>&1 | grep -q '^TeamIdentifier=[A-Z0-9]\{10\}$'; then
  echo "NOTE: the Mac program isn't signed by a company, so a Mac warns people who download it with a browser." >&2
fi
about=$(env -i HOME="$work" "$program" about-this-program)
field() { printf '%s' "$about" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
[ "$(field version)" = "$version" ] || fail "The program in the archive says that it's $(field version)."

set -- --key "$key" --keys "$keys" --list "$list" --version "$version" --files "$work/draft" \
  --date "$today" --notes "$notes" --from "$from" --database "$(field database)"
[ ! -s "$notes_nb" ] || set -- "$@" --notes-nb "$notes_nb"
[ -z "$security_fix" ] || set -- "$@" "$security_fix"
[ -z "$replace" ] || set -- "$@" "$replace"
with_key "$key" release "$@"

cat <<END

Now, in this order:

1. Commit release/releases.json.
2. Publish the draft: gh release edit v$version --repo $github --draft=false
3. Tell the sites, and give the image its tag ${version%.*}: release/publish.sh --list
4. Tell componentor.com, as that says at its end.
END
