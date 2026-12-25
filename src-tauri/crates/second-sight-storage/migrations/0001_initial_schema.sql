-- Second Sight — Schema inicial (v1) — 18 tabelas normativas (SPEC.md §9, ADR-002).
-- Sem nenhuma tabela ou coluna destinada a screenshots, frames, imagens,
-- títulos de janela, URLs navegadas, clipboard, teclas, caminhos de arquivo
-- ou linhas de comando.

CREATE TABLE IF NOT EXISTS app_profiles (
    id            TEXT PRIMARY KEY,
    app_key       TEXT NOT NULL UNIQUE,
    label         TEXT NOT NULL,
    consent_scope TEXT NOT NULL CHECK (consent_scope IN ('OFF', 'METADATA', 'ON_DEMAND')),
    enabled       INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    created_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS consent_records (
    id             TEXT PRIMARY KEY,
    scope_version  INTEGER NOT NULL,
    mode           TEXT NOT NULL CHECK (mode IN ('OFF', 'METADATA', 'ON_DEMAND')),
    approved_at    TEXT NOT NULL,
    expires_at     TEXT NOT NULL,
    revoked_at     TEXT,
    policy_version TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS consent_apps (
    consent_id TEXT NOT NULL REFERENCES consent_records(id) ON DELETE CASCADE,
    app_id     TEXT NOT NULL REFERENCES app_profiles(id) ON DELETE CASCADE,
    UNIQUE (consent_id, app_id)
);

CREATE TABLE IF NOT EXISTS sessions (
    id                TEXT PRIMARY KEY,
    consent_id        TEXT NOT NULL REFERENCES consent_records(id) ON DELETE CASCADE,
    state             TEXT NOT NULL CHECK (state IN (
                          'OFF', 'CONSENT_PENDING', 'ACTIVE_METADATA',
                          'PAUSED', 'STOPPING', 'SAFE_OFF'
                      )),
    started_at        TEXT NOT NULL,
    ended_at          TEXT,
    planned_ms        INTEGER NOT NULL CHECK (planned_ms >= 0),
    last_heartbeat_ms INTEGER NOT NULL CHECK (last_heartbeat_ms >= 0),
    stop_reason       TEXT
);

CREATE TABLE IF NOT EXISTS activity_intervals (
    id         TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    app_id     TEXT REFERENCES app_profiles(id) ON DELETE CASCADE,
    start_ms   INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms     INTEGER NOT NULL,
    state      TEXT NOT NULL CHECK (state IN ('active', 'idle', 'unobserved')),
    quality    TEXT NOT NULL CHECK (quality IN ('observed', 'estimated_idle', 'gap', 'recovered')),
    CHECK (end_ms > start_ms),
    CHECK (
        (state = 'unobserved' AND app_id IS NULL)
        OR (state = 'idle')
        OR (state = 'active' AND app_id IS NOT NULL)
    )
);

CREATE TRIGGER IF NOT EXISTS trg_activity_intervals_no_overlap_insert
BEFORE INSERT ON activity_intervals
BEGIN
    SELECT RAISE(ABORT, 'overlapping_interval')
    WHERE EXISTS (
        SELECT 1 FROM activity_intervals
        WHERE session_id = NEW.session_id
          AND NEW.start_ms < end_ms
          AND NEW.end_ms > start_ms
    );
END;

CREATE TRIGGER IF NOT EXISTS trg_activity_intervals_no_overlap_update
BEFORE UPDATE OF session_id, start_ms, end_ms ON activity_intervals
BEGIN
    SELECT RAISE(ABORT, 'overlapping_interval')
    WHERE EXISTS (
        SELECT 1 FROM activity_intervals
        WHERE session_id = NEW.session_id
          AND id <> NEW.id
          AND NEW.start_ms < end_ms
          AND NEW.end_ms > start_ms
    );
END;

CREATE TABLE IF NOT EXISTS session_aggregates (
    session_id    TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    app_id        TEXT REFERENCES app_profiles(id) ON DELETE CASCADE,
    active_ms     INTEGER NOT NULL CHECK (active_ms >= 0),
    idle_ms       INTEGER NOT NULL CHECK (idle_ms >= 0),
    unobserved_ms INTEGER NOT NULL CHECK (unobserved_ms >= 0),
    transitions   INTEGER NOT NULL CHECK (transitions >= 0)
);

CREATE TABLE IF NOT EXISTS transition_pairs (
    session_id      TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    from_app_id     TEXT NOT NULL REFERENCES app_profiles(id) ON DELETE CASCADE,
    to_app_id       TEXT NOT NULL REFERENCES app_profiles(id) ON DELETE CASCADE,
    window_start_ms INTEGER NOT NULL CHECK (window_start_ms >= 0),
    count           INTEGER NOT NULL CHECK (count >= 0),
    CHECK (from_app_id <> to_app_id)
);

CREATE TABLE IF NOT EXISTS rule_versions (
    id              TEXT PRIMARY KEY,
    rule_key        TEXT NOT NULL,
    version         INTEGER NOT NULL,
    parameters_json TEXT NOT NULL,
    enabled         INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    UNIQUE (rule_key, version)
);

CREATE TABLE IF NOT EXISTS opportunities (
    id              TEXT PRIMARY KEY,
    rule_version_id TEXT NOT NULL REFERENCES rule_versions(id) ON DELETE RESTRICT,
    session_id      TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    kind            TEXT NOT NULL,
    hypothesis      TEXT NOT NULL,
    confidence      TEXT NOT NULL CHECK (confidence IN ('low', 'medium', 'confirmed')),
    status          TEXT NOT NULL CHECK (status IN (
                        'candidate', 'needs_confirmation', 'actionable',
                        'dismissed', 'trial', 'measured', 'archived'
                    )),
    created_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS opportunity_evidence (
    id                TEXT PRIMARY KEY,
    opportunity_id    TEXT NOT NULL REFERENCES opportunities(id) ON DELETE CASCADE,
    observation_kind  TEXT NOT NULL,
    interval_ids_json TEXT NOT NULL,
    count             INTEGER NOT NULL CHECK (count >= 0),
    coverage_bps      INTEGER NOT NULL CHECK (coverage_bps >= 0 AND coverage_bps <= 10000),
    bounded_range     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shortcuts (
    id            TEXT PRIMARY KEY,
    app_id        TEXT NOT NULL REFERENCES app_profiles(id) ON DELETE CASCADE,
    version_range TEXT NOT NULL,
    platform      TEXT NOT NULL,
    layout        TEXT NOT NULL,
    action        TEXT NOT NULL,
    chord         TEXT NOT NULL,
    docs_url      TEXT NOT NULL,
    verified_at   TEXT NOT NULL,
    learned       INTEGER NOT NULL DEFAULT 0 CHECK (learned IN (0, 1))
);

CREATE TABLE IF NOT EXISTS user_tasks (
    id              TEXT PRIMARY KEY,
    title           TEXT NOT NULL,
    intent_category TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    archived        INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
);

CREATE TABLE IF NOT EXISTS feedback (
    opportunity_id TEXT PRIMARY KEY REFERENCES opportunities(id) ON DELETE CASCADE,
    verdict        TEXT NOT NULL CHECK (verdict IN ('useful', 'not_applicable', 'edit_hypothesis', 'dismiss')),
    note           TEXT,
    updated_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS trials (
    id             TEXT PRIMARY KEY,
    task_id        TEXT NOT NULL REFERENCES user_tasks(id) ON DELETE CASCADE,
    opportunity_id TEXT REFERENCES opportunities(id) ON DELETE SET NULL,
    baseline_ms    INTEGER NOT NULL CHECK (baseline_ms >= 0),
    alternative_ms INTEGER NOT NULL CHECK (alternative_ms >= 0),
    result         TEXT NOT NULL,
    comparable     INTEGER NOT NULL CHECK (comparable IN (0, 1)),
    created_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS plans (
    id         TEXT PRIMARY KEY,
    task_id    TEXT NOT NULL REFERENCES user_tasks(id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    plan_text  TEXT NOT NULL,
    risk       TEXT NOT NULL,
    status     TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS exports (
    id           TEXT PRIMARY KEY,
    format       TEXT NOT NULL CHECK (format IN ('markdown', 'json', 'csv')),
    payload_hash TEXT NOT NULL,
    consent_at   TEXT NOT NULL,
    kind         TEXT NOT NULL,
    status       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    typed_value TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS privacy_audit (
    id             TEXT PRIMARY KEY,
    action         TEXT NOT NULL,
    result         TEXT NOT NULL,
    timestamp      TEXT NOT NULL,
    policy_version TEXT NOT NULL
);

-- Índices obrigatórios (SPEC.md §9)
CREATE INDEX IF NOT EXISTS idx_sessions_consent_id        ON sessions(consent_id);
CREATE INDEX IF NOT EXISTS idx_sessions_state             ON sessions(state);
CREATE INDEX IF NOT EXISTS idx_consent_records_expires_at ON consent_records(expires_at);
CREATE INDEX IF NOT EXISTS idx_activity_session_id        ON activity_intervals(session_id);
CREATE INDEX IF NOT EXISTS idx_activity_start_ms          ON activity_intervals(start_ms);
CREATE INDEX IF NOT EXISTS idx_activity_state             ON activity_intervals(state);
CREATE INDEX IF NOT EXISTS idx_activity_app_id            ON activity_intervals(app_id);
CREATE INDEX IF NOT EXISTS idx_aggregates_session_id      ON session_aggregates(session_id);
CREATE INDEX IF NOT EXISTS idx_aggregates_app_id          ON session_aggregates(app_id);
CREATE INDEX IF NOT EXISTS idx_transitions_session_id     ON transition_pairs(session_id);
CREATE INDEX IF NOT EXISTS idx_opportunities_session_id   ON opportunities(session_id);
CREATE INDEX IF NOT EXISTS idx_opportunities_status       ON opportunities(status);
CREATE INDEX IF NOT EXISTS idx_evidence_opportunity_id    ON opportunity_evidence(opportunity_id);
CREATE INDEX IF NOT EXISTS idx_shortcuts_app_id           ON shortcuts(app_id);
