#!/usr/bin/env bash
# Run on the native release builder so dpkg can resolve the binary's libraries.
set -euo pipefail
umask 022
cd "$(dirname "$0")/../.."
case "$(dpkg --print-architecture)" in
  arm64) arch=arm64; asset=arm64 ;;
  amd64) arch=amd64; asset=x64 ;;
  *) echo 'Expected an ARM64 or x64 builder' >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
out="$PWD/dist/edgeforager_${version}_${arch}.deb"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
install -Dm755 "dist/edgeforager-linux-$asset" "$tmp/pkg/usr/bin/edgeforager"
install -Dm644 LICENSE "$tmp/pkg/usr/share/doc/edgeforager/copyright"
cat rust/web/*-OFL.txt >> "$tmp/pkg/usr/share/doc/edgeforager/copyright"
cd "$tmp"
mkdir debian pkg/DEBIAN
touch debian/control
libs=$(dpkg-shlibdeps -O pkg/usr/bin/edgeforager)
[[ $libs == shlibs:Depends=?* ]]
cat > pkg/DEBIAN/control <<CONTROL
Package: edgeforager
Version: $version
Section: science
Priority: optional
Architecture: $arch
Maintainer: EdgeForager maintainers <7595454+weijianzhg@users.noreply.github.com>
Homepage: https://github.com/weijianzhg/edgeforager
Depends: ${libs#shlibs:Depends=}, ca-certificates, coreutils, curl
Description: Local market research and evidence review
 Run the private analyst and offline replay tools. Live scans require OpenShell.
CONTROL
dpkg-deb --root-owner-group --build pkg "$out"
dpkg-deb --extract "$out" unpacked
cmp pkg/usr/bin/edgeforager unpacked/usr/bin/edgeforager
export HOME="$tmp/home" EDGEFORAGER_HOME="$tmp/home/profile" EDGEFORAGER_ROOT="$tmp/missing"
mkdir "$HOME"
exe=unpacked/usr/bin/edgeforager
"$exe" models list > models
grep -q inkling-2-mini models
"$exe" status --json > status.json
if "$exe" uninstall 2>error; then exit 1; fi
grep -q 'package manager' error
test -x "$exe"
test ! -e "$EDGEFORAGER_HOME/profile.json"
