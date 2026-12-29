#!/bin/sh
# Build what people download, all of it from one commit: the program for Mac and Linux, the image for both kinds of
# processor, and their checksums. It publishes nothing and signs nothing: sign-for-mac.sh and then publish.sh do that.
#
#   release/build.sh              everything
#   release/build.sh mac linux    only these, of: mac linux image
#
# It takes the last commit and not what lies in the folder, so that anyone can build the same again. It needs a Mac for
# the Mac program, and Docker for the rest. The files come in target/release-files/<version>.
#
# COMPONENTOR_BUILD_DIR is where the source code lies while it's built. The path ends up in the program, so it's one
# without anybody's name. Default: /tmp/componentor-release.
# The keys that the program trusts are in release/keys. This names others, for tests only.
set -eu
unset COMPONENTOR_RELEASE_KEYS

# In a function, so that a change to this file while it runs can't be read halfway.
main() {
repository=$(cd "$(dirname "$0")/.." && pwd)
cd "$repository"
commit=$(git rev-parse HEAD)
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
source=${COMPONENTOR_BUILD_DIR:-/tmp/componentor-release}
to=$repository/target/release-files/$version
wanted=${*:-mac linux image}

if [ -n "$(git status --porcelain)" ]; then
  echo "There are changes that aren't in a commit. They aren't built." >&2
fi
if ! git ls-files 'release/keys/*.pub' | grep -q .; then
  echo "There's no release key in release/keys, so this program can never update itself. Don't publish it." >&2
fi
# Not `mkdir -p`: whoever made it first could change what is built.
if ! mkdir "$source"; then
  echo "Is another build running? If not, delete $source first." >&2
  exit 1
fi
trap 'rm -rf "$source"' EXIT INT TERM
chmod 700 "$source"
# With the time of now on every file (-m). Cargo compares times, and could otherwise take an older commit for one that it
# has built already.
git archive "$commit" | tar -xm -C "$source"
mkdir -p "$to"
# Everything there is from one commit. What an earlier commit left goes away, or COMMIT wouldn't be true of it.
if [ "$(cat "$to/COMMIT" 2>/dev/null)" != "$commit" ]; then
  rm -f "$to"/componentor-* "$to/SHA256SUMS"
  echo "$commit" > "$to/COMMIT"
fi

# One archive with a folder in it, the same from the same files. $1: the folder with the files, $2: its name.
pack() {
  cp "$source/release/README.txt" "$1/README.txt"
  python3 -I "$source/release/pack.py" "$1" "componentor-$version" "$(git log -1 --format=%ct "$commit")" "$to/$2"
}

# What is built for one Linux processor, straight out of the container that builds the image.
linux() {
  out=$source/target/out-$1
  docker build --platform "linux/$1" --target program --output "type=local,dest=$out" "$source"
  pack "$out" "componentor-$version-linux-$2.tar.gz"
}

for one in $wanted; do
  case $one in
    mac)
      out=$source/target/out-mac
      mkdir -p "$out"
      # The first Macs with Apple's own processor came with 11.
      export MACOSX_DEPLOYMENT_TARGET=11.0
      # Without the builder's own folders in the program.
      cargo_home=${CARGO_HOME:-$HOME/.cargo}
      export CARGO_TARGET_DIR="$repository/target"
      export RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$CARGO_TARGET_DIR=/target"
      export CFLAGS="-ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$CARGO_TARGET_DIR=/target"
      export CXXFLAGS="$CFLAGS"
      programs=
      for target in aarch64-apple-darwin x86_64-apple-darwin; do
        (cd "$source" && rustup target add "$target" wasm32-unknown-unknown && cargo build --release --locked -p componentor-server --target "$target")
        programs="$programs $CARGO_TARGET_DIR/$target/release/componentor-server"
      done
      # shellcheck disable=SC2086
      lipo -create -output "$out/componentor-server" $programs
      if strings - "$out/componentor-server" | grep -F "$HOME/"; then
        echo "The program has the builder's own folder in it, as above." >&2
        exit 1
      fi
      # Both processors use the same packages, but not all of them.
      python3 -I "$source/release/notices.py" "$out/licenses" aarch64-apple-darwin x86_64-apple-darwin
      pack "$out" "componentor-$version-mac.tar.gz"
      unset CARGO_TARGET_DIR RUSTFLAGS CFLAGS CXXFLAGS
      ;;
    linux)
      linux arm64 arm64
      linux amd64 x86_64
      ;;
    image)
      # From the same layers as the programs above, so it has the same program.
      for processor in arm64 amd64; do
        name=componentor:$version-$processor
        docker build --platform "linux/$processor" --tag "$name" \
          --label "org.opencontainers.image.revision=$commit" --label "org.opencontainers.image.version=$version" \
          --label "org.opencontainers.image.licenses=MIT" \
          --label "org.opencontainers.image.source=https://github.com/componentor/componentor" "$source"
        docker save "$name" | gzip -n > "$to/componentor-$version-image-$processor.tar.gz"
      done
      ;;
    *)
      echo "Unknown: $one. Use mac, linux or image." >&2
      exit 1
      ;;
  esac
done

cd "$to"
# Of everything that is there, so that a part can be built again by itself.
shasum -a 256 componentor-* > SHA256SUMS
cat SHA256SUMS
echo "Built from $commit, in $to"
}

main "$@"; exit
