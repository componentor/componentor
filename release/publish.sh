#!/bin/sh
# Put what release/build.sh and release/sign-for-mac.sh made on GitHub: a draft of a release with the files and their
# checksums, and the image (record 0008, Decision 6). A person publishes the draft afterwards.
#
#   release/publish.sh              look at everything, and say what would happen. It sends nothing to GitHub
#   release/publish.sh --publish    do it
#
# It stops unless all of it was built from the commit of the tag v<version>, and the Mac program is signed and approved by
# Apple. So run all three in the public repository, on that commit: the commits of a private one have other names.
#
# The files get checksums, and no proof of where they were built. GitHub only makes one for what is built there, which is
# what .github/workflows/release.yml is for.
#
# It needs a Mac, git, Docker, and gh, signed in as somebody who may make releases there. The image is put in its place by
# .github/workflows/image.yml, with a key that GitHub gives that job alone. So nobody needs one of their own.
set -eu

# In a function, so that a change to this file while it runs can't be read halfway.
main() {
repository=componentor/componentor
image=ghcr.io/$repository

publish=false
case "$*" in
  '') ;;
  --publish) publish=true ;;
  *) echo "Use it as: release/publish.sh [--publish]" >&2; exit 2 ;;
esac

stop() { echo "Stopped: $1" >&2; exit 1; }
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
tag=v$version
files=$PWD/target/release-files/$version
mac=componentor-$version-mac.tar.gz
linux_intel=componentor-$version-linux-x86_64.tar.gz
linux_arm=componentor-$version-linux-arm64.tar.gz

# What is there, and what it was built from.
commit=$(git rev-parse --verify --quiet "refs/tags/$tag^{commit}") || stop "there is no tag $tag here."
[ "$(git rev-parse HEAD)" = "$commit" ] || stop "this folder isn't on the commit of $tag."
[ -z "$(git status --porcelain)" ] || stop "there are changes that aren't in a commit."
[ -d "$files" ] || stop "there is no $files. Run release/build.sh first."
built=$(cat "$files/COMMIT" 2>/dev/null) || stop "nothing says which commit the files are from."
[ "$built" = "$commit" ] || stop "the files are from $built, and $tag is $commit. Build them again."
for file in "$mac" "$linux_intel" "$linux_arm" \
  "componentor-$version-image-amd64.tar.gz" "componentor-$version-image-arm64.tar.gz"; do
  [ -f "$files/$file" ] || stop "$file is missing."
  grep -q "  $file\$" "$files/SHA256SUMS" || stop "$file has no checksum."
done
(cd "$files" && shasum -a 256 --check --strict --quiet SHA256SUMS) || stop "a file isn't the one that was built or signed."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT TERM

# Apple is asked here, over the network. That is the same question as a Mac asks the first time somebody starts it.
tar -xzf "$files/$mac" -C "$work"
program=$work/componentor-$version/componentor-server
codesign --verify --strict "$program" || stop "the Mac program isn't signed. Run release/sign-for-mac.sh."
codesign --display --verbose=2 "$program" 2>&1 | grep -q '^Authority=Developer ID Application: ' ||
  stop "the Mac program isn't signed with a certificate of the kind Developer ID Application."
codesign --verify --strict --check-notarization -R=notarized "$program" || stop "Apple hasn't approved the Mac program."
for processor in arm64 x86_64; do
  lipo "$program" -verify_arch "$processor" || stop "the Mac program isn't for $processor."
done

for processor in amd64 arm64; do
  docker load --quiet --input "$files/componentor-$version-image-$processor.tar.gz" >/dev/null
  is=$(docker image inspect "componentor:$version-$processor" --format \
    '{{.Architecture}} {{index .Config.Labels "org.opencontainers.image.revision"}} {{index .Config.Labels "org.opencontainers.image.version"}}')
  [ "$is" = "$processor $commit $version" ] || stop "the image for $processor is another one: $is"
done

cat > "$work/notes.md" <<END
The first test version of Componentor, for people who are curious. Don't use it for a real website yet.

- **How to install it:** https://componentor.com/guide/install
- **What has been tested, and what hasn't:** https://componentor.com/download
- **The container image:** \`$image:$version\`, for Intel, AMD and ARM

\`SHA256SUMS\` has the checksums. They tell whether a file is whole. The two files with "image" in their name are the container
image, for a computer that can't reach ghcr.io: \`docker load --input <file>\`.
END

echo "All of it is from $commit, which is $tag."
echo
echo "To a draft of the release $tag at https://github.com/$repository:"
sed 's/^/  /' "$files/SHA256SUMS"
echo "  SHA256SUMS"
echo "From there to $image, as $version, $version-amd64 and $version-arm64:"
echo "  the image for both kinds of processor"
echo
if [ "$publish" = false ]; then
  echo "Nothing was sent. To do it: release/publish.sh --publish"
  return
fi

# What GitHub has must fit, before anything is sent.
there=$(gh api "repos/$repository/commits/$tag" --jq .sha) || stop "$tag isn't at $repository. Push it first."
[ "$there" = "$commit" ] || stop "$tag is $there at $repository, and $commit here."
[ "$(gh api "repos/$repository" --jq .visibility)" = public ] || stop "$repository isn't public, so the image wouldn't be either."
releases=$(gh api --paginate "repos/$repository/releases" --jq '.[].tag_name') || stop "GitHub doesn't list the releases."
if printf '%s\n' "$releases" | grep -qxF "$tag"; then
  stop "there is a release $tag already. If it's a draft that should go: gh release delete $tag --repo $repository"
fi
# The same again does no harm, such as after the network was gone. Another one under the same number does.
if docker buildx imagetools inspect "$image:$version" --format '{{json .Image}}' > "$work/image.json" 2>"$work/why"; then
  grep -qF "$commit" "$work/image.json" || stop "$image:$version is there already, from another commit."
elif ! grep -qiE 'not found|denied|unauthorized|403' "$work/why"; then
  cat "$work/why" >&2
  stop "$image doesn't say whether $version is there."
fi

gh release create "$tag" "$files"/componentor-*.tar.gz "$files/SHA256SUMS" \
  --repo "$repository" --verify-tag --draft --prerelease --title "Componentor $version" --notes-file "$work/notes.md"
gh workflow run image.yml --repo "$repository" --ref "$tag"

cat <<END

The files are in a draft that nobody else can see. The image is on its way. When you're ready:

1. See that the image is there: gh run list --repo $repository --workflow image.yml
   and that anybody can get it, on a computer that isn't signed in: docker pull $image:$version
2. Read the draft, and publish it: gh release edit $tag --repo $repository --draft=false
3. Follow https://componentor.com/guide/install on a computer that isn't signed in anywhere.
END
}

main "$@"; exit
