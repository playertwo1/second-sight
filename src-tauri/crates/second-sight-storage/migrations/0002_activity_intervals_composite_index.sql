-- Second Sight — Migração v2: índice composto de cobertura e triggers de não sobreposição O(log N).
-- Substitui a varredura O(N) por sessão por busca binária do predecessor imediato
-- usando idx_activity_session_start_end e elimina sort temporário em list_intervals.

CREATE INDEX IF NOT EXISTS idx_activity_session_start_end
    ON activity_intervals(session_id, start_ms, end_ms);

DROP TRIGGER IF EXISTS trg_activity_intervals_no_overlap_insert;

CREATE TRIGGER trg_activity_intervals_no_overlap_insert
BEFORE INSERT ON activity_intervals
BEGIN
    SELECT RAISE(ABORT, 'overlapping_interval')
    WHERE (
        SELECT end_ms
        FROM activity_intervals
        WHERE session_id = NEW.session_id
          AND start_ms < NEW.end_ms
        ORDER BY start_ms DESC
        LIMIT 1
    ) > NEW.start_ms;
END;

DROP TRIGGER IF EXISTS trg_activity_intervals_no_overlap_update;

CREATE TRIGGER trg_activity_intervals_no_overlap_update
BEFORE UPDATE OF session_id, start_ms, end_ms ON activity_intervals
BEGIN
    SELECT RAISE(ABORT, 'overlapping_interval')
    WHERE (
        SELECT end_ms
        FROM activity_intervals
        WHERE session_id = NEW.session_id
          AND id <> NEW.id
          AND start_ms < NEW.end_ms
        ORDER BY start_ms DESC
        LIMIT 1
    ) > NEW.start_ms;
END;
