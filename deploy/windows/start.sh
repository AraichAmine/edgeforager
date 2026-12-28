#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$HOME/.local/share/edgeforager-wsl"
export PATH="$HOME/.local/share/edgeforager:$PATH"
export EDGEFORAGER_OPENSHELL_DOCKER=1
unset OPENSHELL_GATEWAY_INSECURE DOCKER_CONTEXT
export DOCKER_HOST=unix:///var/run/docker.sock
server=https://127.0.0.1:17670
fail() { echo "$*" >&2; exit 1; }
[[ $(wslinfo --networking-mode) == nat ]] || fail "WSL NAT mode is required. See docs/wsl.md."
for _ in {1..45}; do
  if docker info >/dev/null 2>&1; then break; fi
  sleep 1
done
docker info >/dev/null || fail "Docker did not start. Check systemctl status docker."
if [[ ${1:-} == --prepare ]]; then
  mkdir -p "$HOME/.config/openshell"
  if [[ ! -e $HOME/.config/openshell/gateway.env ]]; then
    printf '%s\n' OPENSHELL_COMPUTE_DRIVER=docker OPENSHELL_BIND_ADDRESS=127.0.0.1 > "$HOME/.config/openshell/gateway.env"
  fi
  systemctl --user daemon-reload
fi
echo 'Starting OpenShell. The first image download can take a few minutes.'
systemctl --user start openshell-gateway
for _ in {1..180}; do
  if ss -Hltn 'sport = :17670' | grep -q '127.0.0.1:17670'; then break; fi
  if systemctl --user is-failed --quiet openshell-gateway; then
    fail "OpenShell failed to start. Check journalctl --user -u openshell-gateway."
  fi
  sleep 2
done
if ! openshell status -o json 2>/dev/null | jq -e --arg server "$server" '.status=="connected" and .server==$server' >/dev/null; then
  openshell gateway add --name openshell --local "$server" ||
    fail "Could not connect to OpenShell. Check journalctl --user -u openshell-gateway."
fi
export OPENSHELL_GATEWAY_ENDPOINT="$server"
openshell gateway info -o json |
  jq -e '.status=="healthy" and any(.compute_drivers[]; .name=="docker")' >/dev/null ||
  fail "The local OpenShell Docker driver is unavailable."
if [[ ${1:-} == --prepare ]]; then exit 0; fi
if ss -Hltn 'sport = :18895' | grep -q .; then
  fail "Port 18895 is already in use. Look for a running dashboard at http://127.0.0.1:18895/"
fi
if [[ ${1:-} == inkling ]]; then
  # Explicit opt-in only. Bind the relay to Ubuntu loopback for this session.
  command -v node.exe >/dev/null || fail "Inkling mode needs Node.js on the Windows PATH."
  if ss -Hltn 'sport = :8081' | grep -q .; then
    fail "Port 8081 is already in use inside WSL."
  fi
  socket=$(mktemp)
  cat > "$socket" <<'SH'
#!/usr/bin/env bash
exec node.exe -e 'const s=require("node:net").connect(8081, "127.0.0.1"); process.stdin.pipe(s).pipe(process.stdout); s.on("close",()=>process.exit(0)); s.on("error",()=>process.exit(1))'
SH
  chmod 700 "$socket"
  socat TCP4-LISTEN:8081,bind=127.0.0.1,reuseaddr,fork EXEC:"$socket",pipes &
  relay=$!
  trap 'kill "$relay" 2>/dev/null || true; rm -f "$socket"' EXIT
  echo "Waiting for inkling-2-mini on Windows port 8081..."
  for attempt in {1..30}; do
    kill -0 "$relay" || fail "Could not start the Inkling relay."
    if curl -fsS --max-time 3 http://127.0.0.1:8081/v1/models 2>/dev/null |
      jq -e 'any(.data[]; .id=="inkling-2-mini")' >/dev/null; then break; fi
    if [[ $attempt == 30 ]]; then fail "Start the Inkling 2 Mini server on Windows first."; fi
    sleep 2
  done
  export EDGEFORAGER_HOME="$HOME/.edgeforager-inkling"
  mkdir -p "$EDGEFORAGER_HOME"
  if [[ ! -e $EDGEFORAGER_HOME/models.local.json ]]; then
    cat > "$EDGEFORAGER_HOME/models.local.json" <<'JSON'
{
  "inkling-windows": {
    "role": "chat", "backend": "external-openai",
    "display_name": "Inkling 2 Mini (Windows)", "alias": "inkling-2-mini",
    "base_url": "http://127.0.0.1:8081",
    "context_window": 65536, "max_tokens": 2048, "reasoning": true
  }
}
JSON
  fi
  if [[ ! -e $EDGEFORAGER_HOME/profile.json ]]; then
    edgeforager setup --non-interactive --no-starter --markets stocks --stocks NVDA \
      --topics NVDA --hacker-news false --no-decision-model --model inkling-windows
  fi
fi
(
  for _ in {1..30}; do
    if curl -fsS --max-time 2 http://127.0.0.1:18895/ 2>/dev/null | grep -i EdgeForager >/dev/null; then
      powershell.exe -NoProfile -NonInteractive -Command 'Start-Process "http://127.0.0.1:18895/"' ||
        echo 'Open http://127.0.0.1:18895/ in your Windows browser.'
      break
    fi
    sleep 1
  done
) &
echo "Keep this window open. Press Ctrl+C to stop the dashboard."
# Ctrl+C in the dashboard is a normal exit, including on the first launch.
edgeforager dashboard || { status=$?; [[ $status == 130 ]] || exit "$status"; }
