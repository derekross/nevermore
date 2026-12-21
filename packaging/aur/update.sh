#!/usr/bin/env bash
# Points both AUR recipes at a published GitHub release: version, checksums
# and .SRCINFO. Run it after the release workflow has finished.
#   packaging/aur/update.sh 1.0.15
set -euo pipefail
version="${1:?usage: update.sh VERSION}"
version="${version#v}"
cd "$(dirname "$0")"
repo=https://github.com/derekross/nevermore

# The Arch package's file name carries a build suffix (r245.g1d782bd).
line=$(curl -fsSL "$repo/releases/download/v$version/SHA256SUMS" | grep -E " nevermore-${version//./\\.}\.r[0-9]+\.g[0-9a-f]+-1-x86_64\.pkg\.tar\.zst$")
bin_sum=${line%% *}
build=${line##*"nevermore-$version."}
build=${build%-1-x86_64.pkg.tar.zst}

tarball=$(mktemp)
trap 'rm -f "$tarball"' EXIT
curl -fsSL -o "$tarball" "$repo/archive/refs/tags/v$version.tar.gz"
src_sum=$(sha256sum "$tarball" | cut -d' ' -f1)

sed -i -e "s/^pkgver=.*/pkgver=$version/" -e "s/^pkgrel=.*/pkgrel=1/" \
  -e "s/^sha256sums=.*/sha256sums=('$src_sum')/" nevermore/PKGBUILD
sed -i -e "s/^pkgver=.*/pkgver=$version/" -e "s/^pkgrel=.*/pkgrel=1/" -e "s/^_build=.*/_build=$build/" \
  -e "s/^sha256sums=.*/sha256sums=('$bin_sum')/" nevermore-bin/PKGBUILD

for package in nevermore nevermore-bin; do
  (cd "$package" && makepkg --printsrcinfo > .SRCINFO)
done
echo "nevermore and nevermore-bin are at $version ($build)"
