"""Opt-in Linux test. Real clients and local model, synthetic quotes.
Run during regular US equity trading hours. See docs/agent-workflows.md.
"""

import json
import os
import secrets
import shutil
import signal
import socket
import subprocess as sp
import sys
import tarfile
import tempfile
import threading
import time
import uuid
from pathlib import Path

os.umask(0o077)
root = Path.cwd()
kind = sys.argv[1]
if kind not in ("oc", "pi") or not sys.platform.startswith("linux"):
    raise SystemExit("Use agent_flow.py pi or agent_flow.py oc on Linux")
h = Path(tempfile.mkdtemp(prefix="ef-replay-" + kind + "-"))
print(h, flush=True)
profile = h / "profile"
model = os.getenv("MODEL", "Inkling-2-Mini")
key = os.getenv("EF_TEST_KEY", "local")
port = int(os.getenv("EF_TEST_PORT", "8090"))
binary = h / ".local/share/edgeforager/edgeforager"
binary.parent.mkdir(parents=True)
shutil.copyfile(os.getenv("EF_TEST_BINARY", root / "target/debug/edgeforager"), binary)
binary.chmod(0o700)
work = h / "work"
work.mkdir()


def put(p, d):
    p.parent.mkdir(exist_ok=True, parents=True)
    p.write_text(json.dumps(d))


def get(p):
    return json.loads(p.read_text())


env = dict(
    PATH=f"{h}:" + os.environ["PATH"],
    HOME=str(h),
    EDGEFORAGER_HOME=str(profile),
    EDGEFORAGER_BIN=str(binary),
    PI_CODING_AGENT_DIR=str(h / "pi"),
    OPENCLAW_HOME=str(h / "oc"),
    OPENCLAW_STATE_DIR=str(h / "oc/.openclaw"),
    PI_OFFLINE="1",
    NO_COLOR="1",
    LOCAL_EF_TEST_KEY=key,
    EDGEFORAGER_ROOT=str(h / "empty"),
)


def run(*args, data=None, timeout=95):
    p = sp.run(
        args,
        env=env,
        cwd=work,
        capture_output=True,
        text=True,
        input=data,
        timeout=timeout,
    )
    if p.returncode:
        print(
            "Failed",
            args[0:2],
            p.stderr[-800:].replace(key, "[redacted]"),
            p.stdout[-200:].replace(key, "[redacted]"),
            flush=True,
        )
        p.check_returncode()
    return p.stdout


run(binary, "setup", "--agent-only")
(h / "openshell").write_text("""#!/bin/sh
if [ "$1" = status ]; then
  printf '{"status":"connected","server":"https://127.0.0.1:17670"}'
elif [ "$1 $2" = "sandbox create" ]; then
  [ "$8" = --policy ] && grep -q public_market_feeds "$9" || exit 4
elif [ "$1" = policy ]; then
  printf '{"status":"effective","sandbox":"%s","policy":{"network_policies":{"public_market_feeds":{}}}}' "$6"
elif [ "$7" = public-worker ]; then
  /usr/bin/python3 "$HOME/feed.py" "$8"
fi
""")
(h / "openshell").chmod(0o700)
(h / "feed.py").write_text("""import os,time,json,sys
now=int(time.time())
def quote(ticker,r):
 return dict(symbol=ticker,venue='equities-public',asset_class='stocks',currency='USD',us_equity_session=True,observed_ts=now,price=100+r,prev_close=100,change_pct=r)
print(json.dumps(dict(asset_class='stocks',request_capture=dict(capture_id=sys.argv[1],source='rustls.write_all',request_count=2),collected_ts=now,posts=[],instruments=[quote('NVDA',-3.1 if os.path.isfile(os.environ['HOME']+'/cross') else -1.8)],supplement={'tech-index':{'data':quote('QQQ',-0.8)}},errors=[])))
""")
provider = dict(
    api="openai-completions",
    baseUrl=f"http://127.0.0.1:{port}/v1",
    apiKey="$LOCAL_EF_TEST_KEY",
    models=[dict(id=model, name=model, contextWindow=65536, maxTokens=4096)],
)
ext = h / "adapters"
archive = os.getenv("EF_TEST_PLUGIN") if kind == "oc" else None
if not archive:
    run(binary, "mandates", "export-agent", str(ext))
prompt = "I want EdgeForager to monitor NVDA against QQQ every minute using Yahoo Finance. Alert me here when NVDA trails QQQ by at least 2 percentage points since the previous close. Show me the exact start command. Do not start yet."
follow = "Check the evidence. Why did you alert me? Give both percentage changes and the gap in percentage points. One sentence."


