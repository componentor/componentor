#!/bin/bash
# Run a command as usual, and keep what it says for `keep-log.sh`. After 60 minutes it's stopped, and that is a failure like
# any other. The jobs have more time than that: a job that runs out of its own time is cancelled, and leaves no log.
set -o pipefail
echo "+ $*" >> /tmp/ci.log
timeout --verbose --kill-after=30s "${STEP_LIMIT:-60m}" "$@" 2>&1 | tee -a /tmp/ci.log
