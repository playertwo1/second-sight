import { formatSessionStateLabel } from "./format";
import type { StoredSessionSummaryDto } from "../ipc/types";

export const FIXTURE_DEMO_SESSION_ID = "00000000-0000-4000-8000-0000000000d0";

export interface SessionSwitcherProps {
  sessions: StoredSessionSummaryDto[];
  selectedSessionId: string | null;
  busy?: boolean;
  onSelectSession: (sessionId: string | null) => void;
}

function formatSessionOptionLabel(session: StoredSessionSummaryDto, isLatest: boolean): string {
  const parsed = new Date(session.started_at);
  const dateLabel = Number.isNaN(parsed.getTime())
    ? session.started_at
    : parsed.toLocaleString("pt-BR", {
        dateStyle: "short",
        timeStyle: "short",
      });
  const demoTag = session.id === FIXTURE_DEMO_SESSION_ID ? " · Demo" : "";
  const latestTag = isLatest ? " (Mais recente)" : "";
  return `${dateLabel} · ${formatSessionStateLabel(session.state)}${demoTag}${latestTag}`;
}

export function SessionSwitcher({
  sessions,
  selectedSessionId,
  busy = false,
  onSelectSession,
}: SessionSwitcherProps) {
  if (sessions.length === 0) return null;

  const latestId = sessions[0]?.id ?? null;
  const activeId =
    selectedSessionId && sessions.some((s) => s.id === selectedSessionId)
      ? selectedSessionId
      : latestId;
  const currentIndex = sessions.findIndex((s) => s.id === activeId);
  const isViewingHistorical = Boolean(
    selectedSessionId && latestId && selectedSessionId !== latestId,
  );
  const canGoOlder = !busy && currentIndex >= 0 && currentIndex < sessions.length - 1;
  const canGoNewer = !busy && currentIndex > 0;
  const currentSession = currentIndex >= 0 ? sessions[currentIndex] : null;

  const handleSelectByIndex = (nextIndex: number) => {
    const target = sessions[nextIndex];
    if (!target) return;
    onSelectSession(nextIndex === 0 ? null : target.id);
  };

  return (
    <nav
      aria-label="Seletor de sessão histórica"
      data-testid="session-switcher"
      className="mica-panel flex flex-wrap items-center justify-between gap-3 rounded-xl px-4 py-2.5"
    >
      <div className="flex flex-wrap items-center gap-2">
        <span
          className="font-mono-tabular text-[11px] uppercase tracking-wider"
          style={{ color: "var(--text-3)" }}
        >
          Sessão exibida
        </span>
        {currentSession?.id === FIXTURE_DEMO_SESSION_ID && (
          <span
            data-testid="session-switcher-demo-badge"
            className="font-mono-tabular rounded-full px-2 py-0.5 text-[10.5px] font-medium"
            style={{
              backgroundColor: "var(--accent-soft)",
              color: "var(--accent)",
              border: "1px solid rgba(108, 140, 255, 0.45)",
            }}
          >
            Demo
          </span>
        )}
        {isViewingHistorical && (
          <span
            data-testid="session-switcher-historical-badge"
            className="font-mono-tabular rounded-full px-2 py-0.5 text-[10.5px] font-medium"
            style={{
              backgroundColor: "var(--warn-soft)",
              color: "var(--warn)",
              border: "1px solid rgba(229, 169, 59, 0.4)",
            }}
          >
            Histórico
          </span>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={!canGoOlder}
          onClick={() => handleSelectByIndex(currentIndex + 1)}
          aria-label="Sessão anterior"
          className="btn-secondary rounded-lg px-2.5 py-1.5 text-xs"
        >
          Anterior
        </button>

        <select
          aria-label="Selecionar sessão armazenada"
          data-testid="session-switcher-select"
          value={activeId ?? ""}
          disabled={busy}
          onChange={(e) => {
            const nextId = e.target.value;
            onSelectSession(!nextId || nextId === latestId ? null : nextId);
          }}
          className="font-mono-tabular min-w-[220px] rounded-lg px-2.5 py-1.5 text-xs"
          style={{
            backgroundColor: "var(--bg-root)",
            border: "1px solid var(--border-control)",
            color: "var(--text-1)",
          }}
        >
          {sessions.map((session, idx) => (
            <option key={session.id} value={session.id}>
              {formatSessionOptionLabel(session, idx === 0)}
            </option>
          ))}
        </select>

        <button
          type="button"
          disabled={!canGoNewer}
          onClick={() => handleSelectByIndex(currentIndex - 1)}
          aria-label="Próxima sessão"
          className="btn-secondary rounded-lg px-2.5 py-1.5 text-xs"
        >
          Próxima
        </button>

        {isViewingHistorical && (
          <button
            type="button"
            disabled={busy}
            onClick={() => onSelectSession(null)}
            className="btn-primary rounded-lg px-2.5 py-1.5 text-xs"
          >
            Mais recente
          </button>
        )}
      </div>
    </nav>
  );
}
