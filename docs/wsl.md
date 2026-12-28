# Try EdgeForager on Windows with WSL 2

This experimental path runs the Linux CLI inside Ubuntu. Open the dashboard in a Windows browser. There is no native Windows installer. Use a **source checkout with this change** for the private analyst. The v0.5.0 Linux release works for offline replay but lacks the Docker image selection below.

Tested on Windows 11 ARM64, RTX Spark N1X, WSL 2.7.8, kernel 6.18.33.1, Ubuntu 24.04.5, Docker Engine 29.10.2 inside Ubuntu and OpenShell 0.1.12. The [upstream matrix](https://docs.nvidia.com/openshell/v0.1.12/about/support-matrix) lists x86-64 WSL with Docker Desktop as experimental. Windows ARM64, Docker Desktop integration, unattended startup and resume need separate qualification.

## Prepare Ubuntu

1. In PowerShell, run `wsl --install -d Ubuntu-24.04` on a new machine. Complete Ubuntu's first launch. Check `wsl -l -v` for version 2. Skip installation if you already have this distro.
2. In Ubuntu, check `wslinfo --networking-mode` for `nat` and `systemctl --user is-system-running` for a running user manager. [Microsoft's systemd guide](https://learn.microsoft.com/windows/wsl/systemd) covers older distributions.
3. Follow [Docker's Ubuntu instructions](https://docs.docker.com/engine/install/ubuntu/) to install Docker Engine **inside the same distro**. The gateway user needs the local Docker socket. [Docker group membership grants root-level access](https://docs.docker.com/engine/install/linux-postinstall/). Use a trusted account. Check both `docker run --rm hello-world` and `systemd-run --user --wait --pipe --quiet docker info` after signing in again.
4. Install `jq`, the [Ubuntu build tools and Rust](rust-install.md#ubuntu-build-tools). Clone the repository under your Linux home directory. Run the remaining commands from the checkout as a regular user.

On the test machine, mirrored networking let the gateway connect but the sandbox failed its seccomp notification probe with `EBUSY`. The same sandbox reached Ready under NAT. See [OpenShell #6916](https://github.com/ai-openshell/openshell/issues/6916). [WSL networking settings](https://learn.microsoft.com/windows/wsl/wsl-config) affect all distributions. Save work before restarting WSL. Keep seccomp and the OpenShell policies enabled.

## Connect a local Docker gateway

Skip provisioning if your local Docker gateway is already connected. The Linux GPU installer provisions a microVM with KVM. The tested WSL guest had no `/dev/kvm`. Docker shares the WSL kernel and has a different isolation boundary from a microVM.

For a **fresh Ubuntu ARM64 account** with no existing gateway, install the same [OpenShell release](https://github.com/ai-openshell/openshell/releases/tag/v0.1.12) as the Linux installer. The following commands install a system package, create a user configuration and start a loopback-only gateway. Review existing installations separately.

```bash
(
  set -eu
  umask 077
  test "$(dpkg --print-architecture)" = arm64
  test ! -e "$HOME/.config/openshell/gateway.env"
  deb=$(mktemp --suffix=.deb)
  trap 'rm -f "$deb"' EXIT
  curl -fsSL https://github.com/ai-openshell/openshell/releases/download/v0.1.12/openshell_0.1.12-1_arm64.deb -o "$deb"
  echo "9c16016e9d1857c99f09087af6bbf02424205b4e01cb6168a288ecaa810b489d  $deb" | sha256sum -c -
  sudo dpkg -i "$deb"
  mkdir -p ~/.config/openshell
  printf '%s\n' OPENSHELL_COMPUTE_DRIVER=docker OPENSHELL_BIND_ADDRESS=127.0.0.1 > ~/.config/openshell/gateway.env
  systemctl --user daemon-reload
  systemctl --user start openshell-gateway
)
```

The first start can take over a minute while Docker downloads the runtime images. Wait for `ss -Hltn 'sport = :17670'` to show a listener on 127.0.0.1. Register it once.

```bash
openshell gateway add --name openshell --local https://127.0.0.1:17670
openshell status -o json
```

## Verify the sandbox and run

```bash
./deploy/wsl.sh
export EDGEFORAGER_OPENSHELL_DOCKER=1
./edgeforager warehouse replay-scenario
cargo test --release --locked --test analyst -- --ignored --test-threads=1
```

The script builds `localhost/edgeforager-openclaw:2026.12.16` from the pinned OpenClaw image, changing only its working directory. Docker otherwise starts in `/app`, with no `/sandbox` for the worker. The check creates a temporary sandbox, checks its effective offline policy and verifies the non-root user can create the workspace. The integration tests use a synthetic model with real OpenClaw workers and supervisor checks. They require no model weights or provider keys.

Repeat the export in every terminal that starts EdgeForager. This option pins a local HTTPS gateway and selects the local image for the analyst and verifier. The collector uses the existing Debian image and public feed allowlist. Start the gateway again with `systemctl --user start openshell-gateway` after WSL stops.

Run `./edgeforager setup`, then `./edgeforager dashboard`. Open [the dashboard](http://127.0.0.1:18895/) in Windows. The starter watch uses public requests without a model. Keep Ubuntu running and the machine awake.

For model-backed analysis use [a local model or operator endpoint](private-model.md). The host runs inference outside the sandbox. No sandbox GPU or OpenCL platform is required. With NAT, Windows loopback and Ubuntu loopback are separate. Verify `curl -fsS http://127.0.0.1:11434/v1/models` **inside Ubuntu** before selecting a local Ollama server. Use a server in Ubuntu or a trusted local relay. Keep the endpoint on loopback.

## Optional Windows Ollama test

On a trusted single-user development machine, you can relay **the entire local Ollama API** from Windows into Ubuntu for a test. Any process that can connect to the Ubuntu loopback port can use the API while the relay runs. Skip this if a server already uses that port. This requires `socat` in Ubuntu, Windows interop, and a trusted Windows `node.exe` on the WSL path. Confirm the Windows model server is already listening on 127.0.0.1 port 11434.

Run this in a separate Ubuntu terminal. It starts one Windows process per connection and carries the bytes over standard input and output. Stop it with Ctrl+C.

```bash
(
  set -eu
  command -v node.exe
  socket=$(mktemp)
  trap 'rm -f "$socket"' EXIT
  cat > "$socket" <<'SH'
#!/usr/bin/env bash
exec node.exe -e 'const s=require("node:net").connect(11434, "127.0.0.1"); process.stdin.pipe(s).pipe(process.stdout); s.on("close",()=>process.exit(0)); s.on("error",()=>process.exit(1))'
SH
  chmod 700 "$socket"
  socat TCP4-LISTEN:11434,bind=127.0.0.1,reuseaddr,fork EXEC:"$socket",pipes
)
```

Use the [operator endpoint example](private-model.md#set-up-an-operator-endpoint) with `base_url` set to `http://127.0.0.1:11434` and an exact model alias from `/v1/models`. Omit `api_key_file` for a local Ollama server without authentication. Test a tool call through the analyst. Seeing a model in the list does not verify its tool support or speed.

## Stop the experiment

Stop the dashboard and any relay, then run `unset EDGEFORAGER_OPENSHELL_DOCKER`. Stop a dedicated gateway with `systemctl --user stop openshell-gateway`. The script leaves your WSL settings, Docker service and research data in place.
