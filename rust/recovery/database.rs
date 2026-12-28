//! Read each database in one SQLite snapshot, including committed WAL rows.
//! Rebuild only app-owned tables. Source SQL, dead pages and queues never travel.
use super::*;
use rusqlite::{Connection, OpenFlags, params_from_iter, types::Value};

const NEWS: &str = "
CREATE TABLE news(version INTEGER PRIMARY KEY,asset TEXT NOT NULL,source TEXT NOT NULL,item TEXT NOT NULL,seen INTEGER NOT NULL,payload TEXT NOT NULL);
CREATE INDEX news_latest ON news(asset,source,item,version);
CREATE TABLE rust_news(version INTEGER PRIMARY KEY, seen INTEGER NOT NULL);";

const HISTORY: &str = "
CREATE TABLE runs(id INTEGER PRIMARY KEY, ts INTEGER, topic TEXT);
CREATE TABLE series_points(run_id INTEGER, metric_id TEXT, source TEXT,
    label TEXT, value REAL, unit TEXT, source_date TEXT, stale INTEGER);
CREATE INDEX by_metric ON series_points(metric_id, run_id);
CREATE TABLE prediction_books(run_id INTEGER, market_id TEXT,
    venue TEXT, title TEXT, probability REAL, volume REAL, volume_unit TEXT, closes TEXT);
CREATE INDEX by_market ON prediction_books(market_id, run_id);";

pub(super) fn copy(name: &str, source: &Path, target: &Path) -> Result<()> {
    let (sql, tables): (&str, &[&str]) = match name {
        "state/news.sqlite3" => (NEWS, &["news", "rust_news"]),
        "sources/history.sqlite" => (HISTORY, &["runs", "series_points", "prediction_books"]),
        "state/warehouse.sqlite3" => (
            crate::warehouse::SCHEMA_SQL,
            &[
                "instruments",
                "observations",
                "orderbook_buckets",
                "social_authors",
                "documents",
                "social_metrics",
                "document_signals",
                "outcomes",
                "coverage_gaps",
            ],
        ),
        _ => anyhow::bail!("Unexpected database"),
    };
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut path = source.as_os_str().to_os_string();
        path.push(suffix);
        let path = Path::new(&path);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => {
                regular(path)?;
            }
        }
    }
    let mut reader = Connection::open_with_flags(
        source,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    reader.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    let read = reader.transaction()?;
    File::create_new(target)?;
    let mut writer = Connection::open(target)?;
    writer.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=DELETE;")?;
    let write = writer.transaction()?;
    write.execute_batch(sql)?;
    if name == "state/warehouse.sqlite3" {
        let version: String = read.query_row(
            "SELECT value FROM schema_meta WHERE key='schema_version'",
            [],
            |r| r.get(0),
        )?;
        ensure!(version == "1", "Unsupported warehouse version");
    }
    for table in tables {
        // Table names and all DDL come from the binary, never from the archive.
        let query = format!("SELECT * FROM {table}");
        let mut select = read.prepare(&query)?;
        let columns = write.prepare(&query)?;
        ensure!(
            select.column_names() == columns.column_names(),
            "Unexpected {table} schema"
        );
        let size = columns.column_count();
        let args = vec!["?"; size].join(",");
        let mut insert = write.prepare(&format!("INSERT INTO {table} VALUES ({args})"))?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let mut values = Vec::with_capacity(size);
            for i in 0..size {
                let value: Value = row.get(i)?;
                match &value {
                    Value::Text(text) => {
                        data::check_text(text)?;
                        if text.trim_start().starts_with(['{', '['])
                            && let Ok(v) = serde_json::from_str(text)
                        {
                            data::check_json(&v)?;
                        }
                    }
                    Value::Blob(_) => anyhow::bail!("Unexpected binary data in research database"),
                    _ => {}
                }
                values.push(value);
            }
            insert.execute(params_from_iter(values))?;
        }
    }
    write.commit()?;
    writer.close().map_err(|(_, e)| e)?;
    Ok(())
}
