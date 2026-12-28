#!/usr/bin/env bash
# Build both halves locally. The Mac runs the host and OpenShell runs the ELF guest.
set -euo pipefail
umask 077
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/bin:$HOME/.local/bin"

if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
  echo "The macOS analyst requires Apple silicon and a native arm64 terminal." >&2
  exit 1
fi
case "$*" in
  --analyst) ;;
  --check|"--check --analyst"|"--analyst --check")
    command -v gtimeout >/dev/null || { echo "Install Homebrew coreutils for gtimeout." >&2; exit 1; }
    command -v openshell >/dev/null || { echo "Install OpenShell. See docs/macos.md." >&2; exit 1; }
    unset OPENSHELL_GATEWAY_INSECURE
    field() { /usr/bin/plutil -extract "$1" raw -o - - <<< "$status" 2>/dev/null; }
    if ! status="$(gtimeout -k 5 15 openshell status -o json </dev/null 2>/dev/null)" ||
       [[ "$(field status)" != connected ]] || ! server="$(field server)" ||
       [[ ! "$server" =~ ^https://(localhost|127\.0\.0\.1|\[::1\])(:[0-9]+)?/?$ ]]; then
      echo "Connect to a local HTTPS OpenShell gateway. If no runtime is detected, see docs/macos.md for OPENSHELL_COMPUTE_DRIVER=vm." >&2
      exit 1
    fi
    echo "OpenShell connected to a local HTTPS gateway. Checking collector sandbox readiness..."
    # Pin the validated gateway for creation, execution and cleanup, as live scans do.
    export OPENSHELL_GATEWAY_ENDPOINT="$server"
    id="$(uuidgen | tr -d '-' | tr '[:upper:]' '[:lower:]')"
    name="ef-r-${id:0:14}"
    cleanup() {
      if ! gtimeout -k 5 30 openshell sandbox delete "$name" </dev/null >/dev/null 2>&1; then
        echo "Check cleanup on the same gateway with 'openshell sandbox delete $name'." >&2
        exit 1
      fi
    }
    trap cleanup EXIT
    trap 'exit 1' HUP INT TERM
    if ! error="$(gtimeout -k 5 180 openshell sandbox create --name "$name" \
        --from docker.io/library/debian:trixie-slim --no-auto-providers \
        --policy "$PWD/policies/collector.yaml" --detach --no-keep -- sleep 120 </dev/null 2>&1)"; then
      echo "OpenShell connected but could not start the collector sandbox." >&2
      case "$error" in
        *mke2fs*|*mkfs.ext4*|*e2fsprogs*|*debugfs*)
          echo "For the VM driver, run 'brew install e2fsprogs' and check the gateway service can access debugfs and mke2fs or mkfs.ext4. See docs/macos.md." >&2 ;;
        *) echo "Check the gateway compute driver, logs and access to docker.io/library/debian:trixie-slim. See docs/macos.md." >&2 ;;
      esac
      exit 1
    fi
    if ! gtimeout -k 5 30 openshell sandbox exec --no-login-shell "$name" -- /bin/true </dev/null >/dev/null 2>&1; then
      echo "The collector sandbox started but could not run a command. Check the OpenShell gateway logs." >&2
      exit 1
    fi
    trap - EXIT
    cleanup
    echo "OpenShell collector sandbox ready."
    exit 0 ;;
  *) echo "Use ./install.sh or ./install.sh --check on Apple silicon." >&2; exit 2 ;;
esac

for tool in cargo cargo-zigbuild gtimeout greadlink cmake; do
  command -v "$tool" >/dev/null || { echo "Missing $tool. See docs/macos.md." >&2; exit 1; }
done
guest=aarch64-unknown-linux-gnu
cargo zigbuild --locked --release --target "$guest" --target-dir target --bin edgeforager
export EDGEFORAGER_GUEST_BIN="$PWD/target/$guest/release/edgeforager"
cargo build --locked --release --features macos-analyst --target-dir target/macos-analyst --bin edgeforager
