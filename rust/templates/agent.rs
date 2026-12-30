//! Local agent control. The host, never the model, supplies the conversation
//! identity. Only the ordinary public Plan can cross the collector boundary.
use super::{Feeds, Template};
use crate::{
    control, digest,
    mandates::{self, Mandate},
    now,
    plan::Plan,
    read_json, save_json, state,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{fs, io::Read, path::PathBuf};

/// Export from the same build as the CLI. Never follow or replace an existing
/// extension directory. The operator decides which client should load it.
pub(super) fn export(directory: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .mode(0o700)
        .create(directory)
        .context("Choose a new directory inside an existing private folder")?;
    macro_rules! write_client {
        ($($name:literal),*) => {$(fs::write(directory.join($name),include_bytes!(concat!("../../integrations/agents/",$name)))?;)*}
    }
    write_client!(
        "package.json",
        "openclaw.plugin.json",
        "index.mjs",
        "pi.mjs",
        "desk.mjs"
    );
    println!(
        "Exported the OpenClaw and Pi adapters to {}. No clients were changed.",
        directory.display()
    );
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub(crate) scope: String,
    pub(crate) trails_bps: Option<i64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    name: String,
    question: String,
    method: String,
    invalidation: String,
    interval_seconds: u64,
    feeds: Feeds,
    trails_bps: Option<i64>,
}
impl Draft {
    fn validate(self) -> Result<(Template, Option<i64>, Vec<String>)> {
        let t = Template {
            version: 1,
            name: self.name,
            author: "Local researcher".into(),
            license: "Private".into(),
            question: self.question,
            method: self.method,
            invalidation: self.invalidation,
            example_output: "No observations yet.".into(),
            interval_seconds: self.interval_seconds,
            feeds: self.feeds,
        };
        let settings = t.settings()?;
        crate::sources::scheduled::check_access(&settings.plugins)?;
        let mut notes = t.disclosures();
        ensure!(
            !matches!(t.feeds, Feeds::Base {}),
            "Base mandates require dashboard setup."
        );
        if let Some(bps) = self.trails_bps {
            ensure!(
                (1..=10000).contains(&bps),
                "Choose a threshold of 1 to 10000 basis points."
            );
            ensure!(
                matches!(&t.feeds,Feeds::Quotes{market_insights:false,stocks,commodities,benchmark:Some(b),rss,fred} if stocks.len()==1 && stocks[0]!=b.symbol() && commodities.is_empty() && rss.is_empty() && fred.is_empty()),
                "Choose one stock and a distinct benchmark without other feeds."
            );
            notes.pop();
            notes.push(format!("Fixed rule, no model. Alert on entry at or below a gap of -{bps} basis points from the previous close. Rearm after recovery."));
        }
        Ok((t, self.trails_bps, notes))
    }
}

pub(crate) fn compare(plan: &Plan, b: &V, threshold: i64, clock: i64) -> Result<V> {
    let Some(open) = crate::scan::prices::us_session(clock) else {
        return Ok(json!({"status":"Waiting for market"}));
    };
    let sym = plan.stocks.first().context("Missing stock")?;
    let index = plan.benchmark.symbol();
    let stock = b["instruments"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["symbol"] == *sym))
        .context("Missing stock quote")?;
    let bench = &b["supplement"]["tech-index"]["data"];
    let read = |q: &V, s: &str| -> Option<(i64, i64)> {
        let ts = q["observed_ts"].as_i64()?;
        let price = q["price"].as_f64()?;
        let prev = q["prev_close"].as_f64()?;
        if q["symbol"] != s
            || q["currency"] != "USD"
            || q["us_equity_session"] != true
            || !(open.max(clock - 300)..=clock).contains(&ts)
            || price <= 0.
            || prev <= 0.
        {
            return None;
        }
        // Yahoo quote records carry percentage changes rounded to 0.001 pp.
        let change = q["change_pct"].as_f64()?;
        if !(-100.0..=1000000.0).contains(&change)
            || ((price - prev) * 100. / prev - change).abs() > 0.01
        {
            return None;
        }
        Some(((change * 1000.).round() as i64, ts))
    };
    let (Some((a, ta)), Some((z, tz))) = (read(stock, sym), read(bench, index)) else {
        return Ok(json!({"status":"Stale prices"}));
    };
    if ta.abs_diff(tz) > 120 {
        return Ok(json!({"status":"Stale prices"}));
    }
    let gap = a.checked_sub(z).context("Invalid percentage change")?;
    Ok(
        json!({"comparison":{"stock":sym,"benchmark":index,"stock_pct":a as f64/1000.,"benchmark_pct":z as f64/1000.,"gap_pp":gap as f64/1000.,"stock_time":ta,"benchmark_time":tz,"trails_bps":threshold,"hit":gap<= -10*threshold}}),
    )
}

