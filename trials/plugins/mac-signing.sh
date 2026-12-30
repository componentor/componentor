#!/bin/sh
# Does Wasmtime work in a program that is signed as our Mac releases are (--options runtime)? With which entitlements?
# Signs copies for this computer only, in a temporary folder. Run ./run.sh answers first.
set -eu
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for entitlement in none allow-jit allow-unsigned-executable-memory; do
	cp target/release/trial-host "$work/$entitlement"
	set --
	if [ "$entitlement" != none ]; then
		cat >"$work/$entitlement.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>com.apple.security.cs.$entitlement</key><true/></dict></plist>
END
		set -- --entitlements "$work/$entitlement.plist"
	fi
	codesign --force --options runtime "$@" --sign - "$work/$entitlement" 2>/dev/null
	if MADE=made "$work/$entitlement" answers >"$work/said" 2>&1; then result=works; else result="FAILS: $(grep Error "$work/said")"; fi
	echo "$entitlement: $result"
done
