//! A watch owns its collection schedule. Dashboards read one rolling snapshot
//! and run the same verification and grouping code used by the offline demo.
use crate::{digest, mandates::Mandate, now, plan::Plan, read_json, save_json, state};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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

fn path(m: &Mandate) -> std::path::PathBuf {
    state()
        .join("market-insights")
        .join(format!("{}.json", digest(&m.id)))
}

pub fn save(m: &Mandate, bundle: &Value) -> Result<Value> {
    let snapshot = &bundle["snapshot"];
    let count = crate::rows(&snapshot["rows"]).len();
    let requested = crate::rows(&snapshot["universe"]).len();
    save_json(
        path(m),
        &json!({"revision":m.revision(),"snapshot":snapshot}),
    )?;
    Ok(json!({"market_insights":{"received":count,"requested":requested}}))
}

// Do not initialize a profile, load credentials or take a write lock when
// opening the demo. The saved roster is replaced atomically by the dashboard.
fn enabled(key: Option<&str>) -> Option<Mandate> {
    std::env::var_os("HOME")?;
    let list: Vec<Mandate> = crate::read_input_json(crate::home().join("mandates.json")).ok()?;
    list.into_iter().find(|m| {
        m.enabled && m.settings.market_insights() && key.is_none_or(|k| digest(&m.id) == k)
    })
}

fn latest(m: &Mandate) -> Value {
    if !crate::control::enabled().unwrap_or(false) {
        return json!({"status":"paused"});
    }
    let Ok(mut saved) = read_json(path(m)) else {
        return json!({"status":"waiting"});
    };
    if saved["revision"] != m.revision()
        || !saved["snapshot"]["end"]
            .as_i64()
            .is_some_and(|end| end > now() / 300 - 288 && end <= now() / 300)
    {
        return json!({"status":"waiting"});
    }
    let mut snapshot = saved["snapshot"].take();
    snapshot["intervalSeconds"] = json!(m.settings.interval);
    snapshot
}

// Only the availability bit crosses into simulated mode. Recheck the mandate
// on each snapshot request, including when a tab outlives a pause or deletion.
pub fn response(key: Option<&str>, available: bool) -> Result<Vec<u8>> {
    let watch = enabled(key);
    let data = if available {
        json!(watch.is_some())
    } else if let Some(m) = watch {
        latest(&m)
    } else {
        json!({"status":"disabled"})
    };
    Ok(serde_json::to_vec(&data)?)
}