fn dir(scope: &str) -> PathBuf {
    state().join("agent-inbox").join(digest(scope))
}
fn lock(scope: &str) -> Result<fs::File> {
    fs::create_dir_all(dir(scope))?;
    let f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir(scope).join("lock"))?;
    f.lock()?;
    Ok(f)
}
fn load(path: &std::path::Path) -> Result<V> {
    if path.try_exists()? {
        read_json(path)
    } else {
        Ok(json!({}))
    }
}

pub(crate) fn record(m: &Mandate, row: &V, bundle: Option<&V>) -> Result<()> {
    let Some(binding) = &m.agent else {
        return Ok(());
    };
    let scope = &binding.scope;
    let _guard = lock(scope)?;
    if !control::enabled()? || mandates::current(&m.id, &m.revision())?.is_none() {
        return Ok(());
    }
    let path = dir(scope).join("inbox.json");
    let mut db = load(&path)?;
    if db["revision"] != m.revision() {
        db = json!({"revision":m.revision()})
    }
    update(&mut db, row, bundle);
    save_json(path, &db)
}

fn update(db: &mut V, row: &V, bundle: Option<&V>) {
    db["checked_at"] = json!(now());
    db["status"] = if row["error"].is_string() || row["invalid_output"] == true {
        json!("Check failed")
    } else {
        row["status"].as_str().unwrap_or("Completed").into()
    };
    if db["status"] == "Completed"
        && let Some(b) = bundle
    {
        let c = &row["comparison"];
        let message = if c.is_object() {
            let hit = c["hit"] == true;
            let session = c["stock_time"]
                .as_i64()
                .and_then(crate::scan::prices::us_session);
            let fire = hit && (db["inside"] != true || db["session"] != json!(session));
            db["session"] = json!(session);
            db["inside"] = json!(hit);
            db["latest"] = c.clone();
            fire.then(||format!("{} {}% vs {} {}% since the previous close. Gap {} percentage points. Yahoo Finance, {} and {} UTC.",
                c["stock"].as_str().unwrap_or_default(),c["stock_pct"],c["benchmark"].as_str().unwrap_or_default(),c["benchmark_pct"],c["gap_pp"],
                stamp(&c["stock_time"]),stamp(&c["benchmark_time"])))
        } else if let Some(n) = row["event_moves"]["qualified"].as_u64().filter(|n| *n > 0) {
            Some(format!(
                "{n} prediction market moves passed the price and depth checks. Open Findings for the contracts."
            ))
        } else if row["attention"]["alert"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        {
            Some("Market Insights flagged a change. Open Findings for the evidence.".to_owned())
        } else if row["verdict"] == "REVIEW" && row["card_id"].is_string() {
            Some(
                "The analyst marked a finding for review. Open Findings for the evidence."
                    .to_owned(),
            )
        } else {
            None
        };
        if let Some(message) = message {
            let key = digest(format!("{}:{}", db["revision"], b["snapshot_id"]));
            if db["last"]["id"] != key {
                let event = json!({"id":key,"message":message,"time":now(),"comparison":c,"card_id":row["card_id"],"snapshot":b["snapshot_id"]});
                db["last"] = event.clone();
                if !db["pending"].is_array() {
                    db["pending"] = json!([])
                }
                let pending = db["pending"].as_array_mut().unwrap();
                pending.push(event);
                if pending.len() > 32 {
                    pending.remove(0);
                    db["overflow"] = json!(true)
                }
            }
        }
    }
}
fn stamp(t: &V) -> String {
    chrono::DateTime::from_timestamp(t.as_i64().unwrap_or_default(), 0)
        .map(|x| x.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Preview { draft: Draft },
    Review,
    Save { code: String },
    Start { code: String },
    Once { code: String },
    Status,
    Pause,
    Next,
    Ack { id: String },
}
fn active(scope: &str) -> Result<Option<Mandate>> {
    Ok(mandates::load()?
        .into_iter()
        .rev()
        .find(|m| m.agent.as_ref().is_some_and(|a| a.scope == scope) && m.enabled))
}
fn enable(m: &V, enabled: bool) -> Result<V> {
    mandates::save(
        &json!({"action":"enable","id":m["id"],"revision":m["revision"],"enabled":enabled}),
    )
}
fn request(scope: &str, cmd: Command) -> Result<V> {
    ensure!(
        scope.len() == 64 && scope.bytes().all(|x| x.is_ascii_hexdigit()),
        "Expected a host session digest."
    );
    if matches!(cmd, Command::Next) && !dir(scope).join("inbox.json").try_exists()? {
        return Ok(json!({"event":null}));
    }
    let _guard = lock(scope)?;
    let preview = dir(scope).join("preview.json");
    let inbox = dir(scope).join("inbox.json");
    match cmd {
        Command::Review => {
            let p = load(&preview)?;
            ensure!(
                p["expires"].as_i64().unwrap_or(0) > now(),
                "No current preview."
            );
            Ok(p)
        }
        Command::Preview { draft } => {
            let obj = json!(draft);
            let (t, _, notes) = draft.validate()?;
            let code = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
            let item = json!({"code":code,"draft":obj,"notes":notes,"expires":now()+600,"state":"preview","public_plan":t.settings()?.plan("",true)?});
            save_json(preview, &item)?;
            Ok(item)
        }
        Command::Save { ref code } | Command::Start { ref code } | Command::Once { ref code } => {
            let p = load(&preview)?;
            ensure!(
                p["code"] == *code && p["expires"].as_i64().unwrap_or(0) > now(),
                "Review a fresh preview in this conversation."
            );
            let (t, bps, notes) =
                serde_json::from_value::<Draft>(p["draft"].clone())?.validate()?;
            let s = t.settings()?;
            let plan = s.plan("", true)?;
            ensure!(
                p["public_plan"] == json!(plan) && p["notes"] == json!(notes),
                "Plan changed. Preview again."
            );
            if matches!(cmd, Command::Once { .. }) {
                let threshold =
                    bps.context("One-off comparisons require a stock, benchmark and threshold.")?;
                ensure!(
                    control::enabled()?,
                    "Research is paused or outside working hours."
                );
                let b = crate::collection::live(&plan, false)?;
                return compare(&plan, &b, threshold, now());
            }
            let start = matches!(cmd, Command::Start { .. });
            let status = control::status()?;
            ensure!(
                crate::profile()?["notifications"]["mode"] == "local",
                "Use a dedicated local-only profile. Configure it with setup --agent-only in a new EDGEFORAGER_HOME."
            );
            let launch = start && status["watching"] != true && status["scheduled"] != true;
            if start {
                ensure!(
                    status["mode"] == "enabled",
                    "Research is paused or stopped. Resume it locally first."
                );
                ensure!(
                    active(scope)?.is_none(),
                    "Pause the existing conversation watch first."
                );
                ensure!(
                    !launch || !mandates::load()?.iter().any(|m| m.enabled),
                    "Start the shared watcher locally first. Other mandates are enabled."
                );
            }
            fs::remove_file(preview)?;
            let saved = mandates::install_bound(
                &t.name,
                &t.instructions(),
                s,
                Some(Binding {
                    scope: scope.into(),
                    trails_bps: bps,
                }),
            )?;
            if !start {
                return Ok(json!({"state":"paused","name":t.name}));
            }
            save_json(inbox, &json!({}))?;
            let running = enable(&saved, true)?;
            if launch
                && let Err(e) = control::change(&json!({"action":"start","previous":"enabled"}))
            {
                enable(&running, false)?;
                bail!("Saved paused. {e}");
            }
            Ok(
                json!({"state":"enabled","name":t.name,"interval_seconds":t.interval_seconds,"watcher":control::status()?}),
            )
        }
        Command::Pause => {
            let m = active(scope)?.context("No active conversation watch.")?;
            enable(&m.view(), false)?;
            save_json(inbox, &json!({}))?;
            Ok(json!({"state":"paused","name":m.name}))
        }
        Command::Status | Command::Next | Command::Ack { .. } => {
            let Some(m) = active(scope)? else {
                return Ok(json!({"state":"inactive"}));
            };
            let mut d = load(&inbox)?;
            if d["revision"] != m.revision() {
                d = json!({})
            }
            match cmd {
                Command::Status => Ok(
                    json!({"state":"enabled","name":m.name,"interval_seconds":m.settings.interval,"watcher":control::status()?,"last_check":d["checked_at"],"result":d["status"],"latest":d["latest"],"last_alert":d["last"],"overflow":d["overflow"]}),
                ),
                Command::Next => {
                    Ok(json!({"event":if control::enabled()?{&d["pending"][0]}else{&V::Null}}))
                }
                Command::Ack { id } => {
                    ensure!(d["pending"][0]["id"] == id, "Stale acknowledgement.");
                    d["pending"].as_array_mut().unwrap().remove(0);
                    save_json(inbox, &d)?;
                    Ok(json!({"received":true}))
                }
                _ => unreachable!(),
            }
        }
    }
}
pub(super) fn run() -> Result<()> {
    let mut raw = String::new();
    std::io::stdin().take(32769).read_to_string(&mut raw)?;
    ensure!(raw.len() <= 32768, "Request too large.");
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        scope: String,
        command: Command,
    }
    let input: Request = serde_json::from_str(&raw)?;
    let response = request(&input.scope, input.command)?;
    println!("{response}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(stock: &str, bps: i64) -> Result<Plan> {
        let d: Draft = serde_json::from_value(json!({
            "name":"Comparison","question":"Private question","method":"Check the gap.",
            "invalidation":"Do not use stale observations.","interval_seconds":900,
            "feeds":{"kind":"quotes","stocks":[stock],"benchmark":"QQQ"},"trails_bps":bps
        }))?;
        d.validate()?.0.settings()?.plan("", true)
    }
    #[test]
    fn private_rule_never_enters_public_plan() -> Result<()> {
        let public = serde_json::to_string(&plan("NVDA", 200)?)?;
        for private in [
            "Private question",
            "trails_bps",
            "scope",
            "invalidation",
            "Comparison",
        ] {
            assert!(!public.contains(private));
        }
        for bps in [0, -1, 10001] {
            assert!(plan("NVDA", bps).is_err());
        }
        assert!(plan("QQQ", 200).is_err());
        Ok(())
    }

    #[test]
    fn relative_threshold_has_an_inclusive_boundary_and_requires_aligned_quotes() -> Result<()> {
        // During a US session. Use a fixed clock so weekends work in CI.
        let t = 1798660200i64;
        let p = plan("NVDA", 200)?;
        let q = |symbol: &str, change: f64| {
            json!({"symbol":symbol,"currency":"USD","observed_ts":t,
            "price":100.+change,"prev_close":100.,"us_equity_session":true,"change_pct":change})
        };
        let snapshot = |change: f64| {
            json!({"instruments":[q("NVDA",change)],
            "supplement":{"tech-index":{"data":q("QQQ",-0.8)}}})
        };
        for (change, hit) in [(-2.799, false), (-2.8, true), (-3.1, true), (1.5, false)] {
            assert_eq!(
                compare(&p, &snapshot(change), 200, t)?["comparison"]["hit"],
                hit
            );
        }
        let b = snapshot(-3.1);
        assert_eq!(compare(&p, &b, 200, t)?["comparison"]["gap_pp"], -2.3);
        for (field, value) in [
            ("observed_ts", json!(t + 1)),
            ("observed_ts", json!(t - 121)),
            ("currency", json!("EUR")),
            ("symbol", json!("SPY")),
            ("prev_close", V::Null),
            ("us_equity_session", json!(false)),
            ("price", json!(12.0)),
        ] {
            let mut bad = b.clone();
            bad["supplement"]["tech-index"]["data"][field] = value;
            assert!(compare(&p, &bad, 200, t)?["comparison"].is_null());
        }
        assert_eq!(compare(&p, &b, 200, t + 301)?["status"], "Stale prices");
        assert_eq!(
            compare(&p, &b, 200, t + 14400)?["status"],
            "Waiting for market"
        );
        Ok(())
    }
}

#[cfg(test)]
mod inbox_tests {
    use super::*;
    #[test]
    fn a_bad_reading_never_rearms_a_watch() {
        let mut d = json!({"revision":"v1"});
        let mut tick = |hit: bool, status: &str, id: i64| {
            let mut row = json!({"comparison":{"stock_time":1798660200,"hit":hit}});
            if !status.is_empty() {
                row["status"] = json!(status);
            }
            update(&mut d, &row, Some(&json!({"snapshot_id":id})));
            d["pending"].as_array().map_or(0, Vec::len)
        };
        assert_eq!(tick(false, "", 1), 0);
        assert_eq!(tick(true, "", 2), 1);
        assert_eq!(tick(false, "Stale prices", 3), 1);
        assert_eq!(tick(true, "", 4), 1);
        assert_eq!(tick(false, "", 5), 1);
        assert_eq!(tick(true, "", 6), 2);
        assert_eq!(tick(true, "", 6), 2);
    }
}