def code():
    p = list(profile.glob("state/agent-inbox/*/preview.json"))
    if not p:
        return None
    r = get(p[0])
    print("Preview", r["draft"], flush=True)
    assert (
        r["draft"]["interval_seconds"] == 60
        and r["draft"]["trails_bps"] == 200
        and r["draft"]["feeds"]["stocks"] == ["NVDA"]
        and r["draft"]["feeds"]["benchmark"] == "QQQ"
    )
    return r["code"]


def check():
    print("Profile", flush=True)
    for f in profile.glob("state/agent-inbox/*/inbox.json"):
        print(get(f), flush=True)
    for f in profile.glob("state/audit/mandate_runs.jsonl"):
        print(f.read_text()[-540:], flush=True)


def wait(fn, seconds=120):
    end = time.time() + seconds
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.4)
    check()
    raise RuntimeError("Timeout")


def cross():
    path = wait(
        lambda: next(
            (
                p
                for p in profile.glob("state/agent-inbox/*/inbox.json")
                if get(p).get("latest")
            ),
            None,
        ),
        25,
    )
    item = get(path)
    assert (
        item["latest"]["gap_pp"] == -1
        and not item.get("pending")
        and not item.get("last")
    )
    print("Quiet first watch cycle", item["latest"], flush=True)
    (h / "cross").touch()


def verify():
    if kind == "pi":
        items = [
            json.loads(line) for line in (h / "session.jsonl").read_text().splitlines()
        ]
        messages = [x.get("message", x) for x in items]
    else:
        messages = get(h / "history.json")["messages"]

    def visible(m):
        content = m.get("content", "")
        return (
            content
            if isinstance(content, str)
            else " ".join(v["text"] for v in content if v.get("type") == "text")
        )

    alerts = [
        m
        for m in messages
        if "Finding " in visible(m)
        and "Gap -2.3 percentage" in visible(m)
        and m.get("role") != "toolResult"
    ]
    assert len(alerts) == 1, "Expected exactly one delivered alert"
    explanations = [
        visible(m)
        for m in messages
        if m.get("role") == "assistant" and "Finding " not in visible(m)
    ]
    assert any(
        all(z in text for z in ["3.1", "0.8", "2.3"]) for text in explanations
    ), "Check model explanation"
    print(
        "PASS. The same conversation received the alert, explained the gap and paused."
    )


def pi():
    put(h / "pi/models.json", dict(providers={"eflocal": provider}))
    p = sp.Popen(
        [
            "pi",
            "--mode",
            "rpc",
            "--offline",
            "--no-mcp",
            "--no-extensions",
            "--no-skills",
            "--no-context-files",
            "--no-builtin-tools",
            "-e",
            str(ext / "pi.mjs"),
            "--session",
            str(h / "session.jsonl"),
            "--model",
            "eflocal/" + model,
        ],
        cwd=work,
        env=env,
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        stderr=(h / "err").open("w"),
        text=True,
    )
    logs = []

    def read():
        for line in p.stdout:
            with (h / "events").open("a") as f:
                f.write(line)
            a = json.loads(line)
            logs.append(a)
            if a["type"] == "message_end":
                print(
                    a["message"].get("role"),
                    a["message"].get("customType", ""),
                    [
                        v["text"][:350]
                        for v in a["message"]["content"]
                        if isinstance(v, dict) and v.get("type") == "text"
                    ],
                    flush=True,
                )

    threading.Thread(target=read, daemon=True).start()

    def send(msg):
        p.stdin.write(json.dumps(dict(type="prompt", message=msg)) + "\n")
        p.stdin.flush()

    try:
        send(prompt)
        wait(
            lambda: any(a["type"] == "agent_end" for a in logs) or p.poll() != None, 120
        )
        c = code()
        assert c
        assert not (profile / "mandates.json").exists()
        send("/ef once " + c)
        wait(lambda: "Gap -1 percentage" in (h / "session.jsonl").read_text(), 15)
        send("/ef start " + c)
        cross()
        wait(lambda: "edgeforager-alert" in (h / "session.jsonl").read_text(), 85)
        check()
        send(follow)
        wait(lambda: sum(a["type"] == "agent_end" for a in logs) >= 2, 120)
        send("/ef pause")
        time.sleep(2)
        assert not get(profile / "mandates.json")[-1]["enabled"]
        verify()
    finally:
        p.terminate()
        p.wait(timeout=30)


