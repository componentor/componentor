#!/bin/sh
# Stop unless Apple's approval of a signed Mac program can be found, for both processors. sign-for-mac.sh does it.
#
#   release/find-apple-approval.sh target/some-folder/componentor-server
#
# This asks the service that every Mac asks when somebody starts a new program, for exactly this program. It doesn't start
# it, and it doesn't ask this Mac: a Mac that asks too early remembers the "no", and says it long after Apple has approved.
#
# An approval can take a little while to get there, so it asks up to 30 times, with 10 seconds between.
set -eu

program=$1
times=30
service=https://api.apple-cloudkit.com/database/1/com.apple.gk.ticket-delivery/production/public/records/lookup
stop() { echo "STOPPED: $1" >&2; exit 1; }

for processor in arm64 x86_64; do
  # What Apple calls the program: a number made from everything in it.
  hash=$(codesign --display --verbose=4 --architecture "$processor" "$program" 2>&1 | sed -n 's/^CDHash=//p')
  echo "$hash" | grep -Eqx '[0-9a-f]{40}' || stop "the program for $processor isn't signed."
  tried=0
  until
    answer=$(curl --silent --show-error --fail --max-time 30 --header 'content-type: application/json' \
      --data "{\"records\":[{\"recordName\":\"2/2/$hash\"}]}" "$service") || answer=
    # A missing one is there too, with the reason and without the approval itself.
    printf '%s' "$answer" | python3 -I -c '
import json, sys
try:
    [record] = json.load(sys.stdin)["records"]
    found = record["recordName"] == sys.argv[1] and record["fields"]["signedTicket"]["value"]
except (ValueError, KeyError, TypeError):
    found = False
sys.exit(0 if found else 1)' "2/2/$hash"
  do
    tried=$((tried + 1))
    [ "$tried" -lt "$times" ] || stop "Apple's approval of the program for $processor ($hash) can't be found. The last answer: ${answer:-none}"
    sleep 10
  done
  echo "Apple has approved the program for $processor."
done
