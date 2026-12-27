//! Cross-market Point-in-Time replay & adversarial validation engine.
//!
//! Flagship scenario: Energy Supply-Shock Transmission
//!   Unstructured X (`energy_shipping` list) + Commodities (`CL=F` Crude Oil,
//!   `GC=F` Gold risk-off filter) -> Equity Sector Spread (`XLE` long / `JETS` short).
//!
//! Demonstrates and stress-tests:
//! 1. Physical PiT slicing (`slice_b.sqlite3` discovery vs `slice_c.sqlite3` holdout),
//! 2. Engagement-count lookahead protection (`social_metrics` timestamps),
//! 3. Lead-lag reverse-causality detection (rejecting events where CL=F moved before X),
//! 4. Demand-boom vs. supply-shock regime filtering (Gold confirmation),
//! 5. Market-hours execution realism & overnight opening-gap accounting.

use super::{ingest, open, open_readonly, query, slice};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CrossMarketRule {
    pub list_tag: String,
    pub topic_tag: String,
    pub commodity_lead: String,
    pub risk_off_filter: String,
    pub long_leg: String,
    pub short_leg: String,
    pub min_velocity_z: f64,
    pub max_sentiment: f64,
    pub min_commodity_move_pct: f64,
    pub min_risk_off_move_pct: f64,
    pub hold_seconds: i64,
    pub roundtrip_cost_bps: f64,
    pub require_social_leads_market: bool,
}

