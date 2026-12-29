//! A watch owns its collection schedule. Dashboards read one rolling snapshot
//! and run the same verification and grouping code used by the offline demo.
use crate::{digest, mandates::Mandate, now, plan::Plan, read_json, snapshots, state};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Deserialize, Serialize)]
struct Bar {
    t: i64,
    p: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<u64>,
}

pub fn capture(plan: &Plan, data: &Value, id: &str) -> Result<Value> {
    let timestamp = data["collected_ts"].as_i64().context("Missing scan time")?;
    ensure!(
        (now() - 300..=now() + 5).contains(&timestamp),
        "Stale market capture"
    );
    let end = timestamp.min(now()) / 300;
    let universe: Vec<_> = plan.commodities.iter().chain(&plan.stocks).collect();
    let mut rows = Vec::new();
    for symbol in &universe {
        let Some(series) = crate::rows(&data["instruments"])
            .iter()
            .find(|v| v["symbol"] == symbol.as_str())
        else {
            continue;
        };
        let mut bars: Vec<Bar> = serde_json::from_value(series["bars"].clone())?;
        bars.retain(|b| b.t > end - 288 && b.t <= end && b.p > 0.);
        ensure!(
            bars.windows(2).all(|w| w[0].t < w[1].t),
            "Invalid market bar order"
        );
        if bars.is_empty() {
            continue;
        }
        let ticker = symbol
            .strip_suffix("-USD")
            .or_else(|| symbol.strip_suffix("=F"))
            .unwrap_or(symbol);
        rows.push(json!({"id":ticker,"bars":bars}));
    }
    ensure!(!rows.is_empty(), "No instruments returned");
    Ok(json!({
        "snapshot_id":format!("markets-{timestamp}-{id}"),
        "first_seen_utc":chrono::Utc::now().to_rfc3339(),
        "request_capture":data["request_capture"],
        "feed_errors":data["errors"],
        "snapshot":{"version":"market-alerts-v1","universe":universe,"rows":rows,"end":end,"status":"complete"}
    }))
}

fn legacy_path(m: &Mandate) -> std::path::PathBuf {
    state()
        .join("market-insights")
        .join(format!("{}.json", digest(&m.id)))
}

pub(crate) fn telegram_enabled(n: &Value) -> bool {
    n["market_insights"]
        .as_bool()
        .unwrap_or_else(|| std::env::var("EDGEFORAGER_MARKET_TELEGRAM").as_deref() == Ok("1"))
}

fn legacy(m: &Mandate) -> Option<Value> {
    let mut old = read_json(legacy_path(m)).ok()?;
    (old["revision"] == m.revision()).then(|| old["snapshot"].take())
}

pub(crate) struct Shared {
    previous: HashMap<String, Arc<Value>>,
}

impl Shared {
    // One commit per successful public capture, regardless of watch count.
    pub fn save(due: &[Option<Mandate>], snapshot: &Value, notify: bool) -> Result<Self> {
        let mut cache = snapshots::Batch::default();
        let mut previous = HashMap::new();
        let mut active = vec![];
        let notify = notify && telegram_enabled(&crate::profile()?["notifications"]);
        for m in due.iter().flatten() {
            if crate::mandates::current(&m.id, &m.revision())?.is_none() {
                continue;
            }
            if notify && let Some(old) = cache.load(m)?.or_else(|| legacy(m).map(Arc::new)) {
                previous.insert(m.id.clone(), old);
            }
            active.push(m);
        }
        snapshots::publish(&active, snapshot)?;
        for m in active {
            let _ = std::fs::remove_file(legacy_path(m));
        }
        Ok(Self { previous })
    }

    pub fn report(&self, m: &Mandate, snapshot: &Value) -> Result<Value> {
        let count = crate::rows(&snapshot["rows"]).len();
        let requested = crate::rows(&snapshot["universe"]).len();
        let mut row = json!({"market_insights":{"received":count,"requested":requested}});
        let max_gap = (m.settings.interval.div_ceil(300) as i64 + 3).min(287);
        if let Some(previous) = self.previous.get(&m.id)
            && let Some(t) = previous["end"].as_i64()
            && (0..=max_gap)
                .contains(&(snapshot["end"].as_i64().context("Missing market time")? - t))
            && let Err(e) = crate::decisions::market::notify(m, previous, snapshot, &mut row)
        {
            eprintln!("Market notification failed: {e}");
            row["status"] = json!("Alert delivery incomplete");
        }
        Ok(row)
    }
}

// Use the same retention and revision projection as the watcher, without
// creating any files or locking the roster. Only a Market Insights primary
// needs its enable flag, question and name from the profile.
fn enabled(key: Option<&str>) -> Option<Mandate> {
    std::env::var_os("HOME")?;
    let path = crate::home().join("collection.json");
    let main: crate::plan::Settings = if path.try_exists().ok()? {
        crate::read_input_json(path).ok()?
    } else {
        crate::plan::Settings::defaults().ok()?
    };
    let profile = if main.market_insights() {
        read_json(crate::home().join("profile.json")).ok()?
    } else {
        Value::Null
    };
    crate::mandates::entries(&profile, main)
        .ok()?
        .into_iter()
        .find(|m| {
            m.enabled && m.settings.market_insights() && key.is_none_or(|k| digest(&m.id) == k)
        })
}

#[derive(Serialize)]
struct View<'a> {
    #[serde(flatten)]
    snapshot: &'a Value,
    #[serde(rename = "intervalSeconds")]
    interval: u64,
}

fn latest(m: &Mandate) -> Result<Vec<u8>> {
    if !crate::control::enabled().unwrap_or(false) {
        return Ok(serde_json::to_vec(&json!({"status":"paused"}))?);
    }
    // Recheck the pointer on every request. Reuse immutable content across
    // browser refreshes, even for watches with different scan intervals.
    static CACHE: LazyLock<Mutex<snapshots::Batch<Value>>> = LazyLock::new(Mutex::default);
    let saved = CACHE.lock().unwrap_or_else(|e| e.into_inner()).load(m)?;
    if let Some(snapshot) = saved.or_else(|| legacy(m).map(Arc::new))
        && snapshot["end"]
            .as_i64()
            .is_some_and(|end| end > now() / 300 - 288 && end <= now() / 300)
    {
        return Ok(serde_json::to_vec(&View {
            snapshot: &snapshot,
            interval: m.settings.interval,
        })?);
    }
    Ok(serde_json::to_vec(&json!({"status":"waiting"}))?)
}

// Only the availability bit crosses into simulated mode. Recheck the mandate
// on each snapshot request, including when a tab outlives a pause or deletion.
pub fn response(key: Option<&str>, available: bool) -> Result<Vec<u8>> {
    let watch = enabled(key);
    let data = if available {
        json!(watch.is_some())
    } else if let Some(m) = watch {
        return latest(&m);
    } else {
        json!({"status":"disabled"})
    };
    Ok(serde_json::to_vec(&data)?)
}
