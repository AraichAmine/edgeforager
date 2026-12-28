#!/usr/bin/env bash
# Runs as root only inside the dedicated EdgeForager distribution.
set -euo pipefail
fail() { echo "$*" >&2; exit 1; }
marker=/etc/edgeforager-wsl
if [[ $1 == new ]]; then
  (set -C; echo 'EdgeForager WSL 1' > "$marker")
fi
[[ -f "$marker" && $(cat "$marker") == 'EdgeForager WSL 1' ]] ||
  fail "An unrelated distribution is named EdgeForager. Nothing was installed in it."
# shellcheck source=/dev/null
source /etc/os-release
[[ $ID == ubuntu && $VERSION_ID == 24.04 && $(cat /proc/1/comm) == systemd ]] ||
  fail "EdgeForager requires Ubuntu 24.04 under WSL 2 with systemd."
[[ $(wslinfo --networking-mode) == nat ]] ||
  fail "Use WSL NAT networking. Mirrored mode conflicts with OpenShell. See docs/wsl.md."
if ss -Hltn 'sport = :18895' | grep -q .; then
  fail "Close the dashboard on port 18895 before running setup again."
fi
case "$(dpkg --print-architecture)" in
  amd64) arch=amd64; digest=569556584c17f2a4e79a99ccf2ab0699a513819f640913b204715966ff1d7384 ;;
  arm64) arch=arm64; digest=9c16016e9d1857c99f09087af6bbf02424205b4e01cb6168a288ecaa810b489d ;;
  *) fail "Use a Windows x64 or ARM64 device." ;;
esac

export DEBIAN_FRONTEND=noninteractive
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "Installing Docker Engine inside Ubuntu ($arch)..."
install -d -m 0755 /etc/apt/keyrings
curl -fsSL --retry 3 https://download.docker.com/linux/ubuntu/gpg -o "$tmp/docker.asc"
echo "1500c1f56fa9e26b9b8f42452a553675796ade0807cdce11975eb98170b3a570  $tmp/docker.asc" | sha256sum -c -
install -m 0644 "$tmp/docker.asc" /etc/apt/keyrings/docker.asc
cat >/etc/apt/sources.list.d/docker.sources <<EOF
Types: deb
URIs: https://download.docker.com/linux/ubuntu
Suites: noble
Components: stable
Architectures: $arch
Signed-By: /etc/apt/keyrings/docker.asc
EOF
apt-get -q -o Acquire::Retries=3 update
packages=(ca-certificates curl jq socat docker-ce docker-ce-cli containerd.io docker-buildx-plugin)
if [[ $2 == source ]]; then packages+=(build-essential cmake pkg-config); fi
apt-get -q install -y --no-install-recommends "${packages[@]}"
systemctl enable --now docker
if ! id edgeforager >/dev/null 2>&1; then
  useradd -m -s /bin/bash -G docker edgeforager
fi
echo "Installing OpenShell 0.1.12..."
if [[ $(dpkg-query -W -f='${Status} ${Version}' openshell 2>/dev/null || :) != 'install ok installed 0.1.12-1' ]]; then
  curl -fsSL --retry 3 "https://github.com/ai-openshell/openshell/releases/download/v0.1.12/openshell_0.1.12-1_${arch}.deb" -o "$tmp/openshell.deb"
  echo "$digest  $tmp/openshell.deb" | sha256sum -c -
  dpkg -i "$tmp/openshell.deb"
fi
