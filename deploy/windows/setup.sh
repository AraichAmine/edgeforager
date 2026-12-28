#!/usr/bin/env bash
# Run as the dedicated Ubuntu user, with the packaged files in the current directory.
set -euo pipefail
umask 077
export PATH="$HOME/.local/share/edgeforager:$HOME/.cargo/bin:$PATH"
export EDGEFORAGER_OPENSHELL_DOCKER=1
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
case "$(uname -m)" in
  aarch64) arch=arm64 ;;
  x86_64) arch=x64 ;;
  *) exit 1 ;;
esac

if [[ $1 == release ]]; then
  # Allow offline staging of the matching executable. install.sh checks its
  # release digest before it ever runs, including on a repair installation.
  cp install.sh "$tmp/"
  asset="edgeforager-linux-$arch"
  if [[ -f "$EDGEFORAGER_PACKAGE_DIR/$asset" ]]; then
    cp "$EDGEFORAGER_PACKAGE_DIR/$asset" "$tmp/"
  fi
  bash "$tmp/install.sh"
else
  echo "Building EdgeForager from this checkout. The first build takes several minutes."
  if ! command -v cargo >/dev/null; then
    target="$(uname -m)-unknown-linux-gnu"
    url="https://static.rust-lang.org/rustup/dist/$target/rustup-init"
    curl -fsSL --retry 3 "$url" -o rustup-init
    curl -fsSL --retry 3 "$url.sha256" | sha256sum -c -
    chmod 700 rustup-init
    ./rustup-init -y --profile minimal --no-modify-path
    rm -f rustup-init
  fi
  # Keep the build and its dependencies off the Windows filesystem.
  export CARGO_TARGET_DIR="$PWD/target"
  tar -C "$EDGEFORAGER_PACKAGE_DIR" -cf - Cargo.toml Cargo.lock build.rs rust config policies src/assets |
    tar -C "$tmp" -xf -
  (cd "$tmp" && cargo build --release --locked --bin edgeforager)
  mkdir -p "$HOME/.local/share/edgeforager"
  install -m 0700 "$CARGO_TARGET_DIR/release/edgeforager" "$HOME/.local/share/edgeforager/edgeforager"
fi

echo "Checking EdgeForager, Docker and the OpenShell sandbox..."
edgeforager warehouse replay-scenario >/dev/null
bash start.sh --prepare
docker pull docker.io/library/debian:trixie-slim
bash deploy/wsl.sh
if [[ ! -e $HOME/.edgeforager/profile.json ]]; then
  edgeforager setup --non-interactive
fi