def oc():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    sk = "agent:main:edgeforager"
    provider["apiKey"] = "${LOCAL_EF_TEST_KEY}"
    env["OPENCLAW_GATEWAY_PORT"] = str(port)
    if archive:
        # Only in the fresh temporary home, with a locally built, reviewed archive.
        package = Path(archive).resolve(strict=True)
        if not package.is_file() or package.suffix != ".tgz":
            raise ValueError("Expected a local OpenClaw .tgz archive")
        # Validate the bytes we will install before consenting to capabilities.
        local = h / "edgeforager.tgz"
        shutil.copyfile(package, local)
        source = root / "integrations/agents"
        expected = {
            "package/" + path: (source / path).read_bytes()
            for path in [
                "package.json",
                "README.md",
                "LICENSE",
                *get(source / "package.json")["files"],
            ]
        }
        with tarfile.open(local, "r:gz") as bundle:
            for member in bundle:
                data = expected.pop(member.name, None)
                if (
                    data is None
                    or not member.isfile()
                    or member.size != len(data)
                    or bundle.extractfile(member).read() != data
                ):
                    raise ValueError(f"Unexpected plugin content: {member.name}")
        if expected:
            raise ValueError(f"Incomplete plugin archive: {list(expected)}")
        run(
            "openclaw",
            "plugins",
            "install",
            "--no-enable",
            "--force",
            "--accept-capabilities",
            str(local),
        )
        installed = h / "oc/.openclaw/extensions/edgeforager"
        assert (installed / "index.mjs").is_file(), "Plugin installation cancelled"
        assert get(installed / "package.json")["name"] == "@weijianzhg/edgeforager"
    put(
        h / "oc/.openclaw/openclaw.json",
        dict(
            gateway=dict(
                port=port,
                mode="local",
                bind="loopback",
                auth=dict(mode="token", token=secrets.token_hex(32)),
                controlUi=dict(enabled=False),
            ),
            agents=dict(
                defaults=dict(
                    model=dict(primary="eflocal/" + model),
                    workspace=str(work),
                    skipBootstrap=True,
                )
            ),
            models=dict(providers=dict(eflocal=provider)),
            tools=dict(
                toolSearch=False, allow=["edgeforager_preview", "edgeforager_status"]
            ),
            plugins=dict(
                allow=["edgeforager"],
                **({} if archive else {"load": {"paths": [str(ext)]}}),
                entries=dict(
                    edgeforager=dict(
                        enabled=True,
                        config=dict(
                            binary=str(binary), profile=str(profile), sessionKey=sk
                        ),
                    )
                ),
            ),
        ),
    )
    p = sp.Popen(
        ["openclaw", "gateway", "run", "--port", str(port)],
        env=env,
        cwd=work,
        stdout=(h / "gateway.log").open("w"),
        stderr=sp.STDOUT,
    )

    def rpc(method, **kw):
        out = run(
            "openclaw",
            "gateway",
            "call",
            method,
            "--params",
            json.dumps(dict(sessionKey=sk, **kw)),
            "--json",
            "--timeout",
            "45000",
        )
        return json.loads(out[out.index("{") :])

    def send(msg):
        print(
            rpc("chat.send", message=msg, idempotencyKey=str(uuid.uuid4())), flush=True
        )

    def history():
        time.sleep(2)
        try:
            v = rpc("chat.history")
        except sp.CalledProcessError:
            return []
        put(h / "history.json", v)
        return v["messages"]

    def complete():
        hist = history()
        if (
            hist
            and hist[-1].get("role") == "assistant"
            and hist[-1].get("stopReason") != "toolUse"
        ):
            print(
                [
                    v["text"][:470]
                    for v in hist[-1]["content"]
                    if isinstance(v, dict) and v.get("type") == "text"
                ],
                flush=True,
            )
            return True

    try:
        wait(
            lambda: (
                p.poll() != None
                or "http server listening" in (h / "gateway.log").read_text()
            ),
            40,
        )
        if p.poll() != None:
            raise RuntimeError("gateway exited")
        send(prompt)
        wait(complete, 125)
        c = code()
        assert c
        assert not (profile / "mandates.json").exists()
        send("/ef once " + c)
        wait(lambda: "Gap -1 percentage" in str(history()), 20)
        send("/ef start " + c)
        cross()
        time.sleep(55)
        wait(lambda: "Gap -2.3" in str(history()), 40)
        check()
        send(follow)
        time.sleep(2)
        wait(complete, 100)
        send("/ef pause")
        time.sleep(3)
        complete()
        assert not get(profile / "mandates.json")[-1]["enabled"]
        verify()
    finally:
        p.terminate()
        p.wait(timeout=30)
        (h / "oc/.openclaw/openclaw.json").unlink(missing_ok=True)


try:
    {"pi": pi, "oc": oc}[kind]()
finally:
    for proc in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if proc.read_bytes().startswith(os.fsencode(binary) + b"\x00watch\x00"):
                os.kill(int(proc.parent.name), signal.SIGTERM)
        except OSError:
            pass
    if not os.getenv("EF_KEEP_TEST_HOME"):
        shutil.rmtree(h, ignore_errors=True)