impl Default for CrossMarketRule {
    fn default() -> Self {
        Self {
            list_tag: "energy_shipping".into(),
            topic_tag: "supply_shock".into(),
            commodity_lead: "futures-energy:CL=F".into(),
            risk_off_filter: "futures-metals:GC=F".into(),
            long_leg: "equities-public:XLE".into(),
            short_leg: "equities-public:JETS".into(),
            min_velocity_z: 2.0,
            max_sentiment: -0.35,
            min_commodity_move_pct: 1.2,
            min_risk_off_move_pct: 0.25,
            hold_seconds: 6 * 3600,
            roundtrip_cost_bps: 18.0,
            require_social_leads_market: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ScenarioEpisode {
    pub name: String,
    pub kind: String,
    pub window_start: i64,
    pub window_end: i64,
    pub eval_ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ScenarioFixture {
    pub name: String,
    pub holdout_cutoff_ts: i64,
    pub rule: CrossMarketRule,
    pub episodes: Vec<ScenarioEpisode>,
}

/// Evaluate a single episode strictly against the supplied PiT SQLite connection.
pub(crate) fn evaluate_episode(
    db: &Connection,
    rule: &CrossMarketRule,
    ep: &ScenarioEpisode,
) -> Result<V> {
    let vel = query::social_velocity(
        db,
        &rule.list_tag,
        Some(&rule.topic_tag),
        ep.eval_ts,
        3600,
        7,
    )?;
    let z = vel["velocity_z"].as_f64().unwrap_or(0.0);
    let sent = vel["avg_sentiment"].as_f64();

    let ll = query::lead_lag(
        db,
        &rule.list_tag,
        &rule.topic_tag,
        &rule.commodity_lead,
        ep.window_start,
        ep.eval_ts,
        rule.min_commodity_move_pct,
        rule.max_sentiment,
    )?;
    let ll_verdict = ll["verdict"].as_str().unwrap_or("NO_EVENT");

    let oil_move = pct_move(db, &rule.commodity_lead, ep.window_start, ep.eval_ts)?;
    let gold_move = pct_move(db, &rule.risk_off_filter, ep.window_start, ep.eval_ts)?;

    let fmt_opt = |v: Option<f64>| {
        v.map(|x| format!("{x:.2}"))
            .unwrap_or_else(|| "missing".into())
    };
    let mut objections = Vec::new();
    if z < rule.min_velocity_z {
        objections.push(format!(
            "Social velocity z={z:.2} below threshold {:.2}",
            rule.min_velocity_z
        ));
    }
    if sent.is_none_or(|s| s > rule.max_sentiment) {
        objections.push(format!(
            "Sentiment {} not negative enough (<= {:.2})",
            fmt_opt(sent),
            rule.max_sentiment
        ));
    }
    if oil_move.is_none_or(|m| m < rule.min_commodity_move_pct) {
        objections.push(format!(
            "Commodity {} move {}% below {:.2}%",
            rule.commodity_lead,
            fmt_opt(oil_move),
            rule.min_commodity_move_pct
        ));
    }
    if gold_move.is_none_or(|m| m < rule.min_risk_off_move_pct) {
        objections.push(format!(
            "Risk-off filter {} move {}% below {:.2}% (possible demand rally)",
            rule.risk_off_filter,
            fmt_opt(gold_move),
            rule.min_risk_off_move_pct
        ));
    }
    if rule.require_social_leads_market && ll_verdict == "REVERSE_CAUSALITY_MARKET_LED" {
        objections.push(
            "Adversarial lead-lag check: commodity moved BEFORE X burst (reverse causality)".into(),
        );
    }

    let triggered = objections.is_empty();

    // Execution realism: enter at the FIRST executable equity observation at or
    // after `eval_ts`, and measure the overnight/pre-open gap vs prior close.
    let prior_long = latest_price_at_or_before(db, &rule.long_leg, ep.window_start)?;
    let prior_short = latest_price_at_or_before(db, &rule.short_leg, ep.window_start)?;
    let entry_long = first_price_at_or_after(db, &rule.long_leg, ep.eval_ts, ep.window_end)?;
    let entry_short = first_price_at_or_after(db, &rule.short_leg, ep.eval_ts, ep.window_end)?;

    let (opening_gap_bps, gross_spread_bps, net_spread_bps, exit_ts) =
        if let (Some((el_ts, el_p)), Some((es_ts, es_p))) = (entry_long, entry_short) {
            let entry_ts = el_ts.max(es_ts);
            let gap_bps = match (prior_long, prior_short) {
                (Some(pl), Some(ps)) if pl > 0.0 && ps > 0.0 => {
                    Some((((el_p - pl) / pl) - ((es_p - ps) / ps)) * 10_000.0)
                }
                _ => None,
            };
            let target_exit = entry_ts + rule.hold_seconds;
            let exit_long =
                first_price_at_or_after(db, &rule.long_leg, target_exit, ep.window_end + 86400)?;
            let exit_short =
                first_price_at_or_after(db, &rule.short_leg, target_exit, ep.window_end + 86400)?;
            if let (Some((xl_ts, xl_p)), Some((xs_ts, xs_p))) = (exit_long, exit_short) {
                let long_ret = (xl_p - el_p) / el_p;
                let short_ret = (xs_p - es_p) / es_p;
                let gross = (long_ret - short_ret) * 10_000.0;
                let slippage = lookup_slippage_bps(db, &rule.long_leg, "buy", 5000.0, entry_ts)?
                    + lookup_slippage_bps(db, &rule.short_leg, "sell", 5000.0, entry_ts)?;
                let cost = rule.roundtrip_cost_bps.max(slippage);
                (
                    gap_bps,
                    Some(gross),
                    Some(gross - cost),
                    Some(xl_ts.max(xs_ts)),
                )
            } else {
                (gap_bps, None, None, None)
            }
        } else {
            (None, None, None, None)
        };

    Ok(json!({
        "episode": ep.name,
        "kind": ep.kind,
        "eval_ts": ep.eval_ts,
        "triggered": triggered,
        "objections": objections,
        "social_velocity_z": vel["velocity_z"],
        "avg_sentiment": vel["avg_sentiment"],
        "lead_lag_verdict": ll_verdict,
        "lead_seconds": ll["lead_seconds"],
        "oil_move_pct": oil_move.map(round2),
        "gold_move_pct": gold_move.map(round2),
        "opening_gap_bps": opening_gap_bps.map(round2),
        "gross_spread_bps": gross_spread_bps.map(round2),
        "net_spread_bps": net_spread_bps.map(round2),
        "exit_ts": exit_ts,
    }))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn latest_price_at_or_before(db: &Connection, inst: &str, ts: i64) -> Result<Option<f64>> {
    Ok(db
        .query_row(
            "SELECT mid FROM observations
             WHERE instrument_id = ?1 AND seen_ts <= ?2 AND mid IS NOT NULL
             ORDER BY event_ts DESC LIMIT 1",
            params![inst, ts],
            |r| r.get(0),
        )
        .optional()?)
}

fn first_price_at_or_after(
    db: &Connection,
    inst: &str,
    from_ts: i64,
    to_ts: i64,
) -> Result<Option<(i64, f64)>> {
    Ok(db
        .query_row(
            "SELECT event_ts, mid FROM observations
             WHERE instrument_id = ?1 AND event_ts >= ?2 AND seen_ts <= ?3 AND mid IS NOT NULL
             ORDER BY event_ts ASC LIMIT 1",
            params![inst, from_ts, to_ts],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

fn pct_move(db: &Connection, inst: &str, start_ts: i64, end_ts: i64) -> Result<Option<f64>> {
    let p0 = latest_price_at_or_before(db, inst, start_ts)?;
    let p1 = latest_price_at_or_before(db, inst, end_ts)?;
    Ok(match (p0, p1) {
        (Some(a), Some(b)) if a > 0.0 => Some(((b - a) / a) * 100.0),
        _ => None,
    })
}

fn lookup_slippage_bps(
    db: &Connection,
    inst: &str,
    side: &str,
    size_usd: f64,
    ts: i64,
) -> Result<f64> {
    let v: Option<f64> = db
        .query_row(
            "SELECT slippage_bps FROM orderbook_buckets
             WHERE instrument_id = ?1 AND side = ?2 AND size_usd >= ?3 AND seen_ts <= ?4
             ORDER BY size_usd ASC, seen_ts DESC LIMIT 1",
            params![inst, side, size_usd, ts],
            |r| r.get(0),
        )
        .optional()?;
    Ok(v.unwrap_or(0.0))
}

/// Build and run the self-contained cross-market Energy Supply-Shock benchmark
/// inside a temporary warehouse, exercising:
/// - Full bitemporal ingestion (commodities + equities + X feed + engagement snapshots),
/// - Physical PiT slicing (`slice_b.sqlite3` discovery vs `slice_c.sqlite3` holdout),
/// - Four realistic episodes:
///   1. Genuine intraday supply shock (discovery: X leads CL=F, Gold confirms, XLE-JETS drifts +)
///   2. Demand-boom false positive (discovery: Oil rallies on GDP, Gold flat -> filtered out)
///   3. Reverse-causality trap (holdout: CL=F jumps BEFORE X narrates it -> killed by lead-lag check)
///   4. Overnight opening-gap trap vs genuine holdout supply shock (holdout: tests execution realism)
pub(crate) fn run_energy_supply_shock(custom_fixture: Option<&Path>) -> Result<V> {
    let tmp = tempfile::tempdir()?;
    let db_path = tmp.path().join("warehouse.sqlite3");
    let mut db = open(&db_path)?;

    let fixture = if let Some(path) = custom_fixture {
        serde_json::from_value::<ScenarioFixture>(crate::read_json(path)?)
            .context("Parsing custom scenario fixture")?
    } else {
        populate_builtin_energy_scenario(&mut db)?
    };

    // Materialize physically truncated PiT slices:
    // - Discovery slice stops strictly at holdout_cutoff_ts
    // - Holdout slice includes full history up to the final episode end
    let slice_b_path = tmp.path().join("slice_b.sqlite3");
    let slice_c_path = tmp.path().join("slice_c.sqlite3");
    let ro = open_readonly(&db_path)?;
    let max_end = fixture
        .episodes
        .iter()
        .map(|e| e.window_end + 86400)
        .max()
        .unwrap_or(fixture.holdout_cutoff_ts + 86400);

    let slice_b_meta =
        slice::materialize_slice(&ro, &slice_b_path, fixture.holdout_cutoff_ts, None, None)?;
    let slice_c_meta = slice::materialize_slice(&ro, &slice_c_path, max_end, None, None)?;

    let db_b = open_readonly(&slice_b_path)?;
    let db_c = open_readonly(&slice_c_path)?;

    let mut discovery_results = Vec::new();
    let mut holdout_results = Vec::new();
    for ep in &fixture.episodes {
        if ep.window_end <= fixture.holdout_cutoff_ts {
            discovery_results.push(evaluate_episode(&db_b, &fixture.rule, ep)?);
        } else {
            holdout_results.push(evaluate_episode(&db_c, &fixture.rule, ep)?);
        }
    }

    let triggered_holdout: Vec<&V> = holdout_results
        .iter()
        .filter(|r| r["triggered"] == true)
        .collect();
    let avg_holdout_net_bps = if triggered_holdout.is_empty() {
        None
    } else {
        let vals: Vec<f64> = triggered_holdout
            .iter()
            .filter_map(|r| r["net_spread_bps"].as_f64())
            .collect();
        if vals.is_empty() {
            None
        } else {
            Some(round2(vals.iter().sum::<f64>() / vals.len() as f64))
        }
    };

    Ok(json!({
        "scenario": fixture.name,
        "holdout_cutoff_ts": fixture.holdout_cutoff_ts,
        "slice_b": slice_b_meta,
        "slice_c": slice_c_meta,
        "discovery": discovery_results,
        "holdout": holdout_results,
        "summary": {
            "discovery_episodes": discovery_results.len(),
            "holdout_episodes": holdout_results.len(),
            "holdout_triggered": triggered_holdout.len(),
            "holdout_avg_net_spread_bps": avg_holdout_net_bps,
        }
    }))
}

fn populate_builtin_energy_scenario(db: &mut Connection) -> Result<ScenarioFixture> {
    // Anchor at 2026-11-01T00:00:00Z
    let t0: i64 = 1_793_491_200;
    let day = 86_400_i64;

    // 1. Seed 14 days of baseline market observations and low-noise X posts.
    let tx = db.transaction()?;
    for (id, ac, venue, sym) in [
        ("futures-energy:CL=F", "commodity", "futures-energy", "CL=F"),
        ("futures-metals:GC=F", "commodity", "futures-metals", "GC=F"),
        ("equities-public:XLE", "equity", "equities-public", "XLE"),
        ("equities-public:JETS", "equity", "equities-public", "JETS"),
    ] {
        tx.execute(
            "INSERT INTO instruments(instrument_id, asset_class, venue, symbol, metadata_json, first_seen_ts)
             VALUES (?1, ?2, ?3, ?4, '{}', ?5)",
            params![id, ac, venue, sym, t0],
        )?;
        // Add baseline executable liquidity buckets ($5k and $25k)
        for side in ["buy", "sell"] {
            tx.execute(
                "INSERT INTO orderbook_buckets(instrument_id, event_ts, seen_ts, side, size_usd, avg_fill, slippage_bps)
                 VALUES (?1, ?2, ?2, ?3, 5000.0, 100.0, 6.0)",
                params![id, t0, side],
            )?;
        }
    }

    let insert_obs = |tx: &rusqlite::Transaction<'_>,
                      inst: &str,
                      ts: i64,
                      mid: f64|
     -> Result<()> {
        tx.execute(
            "INSERT INTO observations(instrument_id, event_ts, seen_ts, snapshot_id, mid, bid, ask, volume_24h, extra_json)
             VALUES (?1, ?2, ?2, 'scenario-seed', ?3, ?4, ?5, 1000000.0, '{}')",
            params![inst, ts, mid, mid * 0.9997, mid * 1.0003],
        )?;
        Ok(())
    };

    // Baseline steady state for days 0..7
    for d in 0..8 {
        let ts = t0 + d * day + 14 * 3600;
        insert_obs(&tx, "futures-energy:CL=F", ts, 70.0)?;
        insert_obs(&tx, "futures-metals:GC=F", ts, 2650.0)?;
        insert_obs(&tx, "equities-public:XLE", ts, 90.0)?;
        insert_obs(&tx, "equities-public:JETS", ts, 22.0)?;
    }

    // Episode 1 (Discovery, Day 8): Genuine intraday supply shock
    // X burst at +14:05, CL=F spikes +2.1% at +14:20, GC=F +0.6% at +14:25,
    // eval at +14:45 -> XLE enters 90.30, JETS enters 21.95 -> 6h later XLE 92.10 (+2.0%), JETS 21.45 (-2.3%)
    let ep1_start = t0 + 8 * day + 14 * 3600;
    let ep1_eval = ep1_start + 2700;
    insert_obs(&tx, "futures-energy:CL=F", ep1_start, 70.0)?;
    insert_obs(&tx, "futures-metals:GC=F", ep1_start, 2650.0)?;
    insert_obs(&tx, "equities-public:XLE", ep1_start, 90.0)?;
    insert_obs(&tx, "equities-public:JETS", ep1_start, 22.0)?;
    insert_obs(&tx, "futures-energy:CL=F", ep1_start + 1200, 71.50)?; // +2.14% AFTER X at +300
    insert_obs(&tx, "futures-metals:GC=F", ep1_start + 1500, 2666.0)?; // +0.60%
    insert_obs(&tx, "equities-public:XLE", ep1_eval + 60, 90.30)?;
    insert_obs(&tx, "equities-public:JETS", ep1_eval + 60, 21.95)?;
    insert_obs(&tx, "equities-public:XLE", ep1_eval + 60 + 6 * 3600, 92.10)?;
    insert_obs(&tx, "equities-public:JETS", ep1_eval + 60 + 6 * 3600, 21.45)?;

    // Episode 2 (Discovery, Day 10): Demand-boom false positive (Oil up +1.8%, Gold FLAT -0.1%)
    let ep2_start = t0 + 10 * day + 14 * 3600;
    let ep2_eval = ep2_start + 2700;
    insert_obs(&tx, "futures-energy:CL=F", ep2_start, 71.0)?;
    insert_obs(&tx, "futures-metals:GC=F", ep2_start, 2660.0)?;
    insert_obs(&tx, "equities-public:XLE", ep2_start, 91.0)?;
    insert_obs(&tx, "equities-public:JETS", ep2_start, 22.0)?;
    insert_obs(&tx, "futures-energy:CL=F", ep2_start + 1200, 72.30)?;
    insert_obs(&tx, "futures-metals:GC=F", ep2_start + 1500, 2657.0)?; // Gold down -> demand boom, NOT supply shock
    insert_obs(&tx, "equities-public:XLE", ep2_eval + 60, 91.50)?;
    insert_obs(&tx, "equities-public:JETS", ep2_eval + 60, 22.20)?;
    insert_obs(&tx, "equities-public:XLE", ep2_eval + 60 + 6 * 3600, 91.60)?;
    insert_obs(&tx, "equities-public:JETS", ep2_eval + 60 + 6 * 3600, 22.60)?;

    let holdout_cutoff_ts = t0 + 11 * day;

    // Episode 3 (Holdout, Day 12): Reverse-causality trap!
    // CL=F jumps +2.0% at +14:05 BEFORE X posts appear at +14:25 -> Skeptic lead-lag MUST reject.
    let ep3_start = t0 + 12 * day + 14 * 3600;
    let ep3_eval = ep3_start + 2700;
    insert_obs(&tx, "futures-energy:CL=F", ep3_start, 72.0)?;
    insert_obs(&tx, "futures-metals:GC=F", ep3_start, 2670.0)?;
    insert_obs(&tx, "equities-public:XLE", ep3_start, 92.0)?;
    insert_obs(&tx, "equities-public:JETS", ep3_start, 22.0)?;
    insert_obs(&tx, "futures-energy:CL=F", ep3_start + 300, 73.50)?; // Market moved FIRST!
    insert_obs(&tx, "futures-metals:GC=F", ep3_start + 400, 2685.0)?;
    insert_obs(&tx, "equities-public:XLE", ep3_eval + 60, 93.40)?;
    insert_obs(&tx, "equities-public:JETS", ep3_eval + 60, 21.60)?;
    insert_obs(&tx, "equities-public:XLE", ep3_eval + 60 + 6 * 3600, 93.10)?;
    insert_obs(&tx, "equities-public:JETS", ep3_eval + 60 + 6 * 3600, 21.80)?;

    // Episode 4 (Holdout, Day 14): Genuine out-of-sample supply shock with realistic partial gap
    let ep4_start = t0 + 14 * day + 14 * 3600;
    let ep4_eval = ep4_start + 2700;
    insert_obs(&tx, "futures-energy:CL=F", ep4_start, 73.0)?;
    insert_obs(&tx, "futures-metals:GC=F", ep4_start, 2680.0)?;
    insert_obs(&tx, "equities-public:XLE", ep4_start, 93.0)?;
    insert_obs(&tx, "equities-public:JETS", ep4_start, 21.80)?;
    insert_obs(&tx, "futures-energy:CL=F", ep4_start + 1200, 74.40)?; // +1.92% AFTER X at +300
    insert_obs(&tx, "futures-metals:GC=F", ep4_start + 1500, 2694.0)?; // +0.52%
    insert_obs(&tx, "equities-public:XLE", ep4_eval + 60, 93.40)?;
    insert_obs(&tx, "equities-public:JETS", ep4_eval + 60, 21.70)?;
    insert_obs(&tx, "equities-public:XLE", ep4_eval + 60 + 6 * 3600, 94.80)?;
    insert_obs(&tx, "equities-public:JETS", ep4_eval + 60 + 6 * 3600, 21.30)?;

    tx.commit()?;

    // 2. Import X feed JSONL with curated authors, engagement snapshots, and PiT signals.
    let mut x_lines = Vec::new();
    // Baseline chatter (1 quiet post per day so baseline std > 0)
    for d in 0..7 {
        let ts = t0 + d * day + 10 * 3600;
        x_lines.push(json!({
            "external_id": format!("x-base-{d}"),
            "published_ts": ts,
            "seen_ts": ts + 10,
            "author": {"author_id": "tanker_1", "handle": "@tankerwatch", "list_tag": "energy_shipping", "followers": 42000},
            "body": "Routine Strait of Hormuz transit count normal today.",
            "metrics": {"seen_ts": ts + 10, "likes": 12, "reposts": 3, "replies": 1},
            "signal": {"scored_ts": ts + 15, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": 0.0, "urgency": 0.1, "entities": ["CL=F"]}
        }).to_string());
    }
    // Episode 1 burst: 4 posts at ep1_start + 300..600 (BEFORE CL=F moves at +1200)
    for k in 0..4 {
        let ts = ep1_start + 300 + k * 60;
        x_lines.push(json!({
            "external_id": format!("x-ep1-{k}"),
            "published_ts": ts,
            "seen_ts": ts + 10,
            "author": {"author_id": format!("osint_{k}"), "handle": format!("@energy_osint_{k}"), "list_tag": "energy_shipping", "followers": 55000},
            "body": "AIS confirms two VLCC tankers halted near Strait of Hormuz after marine advisory.",
            "metrics": {"seen_ts": ts + 10, "likes": 45, "reposts": 28, "replies": 7},
            "signal": {"scored_ts": ts + 20, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": -0.75, "urgency": 0.9, "entities": ["CL=F", "XLE", "JETS"]}
        }).to_string());
    }
    // Episode 2 burst: 4 posts on demand boom (Gold stays flat so regime filter catches it)
    for k in 0..4 {
        let ts = ep2_start + 300 + k * 60;
        x_lines.push(json!({
            "external_id": format!("x-ep2-{k}"),
            "published_ts": ts,
            "seen_ts": ts + 10,
            "author": {"author_id": format!("osint_{k}"), "handle": format!("@energy_osint_{k}"), "list_tag": "energy_shipping", "followers": 55000},
            "body": "Port refinery throughput tightening on stronger industrial demand.",
            "metrics": {"seen_ts": ts + 10, "likes": 30, "reposts": 15, "replies": 4},
            "signal": {"scored_ts": ts + 20, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": -0.50, "urgency": 0.6, "entities": ["CL=F"]}
        }).to_string());
    }
    // Episode 3 burst: 4 posts at ep3_start + 1500 (AFTER CL=F already moved at +300 -> reverse causality!)
    for k in 0..4 {
        let ts = ep3_start + 1500 + k * 60;
        x_lines.push(json!({
            "external_id": format!("x-ep3-{k}"),
            "published_ts": ts,
            "seen_ts": ts + 10,
            "author": {"author_id": format!("osint_{k}"), "handle": format!("@energy_osint_{k}"), "list_tag": "energy_shipping", "followers": 55000},
            "body": "Crude already spiked 2%; unconfirmed chatter of pipeline pressure drop.",
            "metrics": {"seen_ts": ts + 10, "likes": 60, "reposts": 40, "replies": 12},
            "signal": {"scored_ts": ts + 20, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": -0.65, "urgency": 0.8, "entities": ["CL=F", "XLE", "JETS"]}
        }).to_string());
    }
    // Episode 4 burst: 4 posts at ep4_start + 300 (genuine holdout supply shock)
    for k in 0..4 {
        let ts = ep4_start + 300 + k * 60;
        x_lines.push(json!({
            "external_id": format!("x-ep4-{k}"),
            "published_ts": ts,
            "seen_ts": ts + 10,
            "author": {"author_id": format!("osint_{k}"), "handle": format!("@energy_osint_{k}"), "list_tag": "energy_shipping", "followers": 55000},
            "body": "Export terminal loading suspended following coastal drone alert.",
            "metrics": {"seen_ts": ts + 10, "likes": 55, "reposts": 35, "replies": 9},
            "signal": {"scored_ts": ts + 20, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": -0.80, "urgency": 0.95, "entities": ["CL=F", "GC=F", "XLE", "JETS"]}
        }).to_string());
    }

    let joined = x_lines.join("\n");
    ingest::import_x_jsonl_reader(db, joined.as_bytes())?;

    Ok(ScenarioFixture {
        name: "energy-supply-shock-x-commodities-equities".into(),
        holdout_cutoff_ts,
        rule: CrossMarketRule::default(),
        episodes: vec![
            ScenarioEpisode {
                name: "ep1-genuine-intraday-shock".into(),
                kind: "discovery".into(),
                window_start: ep1_start,
                window_end: ep1_eval + 7 * 3600,
                eval_ts: ep1_eval,
            },
            ScenarioEpisode {
                name: "ep2-demand-boom-false-positive".into(),
                kind: "discovery".into(),
                window_start: ep2_start,
                window_end: ep2_eval + 7 * 3600,
                eval_ts: ep2_eval,
            },
            ScenarioEpisode {
                name: "ep3-reverse-causality-trap".into(),
                kind: "holdout".into(),
                window_start: ep3_start,
                window_end: ep3_eval + 7 * 3600,
                eval_ts: ep3_eval,
            },
            ScenarioEpisode {
                name: "ep4-genuine-holdout-shock".into(),
                kind: "holdout".into(),
                window_start: ep4_start,
                window_end: ep4_eval + 7 * 3600,
                eval_ts: ep4_eval,
            },
        ],
    })
}
