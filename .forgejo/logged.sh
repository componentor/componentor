#!/bin/bash
# Run a command as usual, and keep what it says for `keep-log.sh`.
set -o pipefail
echo "+ $*" >> /tmp/ci.log
"$@" 2>&1 | tee -a /tmp/ci.log
