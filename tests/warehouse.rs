use serde_json::{Value as V, json};
use std::{fs, path::PathBuf, process::Command};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_edgeforager"))
}

fn run_cli(home: &std::path::Path, args: &[&str]) -> V {
    let out = Command::new(bin())
        .env("EDGEFORAGER_HOME", home)
        .args(args)
        .output()
        .expect("spawn edgeforager");
    assert!(
        out.status.success(),
        "edgeforager {:?} failed ({}):\nstdout: {}\nstderr: {}",
        args,
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("valid JSON stdout")
}

#[test]
fn x_feed_pit_slice_prevents_engagement_edit_and_deletion_lookahead() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let db = tmp.path().join("warehouse.sqlite3");
    let db_str = db.to_str().unwrap();

    // Write X JSONL with:
    // - t=1000: v1 post with 10 reposts
    // - t=2000: later viral engagement snapshot (5000 reposts) + v2 edited body
    // - t=3000: deletion tombstone
    let x_path = tmp.path().join("x.jsonl");
    let lines = [
        json!({
            "external_id": "tweet-42",
            "published_ts": 995,
            "seen_ts": 1000,
            "author": {"author_id": "a1", "handle": "@tanker", "list_tag": "energy_shipping", "followers": 10000},
            "title": "Hormuz alert",
            "body": "Two tankers slowed near Strait of Hormuz.",
            "metrics": {"seen_ts": 1000, "likes": 15, "reposts": 10, "replies": 2},
            "signal": {"scored_ts": 1005, "model_version": "local-v1", "topic_tag": "supply_shock", "sentiment": -0.7, "urgency": 0.8, "entities": ["CL=F"]}
        }),
        json!({
            "external_id": "tweet-42",
            "published_ts": 995,
            "seen_ts": 2000,
            "author_id": "a1",
            "title": "Hormuz alert",
            "body": "UPDATED: False alarm, tankers resumed transit.",
            "metrics": {"seen_ts": 2000, "likes": 9000, "reposts": 5000, "replies": 400}
        }),
        json!({
            "external_id": "tweet-42",
            "deleted_seen_ts": 3000
        }),
    ];
    fs::write(
        &x_path,
        lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();

    let imported = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            db_str,
            "import",
            x_path.to_str().unwrap(),
            "--format",
            "x-jsonl",
        ],
    );
    assert_eq!(imported["documents_inserted"], 2);
    assert_eq!(imported["social_metrics_inserted"], 2);
    assert_eq!(imported["deletions_marked"], 1);

    // Slice at t=1500: must see v1 text, 10 reposts (NOT 5000), and NOT deleted.
    let slice_1500 = tmp.path().join("slice_1500.sqlite3");
    let meta = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            db_str,
            "slice",
            "--out",
            slice_1500.to_str().unwrap(),
            "--before",
            "1500",
        ],
    );
    assert_eq!(meta["counts"]["documents"], 1);
    assert_eq!(meta["counts"]["social_metrics"], 1);

    let hits = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            slice_1500.to_str().unwrap(),
            "query",
            "search",
            "Hormuz",
        ],
    );
    assert_eq!(hits["returned"], 1);
    assert_eq!(hits["hits"][0]["version"], 1);
    assert_eq!(hits["hits"][0]["reposts_at_cutoff"], 10);
    assert!(
        hits["hits"][0]["body"]
            .as_str()
            .unwrap()
            .contains("Two tankers slowed")
    );

    // Slice at t=3500: deletion is now known, so search excludes the deleted post.
    let slice_3500 = tmp.path().join("slice_3500.sqlite3");
    run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            db_str,
            "slice",
            "--out",
            slice_3500.to_str().unwrap(),
            "--before",
            "3500",
        ],
    );
    let hits_after_del = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            slice_3500.to_str().unwrap(),
            "query",
            "search",
            "Hormuz",
        ],
    );
    assert_eq!(hits_after_del["returned"], 0);
}

#[test]
fn warehouse_import_csv_export_jsonl_and_status_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let db = tmp.path().join("warehouse.sqlite3");
    let db_str = db.to_str().unwrap();

    let csv_path = tmp.path().join("obs.csv");
    fs::write(
        &csv_path,
        "instrument_id,asset_class,venue,symbol,event_ts,seen_ts,mid,bid,ask,volume_24h,snapshot_id\n\
         futures-energy:CL=F,commodity,futures-energy,CL=F,1793491200,1793491202,71.25,71.23,71.27,150000,s1\n\
         equities-public:XLE,equity,equities-public,XLE,1793491200,1793491202,91.50,91.48,91.52,800000,s1\n",
    )
    .unwrap();

    let imp = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            db_str,
            "import",
            csv_path.to_str().unwrap(),
            "--format",
            "observations-csv",
        ],
    );
    assert_eq!(imp["observations_inserted"], 2);

    let st = run_cli(&home, &["warehouse", "--db", db_str, "status"]);
    assert_eq!(st["counts"]["instruments"], 2);
    assert_eq!(st["counts"]["observations"], 2);

    let out_dir = tmp.path().join("export");
    let exp = run_cli(
        &home,
        &[
            "warehouse",
            "--db",
            db_str,
            "export",
            out_dir.to_str().unwrap(),
            "--tables",
            "instruments,observations",
        ],
    );
    assert_eq!(exp["tables"]["instruments"], 2);
    assert_eq!(exp["tables"]["observations"], 2);
    assert!(out_dir.join("observations.jsonl").is_file());
}

#[test]
fn energy_supply_shock_cross_market_replay_validates_pit_and_adversarial_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let report = run_cli(&home, &["warehouse", "replay-scenario"]);

    assert_eq!(
        report["scenario"],
        "energy-supply-shock-x-commodities-equities"
    );
    assert_eq!(report["summary"]["discovery_episodes"], 2);
    assert_eq!(report["summary"]["holdout_episodes"], 2);

    // Discovery ep1: genuine shock -> triggered + positive net spread
    let ep1 = &report["discovery"][0];
    assert_eq!(ep1["episode"], "ep1-genuine-intraday-shock");
    assert_eq!(ep1["triggered"], true);
    assert_eq!(ep1["lead_lag_verdict"], "SOCIAL_LEADS_MARKET");
    assert!(ep1["net_spread_bps"].as_f64().unwrap() > 100.0);

    // Discovery ep2: demand boom (Gold flat) -> rejected by risk-off filter
    let ep2 = &report["discovery"][1];
    assert_eq!(ep2["episode"], "ep2-demand-boom-false-positive");
    assert_eq!(ep2["triggered"], false);
    assert!(ep2["objections"].to_string().contains("Risk-off filter"));

    // Holdout ep3: reverse causality (CL=F moved BEFORE X) -> killed by lead-lag check
    let ep3 = &report["holdout"][0];
    assert_eq!(ep3["episode"], "ep3-reverse-causality-trap");
    assert_eq!(ep3["triggered"], false);
    assert_eq!(ep3["lead_lag_verdict"], "REVERSE_CAUSALITY_MARKET_LED");
    assert!(ep3["objections"].to_string().contains("reverse causality"));

    // Holdout ep4: genuine out-of-sample shock -> triggered + positive net spread
    let ep4 = &report["holdout"][1];
    assert_eq!(ep4["episode"], "ep4-genuine-holdout-shock");
    assert_eq!(ep4["triggered"], true);
    assert_eq!(ep4["lead_lag_verdict"], "SOCIAL_LEADS_MARKET");
    assert!(ep4["net_spread_bps"].as_f64().unwrap() > 100.0);
    assert_eq!(report["summary"]["holdout_triggered"], 1);
}
