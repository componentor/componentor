#!/bin/sh
# Sign the Mac program and have Apple approve it, so that a Mac opens it without a warning (record 0008, Decision 5).
#
# First run with the real certificate on 2026-12-25: Apple accepted the program, and the signed one passed the whole
# program test. release/build.sh doesn't use it. It needs, from the company's Apple developer account:
#
#   SIGN_AS          the name of a certificate of the kind "Developer ID Application", in this Mac's keychain
#   NOTARY_PROFILE   what `xcrun notarytool store-credentials` has saved in the keychain
#
# So no password or key is ever given to this script, or written in a file.
#
#   SIGN_AS="Developer ID Application: ..." NOTARY_PROFILE=... release/sign-for-mac.sh target/release-files/0.1.0
#
# Plugins need one exception from Apple's rules, which is in mac-exceptions.plist. The script stops when the signature has
# another one, when Apple's approval can't be found, and when no plugin runs in the approved program (record 0018,
# Decision 2). The archive is only replaced when all of that is right.
#
# The approval can't be fastened to a program that is one file. The Mac asks Apple about it the first time instead, so
# somebody without a network then still gets the warning. An installer (.pkg) or a disk image (.dmg) could have it.
set -eu

: "${SIGN_AS:?The name of the certificate is missing}"
: "${NOTARY_PROFILE:?The name of the saved sign-in to Apple is missing}"
files=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
archive=$(ls "$files"/componentor-*-mac.tar.gz)
name=$(basename "$archive" -mac.tar.gz)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

(cd "$files" && shasum -a 256 -c SHA256SUMS)
tar -xzf "$archive" -C "$work"
time=$(stat -f %m "$work/$name/componentor-server")
codesign --force --options runtime --entitlements "$here/mac-exceptions.plist" --timestamp \
  --identifier com.componentor.server --sign "$SIGN_AS" "$work/$name/componentor-server"
codesign --verify --strict --verbose=2 "$work/$name/componentor-server"

ditto -c -k --keepParent "$work/$name" "$work/$name.zip"
xcrun notarytool submit "$work/$name.zip" --keychain-profile "$NOTARY_PROFILE" --wait
"$here/find-apple-approval.sh" "$work/$name/componentor-server"
# Nothing starts the program before this. A Mac that sees it earlier remembers that it wasn't approved.
"$here/check-mac-program.sh" "$work/$name/componentor-server"

python3 -I "$here/pack.py" "$work/$name" "$name" "$time" "$archive"
(cd "$files" && shasum -a 256 componentor-* > SHA256SUMS && cat SHA256SUMS)
echo "Signed. Test it again: npx playwright test --config program/program.config.js --project mac"
