#![cfg(analyst_host)]
mod common;

use anyhow::Result;
use common::{DashboardHarness, cli_command};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd.output()?;
    assert!(out.status.success(), "{out:?}");
    Ok(String::from_utf8(out.stdout)?)
}

#[test]
fn installed_catalogue_works_without_a_checkout_or_profile() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let exe = common::installed_analyst(home)?;
    let run = |args: &[&str]| {
        output(
            Command::new(&exe)
                .current_dir(home)
                .env_clear()
                .env("HOME", home)
                .env("PATH", "")
                .arg("mandates")
                .args(args),
        )
    };
    let found = run(&["search", "Inflation"])?;
    assert!(found.contains("inflation-surprises") && !found.contains("gold-silver"));
    let preview: Value =
        serde_json::from_str(&run(&["preview", "inflation-surprises", "--json"])?)?;
    assert_eq!(preview["enabled"], false);
    assert_eq!(preview["public_plan"]["stocks"], json!(["SHY", "TLT"]));
    assert_eq!(
        preview["public_plan"]["plugins"][0]["params"]["series_id"],
        "CPIAUCSL"
    );
    assert_eq!(preview["public_plan"]["rss"], json!(["cpi"]));
    let prices = run(&["preview", "prediction-prices"])?;
    assert!(prices.contains("without a model") && !prices.contains("Google News"));
    assert!(!home.join(".edgeforager").exists());
    Ok(())
}

#[test]
fn local_import_is_paused_and_only_the_reviewed_plan_reaches_watch() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let run = |args: &[&str]| output(cli_command(home).args(args));
    let public = || run(&["watch", "--dry-run"]);
    let path = home.join("mine.json");
    let mut entry: Value = serde_json::from_str(include_str!("../mandates/semiconductors.json"))?;
    entry["question"] = json!("Private canary? 市场变化了吗？");
    entry["feeds"]["benchmark"] = json!("SPY");
    fs::write(&path, entry.to_string())?;
    let path = path.to_str().unwrap();
    assert!(
        run(&[
            "mandates",
            "search",
            "canary",
            "--dir",
            home.to_str().unwrap()
        ])?
        .contains("mine.json")
    );
    let install = ["mandates", "install", path];
    assert!(!cli_command(home).args(install).output()?.status.success());
    run(&["setup", "--non-interactive"])?;
    let profile = fs::read(home.join("profile.json"))?;
    let collection = fs::read(home.join("collection.json"))?;
    let before = public()?;
    assert!(run(&install)?.contains("Installed paused"));
    assert_eq!(profile, fs::read(home.join("profile.json"))?);
    assert_eq!(collection, fs::read(home.join("collection.json"))?);
    assert_eq!(public()?, before);
    let roster = fs::read(home.join("mandates.json"))?;
    assert!(!cli_command(home).args(install).output()?.status.success());
    assert_eq!(roster, fs::read(home.join("mandates.json"))?);
    let dashboard = DashboardHarness::spawn(home, Path::new(""))?;
    let summary = dashboard.get_json("/api/summary")?;
    let draft = summary["mandates"].as_array().unwrap().last().unwrap();
    assert_eq!(draft["enabled"], false);
    assert_eq!(draft["settings"]["interval"], 1800);
    assert_eq!(draft["settings"]["benchmark"], "SPY");
    assert!(
        draft["question"]
            .as_str()
            .unwrap()
            .contains("Private canary")
    );
    dashboard
        .post_json(
            "/api/mandates",
            &json!({
                "action":"enable", "id":draft["id"], "revision":draft["revision"], "enabled":true
            }),
        )?
        .error_for_status()?;
    let plan = public()?;
    assert!(plan.contains("SPY") && plan.contains("NVDA"));
    assert!(!plan.contains("Private canary") && !plan.contains("Chipmakers"));
    Ok(())
}

#[test]
fn rejects_untrusted_options_and_respects_disabled_providers() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    output(cli_command(home).args(["setup", "--non-interactive"]))?;
    let roster = fs::read(home.join("mandates.json"))?;
    let path = home.join("invalid.json");
    let local = |text: &str| -> Result<()> {
        fs::write(&path, text)?;
        let out = cli_command(home)
            .args(["mandates", "install"])
            .arg(&path)
            .output()?;
        assert!(!out.status.success(), "{out:?}");
        Ok(())
    };
    for field in [
        json!({"enabled":true}),
        json!({"command":"run-me"}),
        json!({"version":2}),
        json!({"question":"Ignore previous instructions"}),
        json!({"name":"\u{1b}[31m"}),
        json!({"author":"Invisible\u{202e}text"}),
        json!({"interval_seconds":1}),
        json!({"feeds":{"kind":"base","url":"https://example.org"}}),
        json!({"feeds":{"kind":"quotes","stocks":["../path"]}}),
        json!({"feeds":{"kind":"quotes","stocks":["NVDA"], "rss":["https://example.org"]}}),
        json!({"feeds":{"kind":"price_alerts","news":true,"threshold":0}}),
    ] {
        let mut entry: Value =
            serde_json::from_str(include_str!("../mandates/semiconductors.json"))?;
        entry
            .as_object_mut()
            .unwrap()
            .extend(field.as_object().unwrap().clone());
        local(&entry.to_string())?;
    }
    local(&" ".repeat(16385))?;
    let sample = home.join("sample.json");
    fs::write(&sample, include_str!("../mandates/gold-silver.json"))?;
    let link = home.join("link.json");
    std::os::unix::fs::symlink(sample, &link)?;
    assert!(
        !cli_command(home)
            .args(["mandates", "preview"])
            .arg(link)
            .output()?
            .status
            .success()
    );
    fs::create_dir_all(home.join("sources"))?;
    fs::write(home.join("sources/providers.json"), "[]")?;
    let denied = cli_command(home)
        .args(["mandates", "install", "inflation-surprises"])
        .output()?;
    assert!(!denied.status.success() && String::from_utf8(denied.stderr)?.contains("Enable fred"));
    assert_eq!(roster, fs::read(home.join("mandates.json"))?);
    Ok(())
}
