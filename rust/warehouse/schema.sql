-- Point-in-Time (PiT) bitemporal market & social warehouse schema.
-- Every table is append-only with event/published timestamps separated from
-- seen_ts (when EdgeForager observed the fact) to prevent lookahead bias.

CREATE TABLE IF NOT EXISTS schema_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

INSERT OR IGNORE INTO schema_meta(key, value) VALUES ('schema_version', '1');

-- 1. Canonical asset / contract registry
CREATE TABLE IF NOT EXISTS instruments (
    instrument_id TEXT PRIMARY KEY,
    asset_class   TEXT NOT NULL,
    venue         TEXT NOT NULL,
    symbol        TEXT NOT NULL,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    first_seen_ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_instruments_asset_symbol
    ON instruments(asset_class, symbol);

-- 2. Unified point-in-time market observations
CREATE TABLE IF NOT EXISTS observations (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    instrument_id TEXT NOT NULL REFERENCES instruments(instrument_id),
    event_ts      INTEGER NOT NULL,
    seen_ts       INTEGER NOT NULL,
    snapshot_id   TEXT NOT NULL,
    mid           REAL,
    bid           REAL,
    ask           REAL,
    volume_24h    REAL,
    extra_json    TEXT NOT NULL DEFAULT '{}',
    CHECK (seen_ts > 0 AND event_ts > 0 AND event_ts <= seen_ts + 5)
);
CREATE INDEX IF NOT EXISTS idx_obs_pit
    ON observations(instrument_id, seen_ts, event_ts);
CREATE INDEX IF NOT EXISTS idx_obs_snapshot
    ON observations(snapshot_id);

-- 3. Executable liquidity buckets (size-bucketed fill & slippage)
CREATE TABLE IF NOT EXISTS orderbook_buckets (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    instrument_id TEXT NOT NULL REFERENCES instruments(instrument_id),
    event_ts      INTEGER NOT NULL,
    seen_ts       INTEGER NOT NULL,
    side          TEXT NOT NULL CHECK (side IN ('buy', 'sell')),
    size_usd      REAL NOT NULL CHECK (size_usd > 0),
    avg_fill      REAL NOT NULL,
    slippage_bps  REAL NOT NULL,
    CHECK (seen_ts > 0 AND event_ts > 0 AND event_ts <= seen_ts + 5)
);
CREATE INDEX IF NOT EXISTS idx_ob_pit
    ON orderbook_buckets(instrument_id, side, size_usd, seen_ts);

-- 4. Curated social / X author metadata
CREATE TABLE IF NOT EXISTS social_authors (
    author_id  TEXT PRIMARY KEY,
    platform   TEXT NOT NULL,
    handle     TEXT NOT NULL,
    list_tag   TEXT NOT NULL DEFAULT '',
    followers  INTEGER,
    updated_ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_social_authors_list
    ON social_authors(platform, list_tag);

-- 5. Versioned documents (news, X posts, contract rules, macro releases)
CREATE TABLE IF NOT EXISTS documents (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_type        TEXT NOT NULL,
    source          TEXT NOT NULL,
    external_id     TEXT NOT NULL,
    version         INTEGER NOT NULL DEFAULT 1,
    published_ts    INTEGER NOT NULL,
    seen_ts         INTEGER NOT NULL,
    deleted_seen_ts INTEGER,
    instrument_id   TEXT,
    author_id       TEXT REFERENCES social_authors(author_id),
    title           TEXT NOT NULL DEFAULT '',
    body            TEXT NOT NULL DEFAULT '',
    triage_status   TEXT NOT NULL DEFAULT 'clean'
        CHECK (triage_status IN ('clean', 'hostile', 'quarantined')),
    sha256          TEXT NOT NULL,
    extra_json      TEXT NOT NULL DEFAULT '{}',
    UNIQUE(source, external_id, version),
    CHECK (seen_ts > 0 AND published_ts > 0 AND published_ts <= seen_ts + 5)
);
CREATE INDEX IF NOT EXISTS idx_docs_pit
    ON documents(doc_type, seen_ts, published_ts);
CREATE INDEX IF NOT EXISTS idx_docs_source_ext
    ON documents(source, external_id, version);
CREATE INDEX IF NOT EXISTS idx_docs_author
    ON documents(author_id, seen_ts);

CREATE VIRTUAL TABLE IF NOT EXISTS documents_fts USING fts5(
    title,
    body,
    content='documents',
    content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS documents_ai AFTER INSERT ON documents BEGIN
    INSERT INTO documents_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
END;

CREATE TRIGGER IF NOT EXISTS documents_ad AFTER DELETE ON documents BEGIN
    INSERT INTO documents_fts(documents_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
END;

CREATE TRIGGER IF NOT EXISTS documents_au AFTER UPDATE OF title, body ON documents BEGIN
    INSERT INTO documents_fts(documents_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
    INSERT INTO documents_fts(rowid, title, body)
    VALUES (new.id, new.title, new.body);
END;

-- 6. Time-series social engagement snapshots (prevents engagement lookahead)
CREATE TABLE IF NOT EXISTS social_metrics (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id    INTEGER NOT NULL REFERENCES documents(id),
    seen_ts   INTEGER NOT NULL,
    likes     INTEGER NOT NULL DEFAULT 0,
    reposts   INTEGER NOT NULL DEFAULT 0,
    replies   INTEGER NOT NULL DEFAULT 0,
    views     INTEGER,
    CHECK (seen_ts > 0)
);
CREATE INDEX IF NOT EXISTS idx_social_metrics_pit
    ON social_metrics(doc_id, seen_ts);

-- 7. Deterministic PiT-stamped NLP features for offline OpenShell C scoring
CREATE TABLE IF NOT EXISTS document_signals (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id        INTEGER NOT NULL REFERENCES documents(id),
    scored_ts     INTEGER NOT NULL,
    model_version TEXT NOT NULL,
    topic_tag     TEXT NOT NULL,
    sentiment     REAL NOT NULL CHECK (sentiment >= -1.0 AND sentiment <= 1.0),
    urgency       REAL NOT NULL CHECK (urgency >= 0.0 AND urgency <= 1.0),
    entities_json TEXT NOT NULL DEFAULT '[]',
    CHECK (scored_ts > 0)
);
CREATE INDEX IF NOT EXISTS idx_doc_signals_pit
    ON document_signals(topic_tag, scored_ts, doc_id);

-- 8. Settled ground truth (binary contract resolutions & realized forward returns)
CREATE TABLE IF NOT EXISTS outcomes (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    instrument_id TEXT NOT NULL REFERENCES instruments(instrument_id),
    ref_event_ts  INTEGER NOT NULL,
    resolved_ts   INTEGER NOT NULL,
    seen_ts       INTEGER NOT NULL,
    outcome_type  TEXT NOT NULL,
    value         REAL NOT NULL,
    source_note   TEXT NOT NULL DEFAULT '',
    CHECK (seen_ts > 0 AND resolved_ts > 0 AND resolved_ts <= seen_ts + 5)
);
CREATE INDEX IF NOT EXISTS idx_outcomes_pit
    ON outcomes(instrument_id, outcome_type, seen_ts);

-- 9. Explicit coverage & downtime tracking
CREATE TABLE IF NOT EXISTS coverage_gaps (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    feed     TEXT NOT NULL,
    start_ts INTEGER NOT NULL,
    end_ts   INTEGER NOT NULL,
    reason   TEXT NOT NULL,
    CHECK (start_ts > 0 AND end_ts >= start_ts)
);
CREATE INDEX IF NOT EXISTS idx_gaps_feed_time
    ON coverage_gaps(feed, start_ts, end_ts);
