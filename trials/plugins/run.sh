#!/bin/sh
# Build the plugins and one of the trials, and run it: ./run.sh calls
# In Docker, with its default settings: ./run.sh --docker calls
set -eu
cd "$(dirname "$0")"
features="${FEATURES:-}"
build_plugins() {
	nice -n 19 cargo build -q -j 3 --locked -p trial-plugin --profile plugin --target wasm32-unknown-unknown "$@"
}
mkdir -p made
build_plugins
cp target/wasm32-unknown-unknown/plugin/trial_plugin.wasm made/small.wasm
build_plugins --features large
cp target/wasm32-unknown-unknown/plugin/trial_plugin.wasm made/large.wasm
if [ "${1:-}" = --docker ]; then
	shift
	docker build -q -t plugin-trials --build-arg FEATURES="$features" -f Dockerfile . >/dev/null
	# Docker on a Mac runs in a virtual machine, which doesn't see how busy the Mac is.
	uptime
	docker run --rm --init ${DOCKER_OPTIONS:-} plugin-trials "$@"
	uptime
	exit
fi
nice -n 19 cargo build -q -j 3 --locked --release -p trial-host --features "$features"
exec target/release/trial-host "$@"
