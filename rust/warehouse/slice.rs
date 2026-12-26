//! Physically truncated, read-only Point-in-Time (PiT) SQLite slice builder.
//!
//! Instead of mounting the host warehouse into OpenShell B or C, the host
//! materializes a standalone SQLite file containing ONLY rows observable at or
//! before `cutoff_ts`. Future prices, later document edits, future deletions,
//! and post-cutoff engagement counts are physically absent from the file.

use super::SCHEMA_SQL;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde_json::{Value as V, json};
use std::{fs, path::Path, time::Duration};

/// Materialize a read-only PiT SQLite slice containing only facts with
/// `seen_ts <= cutoff_ts` (and optionally `>= since_ts` and filtered by `asset_class`).
pub(crate) fn materialize_slice(
    src: &Connection,
    dst_path: &Path,
    cutoff_ts: i64,
    since_ts: Option<i64>,
    asset_class: Option<&str>,
) -> Result<V> {
    ensure!(cutoff_ts > 0, "cutoff_ts must be positive");
    let floor_ts = since_ts.unwrap_or(0);
    ensure!(floor_ts <= cutoff_ts, "since_ts must be <= cutoff_ts");

    if let Some(parent) = dst_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    if dst_path.exists() {
        // Ensure we can overwrite an existing read-only slice cleanly.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dst_path, fs::Permissions::from_mode(0o600));
        }
        fs::remove_file(dst_path)?;
    }

    let mut dst = Connection::open(dst_path)
        .with_context(|| format!("Creating PiT slice {}", dst_path.display()))?;
    dst.busy_timeout(Duration::from_secs(5))?;
    dst.execute_batch(
        "PRAGMA journal_mode = DELETE;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )?;
    dst.execute_batch(SCHEMA_SQL)?;

    let tx = dst.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('slice_cutoff_ts', ?1)",
        params![cutoff_ts.to_string()],
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('slice_since_ts', ?1)",
        params![floor_ts.to_string()],
    )?;

    // 1. Instruments
    let mut inst_count = 0u64;
    {
        let mut stmt = if asset_class.is_some() {
            src.prepare(
                "SELECT instrument_id, asset_class, venue, symbol, metadata_json, first_seen_ts
                 FROM instruments
                 WHERE first_seen_ts <= ?1 AND asset_class = ?2",
            )?
        } else {
            src.prepare(
                "SELECT instrument_id, asset_class, venue, symbol, metadata_json, first_seen_ts
                 FROM instruments
                 WHERE first_seen_ts <= ?1",
            )?
        };
        let mut ins = tx.prepare(
            "INSERT INTO instruments(instrument_id, asset_class, venue, symbol, metadata_json, first_seen_ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut rows = if let Some(ac) = asset_class {
            stmt.query(params![cutoff_ts, ac])?
        } else {
            stmt.query(params![cutoff_ts])?
        };
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
            ])?;
            inst_count += 1;
        }
    }

    // 2. Observations (strictly seen_ts <= cutoff_ts)
    let mut obs_count = 0u64;
    {
        let mut stmt = if asset_class.is_some() {
            src.prepare(
                "SELECT o.id, o.instrument_id, o.event_ts, o.seen_ts, o.snapshot_id, o.mid, o.bid, o.ask, o.volume_24h, o.extra_json
                 FROM observations o
                 JOIN instruments i ON i.instrument_id = o.instrument_id
                 WHERE o.seen_ts >= ?1 AND o.seen_ts <= ?2 AND i.asset_class = ?3
                 ORDER BY o.id",
            )?
        } else {
            src.prepare(
                "SELECT id, instrument_id, event_ts, seen_ts, snapshot_id, mid, bid, ask, volume_24h, extra_json
                 FROM observations
                 WHERE seen_ts >= ?1 AND seen_ts <= ?2
                 ORDER BY id",
            )?
        };
        let mut ins = tx.prepare(
            "INSERT INTO observations(id, instrument_id, event_ts, seen_ts, snapshot_id, mid, bid, ask, volume_24h, extra_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        let mut rows = if let Some(ac) = asset_class {
            stmt.query(params![floor_ts, cutoff_ts, ac])?
        } else {
            stmt.query(params![floor_ts, cutoff_ts])?
        };
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<f64>>(5)?,
                r.get::<_, Option<f64>>(6)?,
                r.get::<_, Option<f64>>(7)?,
                r.get::<_, Option<f64>>(8)?,
                r.get::<_, String>(9)?,
            ])?;
            obs_count += 1;
        }
    }

    // 3. Orderbook buckets
    let mut ob_count = 0u64;
    {
        let mut stmt = if asset_class.is_some() {
            src.prepare(
                "SELECT b.id, b.instrument_id, b.event_ts, b.seen_ts, b.side, b.size_usd, b.avg_fill, b.slippage_bps
                 FROM orderbook_buckets b
                 JOIN instruments i ON i.instrument_id = b.instrument_id
                 WHERE b.seen_ts >= ?1 AND b.seen_ts <= ?2 AND i.asset_class = ?3
                 ORDER BY b.id",
            )?
        } else {
            src.prepare(
                "SELECT id, instrument_id, event_ts, seen_ts, side, size_usd, avg_fill, slippage_bps
                 FROM orderbook_buckets
                 WHERE seen_ts >= ?1 AND seen_ts <= ?2
                 ORDER BY id",
            )?
        };
        let mut ins = tx.prepare(
            "INSERT INTO orderbook_buckets(id, instrument_id, event_ts, seen_ts, side, size_usd, avg_fill, slippage_bps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        let mut rows = if let Some(ac) = asset_class {
            stmt.query(params![floor_ts, cutoff_ts, ac])?
        } else {
            stmt.query(params![floor_ts, cutoff_ts])?
        };
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, f64>(5)?,
                r.get::<_, f64>(6)?,
                r.get::<_, f64>(7)?,
            ])?;
            ob_count += 1;
        }
    }

    // 4. Social authors: only include authors visible at or before cutoff_ts
    // (either updated_ts <= cutoff_ts or referenced by a pre-cutoff document).
    {
        let mut stmt = src.prepare(
            "SELECT DISTINCT a.author_id, a.platform, a.handle, a.list_tag, a.followers, a.updated_ts
             FROM social_authors a
             WHERE a.updated_ts <= ?2
                OR EXISTS (
                    SELECT 1 FROM documents d
                    WHERE d.author_id = a.author_id AND d.seen_ts >= ?1 AND d.seen_ts <= ?2
                )",
        )?;
        let mut ins = tx.prepare(
            "INSERT INTO social_authors(author_id, platform, handle, list_tag, followers, updated_ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut rows = stmt.query(params![floor_ts, cutoff_ts])?;
        while let Some(r) = rows.next()? {
            // Clamp updated_ts to cutoff so future profile updates don't leak timestamps.
            let updated: i64 = r.get(5)?;
            ins.execute(params![
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<i64>>(4)?,
                updated.min(cutoff_ts),
            ])?;
        }
    }

    // 5. Documents: keep seen_ts <= cutoff_ts; NULL out future deletions so a
    // deletion discovered after cutoff_ts cannot retroactively leak backward.
    let mut doc_count = 0u64;
    {
        let mut stmt = src.prepare(
            "SELECT id, doc_type, source, external_id, version, published_ts, seen_ts,
                    CASE WHEN deleted_seen_ts IS NOT NULL AND deleted_seen_ts <= ?2 THEN deleted_seen_ts ELSE NULL END,
                    instrument_id, author_id, title, body, triage_status, sha256, extra_json
             FROM documents
             WHERE seen_ts >= ?1 AND seen_ts <= ?2
             ORDER BY id",
        )?;
        let mut ins = tx.prepare(
            "INSERT INTO documents(id, doc_type, source, external_id, version, published_ts, seen_ts, deleted_seen_ts, instrument_id, author_id, title, body, triage_status, sha256, extra_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        )?;
        let mut rows = stmt.query(params![floor_ts, cutoff_ts])?;
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, String>(10)?,
                r.get::<_, String>(11)?,
                r.get::<_, String>(12)?,
                r.get::<_, String>(13)?,
                r.get::<_, String>(14)?,
            ])?;
            doc_count += 1;
        }
    }

    // 6. Social engagement metrics strictly <= cutoff_ts (no virality lookahead!)
    let mut metric_count = 0u64;
    {
        let mut stmt = src.prepare(
            "SELECT m.id, m.doc_id, m.seen_ts, m.likes, m.reposts, m.replies, m.views
             FROM social_metrics m
             JOIN documents d ON d.id = m.doc_id
             WHERE d.seen_ts >= ?1 AND d.seen_ts <= ?2 AND m.seen_ts <= ?2
             ORDER BY m.id",
        )?;
        let mut ins = tx.prepare(
            "INSERT INTO social_metrics(id, doc_id, seen_ts, likes, reposts, replies, views)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        let mut rows = stmt.query(params![floor_ts, cutoff_ts])?;
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, Option<i64>>(6)?,
            ])?;
            metric_count += 1;
        }
    }

    // 7. Deterministic NLP signals strictly scored_ts <= cutoff_ts
    let mut signal_count = 0u64;
    {
        let mut stmt = src.prepare(
            "SELECT s.id, s.doc_id, s.scored_ts, s.model_version, s.topic_tag, s.sentiment, s.urgency, s.entities_json
             FROM document_signals s
             JOIN documents d ON d.id = s.doc_id
             WHERE d.seen_ts >= ?1 AND d.seen_ts <= ?2 AND s.scored_ts <= ?2
             ORDER BY s.id",
        )?;
        let mut ins = tx.prepare(
            "INSERT INTO document_signals(id, doc_id, scored_ts, model_version, topic_tag, sentiment, urgency, entities_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        let mut rows = stmt.query(params![floor_ts, cutoff_ts])?;
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, f64>(5)?,
                r.get::<_, f64>(6)?,
                r.get::<_, String>(7)?,
            ])?;
            signal_count += 1;
        }
    }

    // 8. Settled outcomes strictly seen_ts <= cutoff_ts
    let mut outcome_count = 0u64;
    {
        let mut stmt = if asset_class.is_some() {
            src.prepare(
                "SELECT o.id, o.instrument_id, o.ref_event_ts, o.resolved_ts, o.seen_ts, o.outcome_type, o.value, o.source_note
                 FROM outcomes o
                 JOIN instruments i ON i.instrument_id = o.instrument_id
                 WHERE o.seen_ts >= ?1 AND o.seen_ts <= ?2 AND i.asset_class = ?3
                 ORDER BY o.id",
            )?
        } else {
            src.prepare(
                "SELECT id, instrument_id, ref_event_ts, resolved_ts, seen_ts, outcome_type, value, source_note
                 FROM outcomes
                 WHERE seen_ts >= ?1 AND seen_ts <= ?2
                 ORDER BY id",
            )?
        };
        let mut ins = tx.prepare(
            "INSERT INTO outcomes(id, instrument_id, ref_event_ts, resolved_ts, seen_ts, outcome_type, value, source_note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        let mut rows = if let Some(ac) = asset_class {
            stmt.query(params![floor_ts, cutoff_ts, ac])?
        } else {
            stmt.query(params![floor_ts, cutoff_ts])?
        };
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, f64>(6)?,
                r.get::<_, String>(7)?,
            ])?;
            outcome_count += 1;
        }
    }

    // 9. Coverage gaps starting on or before cutoff_ts (end_ts clamped to cutoff_ts)
    let mut gap_count = 0u64;
    {
        let mut stmt = src.prepare(
            "SELECT id, feed, start_ts, MIN(end_ts, ?2), reason
             FROM coverage_gaps
             WHERE end_ts >= ?1 AND start_ts <= ?2
             ORDER BY id",
        )?;
        let mut ins = tx.prepare(
            "INSERT INTO coverage_gaps(id, feed, start_ts, end_ts, reason) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut rows = stmt.query(params![floor_ts, cutoff_ts])?;
        while let Some(r) = rows.next()? {
            ins.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
            ])?;
            gap_count += 1;
        }
    }

    // Self-verify zero lookahead rows before committing.
    let leaked_obs: i64 = tx.query_row(
        "SELECT COUNT(*) FROM observations WHERE seen_ts > ?1",
        params![cutoff_ts],
        |r| r.get(0),
    )?;
    let leaked_docs: i64 = tx.query_row(
        "SELECT COUNT(*) FROM documents WHERE seen_ts > ?1",
        params![cutoff_ts],
        |r| r.get(0),
    )?;
    let leaked_metrics: i64 = tx.query_row(
        "SELECT COUNT(*) FROM social_metrics WHERE seen_ts > ?1",
        params![cutoff_ts],
        |r| r.get(0),
    )?;
    let leaked_signals: i64 = tx.query_row(
        "SELECT COUNT(*) FROM document_signals WHERE scored_ts > ?1",
        params![cutoff_ts],
        |r| r.get(0),
    )?;
    ensure!(
        leaked_obs == 0 && leaked_docs == 0 && leaked_metrics == 0 && leaked_signals == 0,
        "PiT slice integrity check failed: detected post-cutoff rows"
    );

    tx.commit()?;
    drop(dst);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dst_path, fs::Permissions::from_mode(0o444))?;
    }

    Ok(json!({
        "slice_path": dst_path.display().to_string(),
        "cutoff_ts": cutoff_ts,
        "since_ts": since_ts,
        "asset_class": asset_class,
        "counts": {
            "instruments": inst_count,
            "observations": obs_count,
            "orderbook_buckets": ob_count,
            "documents": doc_count,
            "social_metrics": metric_count,
            "document_signals": signal_count,
            "outcomes": outcome_count,
            "coverage_gaps": gap_count,
        }
    }))
}
