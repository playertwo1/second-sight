-- Second Sight — Migração v3 (índice descendente em privacy_audit.timestamp)
-- Elimina ordenação via temp B-tree em list_privacy_audit_recent / list_privacy_audit.

CREATE INDEX IF NOT EXISTS idx_privacy_audit_timestamp
    ON privacy_audit(timestamp DESC);
