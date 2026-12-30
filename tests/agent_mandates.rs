#![cfg(analyst_host)]
use anyhow::Result;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn scoped_previews_are_paused_single_use_and_bound_to_the_approved_plan() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let cli = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_edgeforager"));
        c.env_clear()
            .env("HOME", root)
            .env("EDGEFORAGER_HOME", root.join("profile"))
            .current_dir(root);
        c
    };
    let setup = || cli().args(["setup", "--agent-only"]).output();
    assert!(setup()?.status.success());
    assert!(!setup()?.status.success());
    let send = |scope: &str, cmd: Value, ok: bool| -> Result<Value> {
        let mut c = cli()
            .args(["mandates", "agent"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        c.stdin
            .take()
            .unwrap()
            .write_all(json!({"scope":scope,"command":cmd}).to_string().as_bytes())?;
        let out = c.wait_with_output()?;
        assert_eq!(out.status.success(), ok, "{out:?}");
        if ok {
            Ok(serde_json::from_slice(&out.stdout)?)
        } else {
            Ok(Value::Null)
        }
    };
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let mut request = json!({"action":"preview","draft":{
        "name":"Private watch","question":"How did NVDA compare?","method":"Check the gap.",
        "invalidation":"Skip stale comparisons.","interval_seconds":900,"trails_bps":200,
        "feeds":{"kind":"quotes","stocks":["NVDA"],"benchmark":"QQQ"}
    }});
    let file = root.join("profile/mandates.json");
    let preview = send(&a, request.clone(), true)?;
    assert!(!file.exists());
    let save = json!({"action":"save","code":preview["code"]});
    send(&b, save.clone(), false)?;
    send(&a, json!({"action":"start","code":"wrong"}), false)?;
    let mut altered = save.clone();
    altered["interval_seconds"] = json!(100);
    send(&a, altered, false)?;
    assert_eq!(send(&a, save.clone(), true)?["state"], "paused");
    send(&a, save, false)?;
    let stored: Value = serde_json::from_slice(&fs::read(&file)?)?;
    assert_eq!(stored[0]["enabled"], false);
    assert_eq!(stored[0]["settings"]["interval"], 900);
    assert_eq!(stored[0]["agent"]["trails_bps"], 200);
    assert_eq!(stored[0]["settings"]["stocks"], json!(["NVDA"]));
    for scope in [&a, &b] {
        assert!(send(scope, json!({"action":"next"}), true)?["event"].is_null());
        assert_eq!(
            send(scope, json!({"action":"status"}), true)?["state"],
            "inactive"
        );
    }
    request["draft"]["feeds"]["provider"] = json!("invented");
    send(&a, request.clone(), false)?;
    request["draft"]["feeds"] = json!({"kind":"price_alerts","news":false});
    send(&a, request.clone(), false)?;
    request["draft"]
        .as_object_mut()
        .unwrap()
        .remove("trails_bps");
    request["draft"]["interval_seconds"] = json!(599);
    send(&a, request.clone(), false)?;
    request["draft"]["interval_seconds"] = json!(600);
    assert_eq!(send(&a, request, true)?["draft"]["interval_seconds"], 600);
    Ok(())
}

#[test]
fn export_is_self_contained_and_never_overwrites_local_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("adapters");
    let export = || {
        Command::new(env!("CARGO_BIN_EXE_edgeforager"))
            .env_clear()
            .env("HOME", tmp.path())
            .current_dir(tmp.path())
            .args(["mandates", "export-agent"])
            .arg(&dir)
            .output()
    };
    assert!(export()?.status.success());
    assert_eq!(
        fs::read_to_string(dir.join("desk.mjs"))?,
        include_str!("../integrations/agents/desk.mjs")
    );
    for path in [
        "index.mjs",
        "pi.mjs",
        "package.json",
        "openclaw.plugin.json",
    ] {
        assert!(dir.join(path).is_file());
    }
    fs::write(dir.join("pi.mjs"), "custom extension")?;
    assert!(!export()?.status.success());
    assert_eq!(fs::read_to_string(dir.join("pi.mjs"))?, "custom extension");
    Ok(())
}
