import { useMemo, useRef, useState } from "react";
import {
  activityStateLabel,
  formatDurationMs,
  formatOffsetClock,
  friendlyAppMeta,
  qualityLabel,
} from "../components/format";
import { handleRovingKeyDown } from "../components/rovingFocus";
import { SessionSwitcher } from "../components/SessionSwitcher";
import type { ActivityState, IntervalDto, StoredSessionSummaryDto } from "../ipc/types";

interface ActivityPageProps {
  intervals: IntervalDto[];
  dataSource: string;
  storedSessions?: StoredSessionSummaryDto[];
  selectedSessionId?: string | null;
  busyAction: boolean;
  onLoadDemo: () => void;
  onSelectSession?: (sessionId: string | null) => void;
}

type StateFilter = "all" | ActivityState;

type LaneKind = "app" | "idle" | "unobserved";

const FILTER_TABS: Array<{ id: StateFilter; label: string }> = [
  { id: "all", label: "Todos" },
  { id: "active", label: "Ativo" },
  { id: "idle", label: "Ocioso" },
  { id: "unobserved", label: "Não observado" },
];

export function ActivityPage({
  intervals,
  dataSource,
  storedSessions = [],
  selectedSessionId = null,
  busyAction,
  onLoadDemo,
  onSelectSession,
}: ActivityPageProps) {
  const [filter, setFilter] = useState<StateFilter>("all");
  const [scrubberMs, setScrubberMs] = useState<number>(0);
  const filterTabRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const bounds = useMemo(() => {
    if (intervals.length === 0) return { min: 0, max: 1, span: 1 };
    const min = intervals[0].start_ms;
    const max = intervals[intervals.length - 1].end_ms;
    return { min, max, span: Math.max(1, max - min) };
  }, [intervals]);

  const clampedScrubber = Math.min(bounds.max, Math.max(bounds.min, scrubberMs || bounds.min));

  const hoveredInterval = useMemo(() => {
    if (intervals.length === 0) return null;
    return (
      intervals.find((i) => clampedScrubber >= i.start_ms && clampedScrubber < i.end_ms) ??
      intervals[intervals.length - 1]
    );
  }, [clampedScrubber, intervals]);

  const filteredIntervals = useMemo(() => {
    if (filter === "all") return intervals;
    return intervals.filter((i) => i.state === filter);
  }, [filter, intervals]);

  const lanes = useMemo(() => {
    const appLanes = new Map<string, { label: string; items: IntervalDto[]; kind: LaneKind }>();
    for (const item of intervals) {
      if (item.state === "unobserved") {
        const key = "__unobserved__";
        const current = appLanes.get(key) ?? {
          label: "Intervalo não observado",
          items: [],
          kind: "unobserved" as const,
        };
        current.items.push(item);
        appLanes.set(key, current);
      } else if (item.state === "idle" && item.app_key === null) {
        const key = "__idle__";
        const current = appLanes.get(key) ?? {
          label: "Ocioso",
          items: [],
          kind: "idle" as const,
        };
        current.items.push(item);
        appLanes.set(key, current);
      } else if (item.app_key) {
        const key = item.app_key;
        const label = item.app_label ?? friendlyAppMeta(item.app_key).label;
        const current = appLanes.get(key) ?? { label, items: [], kind: "app" as const };
        current.items.push(item);
        appLanes.set(key, current);
      }
    }
    return Array.from(appLanes.entries()).map(([key, value]) => ({ key, ...value }));
  }, [intervals]);

  return (
    <div className="space-y-5">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-widest" style={{ color: "var(--text-3)" }}>
            Tela 04 · Linha do tempo limpa
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Atividade observada
          </h1>
          <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
            Zero miniaturas, zero títulos de janela, zero URLs ou caminhos. Lacunas bloqueadas são anônimas.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div
            role="tablist"
            aria-label="Filtrar intervalos por estado"
            className="inline-flex rounded-lg p-1"
            style={{ backgroundColor: "var(--bg-surface)", border: "1px solid var(--border-control)" }}
          >
            {FILTER_TABS.map((opt, idx) => {
              const selected = filter === opt.id;
              return (
                <button
                  key={opt.id}
                  ref={(el) => {
                    filterTabRefs.current[idx] = el;
                  }}
                  id={`activity-tab-${opt.id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls="activity-intervals-panel"
                  tabIndex={selected ? 0 : -1}
                  onClick={() => setFilter(opt.id)}
                  onKeyDown={(e) =>
                    handleRovingKeyDown(e, {
                      items: FILTER_TABS,
                      currentIndex: idx,
                      orientation: "horizontal",
                      onSelect: (nextOpt) => setFilter(nextOpt.id),
                      itemRefs: filterTabRefs,
                    })
                  }
                  className="min-h-[28px] rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors"
                  style={{
                    backgroundColor: selected ? "var(--bg-surface-2)" : "transparent",
                    color: selected ? "var(--text-1)" : "var(--text-2)",
                    border: selected
                      ? "1px solid var(--border-control)"
                      : "1px solid transparent",
                  }}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          <button type="button" disabled={busyAction} onClick={onLoadDemo} className="btn-secondary rounded-lg px-3 py-1.5 text-xs">
            {intervals.length > 0 ? "Recarregar demo" : "Carregar demonstração"}
          </button>
        </div>
      </header>

      {onSelectSession && storedSessions.length > 0 && (
        <SessionSwitcher
          sessions={storedSessions}
          selectedSessionId={selectedSessionId}
          busy={busyAction}
          onSelectSession={onSelectSession}
        />
      )}

      {dataSource === "fixture_demo" && intervals.length > 0 && (
        <div
          role="status"
          data-testid="activity-demo-banner"
          className="flex items-center justify-between gap-3 rounded-xl px-4 py-2.5 text-xs"
          style={{
            backgroundColor: "var(--accent-soft)",
            border: "1px solid rgba(108, 140, 255, 0.35)",
            color: "var(--text-1)",
          }}
        >
          <span>Dados sintéticos de demonstração — nenhuma coleta real ativa</span>
        </div>
      )}

      {intervals.length === 0 ? (
        <section className="mica-panel rounded-2xl p-8 text-center">
          <p className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
            Nenhum intervalo registrado
          </p>
          <p className="mx-auto mt-1.5 max-w-md text-xs" style={{ color: "var(--text-2)" }}>
            Carregue a demonstração sintética local para inspecionar as swimlanes, o scrubber com tooltip
            redigido e a tabela limpa de intervalos.
          </p>
          <button type="button" disabled={busyAction} onClick={onLoadDemo} className="btn-primary mt-5 rounded-lg px-4 py-2 text-xs">
            Carregar demonstração sintética
          </button>
        </section>
      ) : (
        <>
          {/* Swimlanes + scrubber interativo */}
          <section className="mica-panel rounded-2xl p-5" aria-label="Swimlanes por aplicativo permitido">
            <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                  Swimlanes por aplicativo
                </h2>
                <p className="text-xs" style={{ color: "var(--text-2)" }}>
                  Use o controle deslizante para inspecionar cada bloco sem expor conteúdo.
                </p>
              </div>

              {hoveredInterval && (
                <div
                  data-testid="activity-scrubber-tooltip"
                  className="font-mono-tabular rounded-lg px-3 py-1.5 text-xs"
                  style={{
                    backgroundColor: "var(--bg-surface-2)",
                    border: "1px solid var(--border-strong)",
                    color: "var(--text-1)",
                  }}
                >
                  {hoveredInterval.state === "unobserved"
                    ? "Intervalo não observado"
                    : hoveredInterval.app_label ?? "Ocioso"}{" "}
                  · {activityStateLabel(hoveredInterval.state)} ·{" "}
                  {formatDurationMs(hoveredInterval.duration_ms)}
                </div>
              )}
            </div>

            <div className="space-y-2.5">
              {lanes.map((lane) => (
                <div
                  key={lane.key}
                  data-lane-kind={lane.kind}
                  className="grid grid-cols-1 items-center gap-2 sm:grid-cols-12 sm:gap-3"
                >
                  <div
                    className="truncate text-xs font-medium sm:col-span-3"
                    style={{
                      color:
                        lane.kind === "unobserved"
                          ? "var(--text-3)"
                          : lane.kind === "idle"
                            ? "var(--warn)"
                            : "var(--text-1)",
                    }}
                  >
                    {lane.label}
                  </div>
                  <div
                    className="relative h-7 overflow-hidden rounded-md sm:col-span-9"
                    style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border)" }}
                  >
                    {lane.items.map((item) => {
                      const leftPct = ((item.start_ms - bounds.min) / bounds.span) * 100;
                      const widthPct = Math.max(0.8, (item.duration_ms / bounds.span) * 100);
                      const isUnobs = item.state === "unobserved";
                      const isIdle = item.state === "idle";
                      return (
                        <div
                          key={item.id}
                          title={`${isUnobs ? "Intervalo não observado" : isIdle ? item.app_label ?? "Ocioso" : item.app_label ?? "Ativo"} · ${formatDurationMs(item.duration_ms)}`}
                          className={isUnobs ? "unobserved-hatch absolute top-0.5 bottom-0.5 rounded-sm" : "absolute top-0.5 bottom-0.5 rounded-sm"}
                          style={{
                            left: `${leftPct}%`,
                            width: `${widthPct}%`,
                            backgroundColor: isUnobs
                              ? undefined
                              : isIdle
                                ? "rgba(229, 169, 59, 0.58)"
                                : "rgba(108, 140, 255, 0.62)",
                            border: isIdle ? "1px solid rgba(229, 169, 59, 0.78)" : undefined,
                          }}
                        />
                      );
                    })}
                    {/* Marcador do scrubber */}
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute top-0 bottom-0 w-px"
                      style={{
                        left: `${((clampedScrubber - bounds.min) / bounds.span) * 100}%`,
                        backgroundColor: "var(--text-1)",
                        opacity: 0.75,
                      }}
                    />
                  </div>
                </div>
              ))}
            </div>

            <div className="mt-4 flex items-center gap-3">
              <span className="font-mono-tabular text-[11px]" style={{ color: "var(--text-3)" }}>
                {formatOffsetClock(bounds.min)}
              </span>
              <input
                type="range"
                aria-label="Scrubber da linha do tempo"
                min={bounds.min}
                max={bounds.max}
                step={1000}
                value={clampedScrubber}
                onChange={(e) => setScrubberMs(Number(e.target.value))}
                className="flex-1 accent-[#6C8CFF]"
              />
              <span className="font-mono-tabular text-[11px]" style={{ color: "var(--text-3)" }}>
                {formatOffsetClock(bounds.max)}
              </span>
            </div>

            <div className="mt-3 flex flex-wrap gap-4 text-[11px]" style={{ color: "var(--text-2)" }}>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-2.5 w-2.5 rounded-sm" style={{ backgroundColor: "rgba(108, 140, 255, 0.62)" }} />
                Ativo (app permitido)
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span
                  className="h-2.5 w-2.5 rounded-sm"
                  style={{ backgroundColor: "rgba(229, 169, 59, 0.58)", border: "1px solid rgba(229, 169, 59, 0.78)" }}
                />
                Ocioso
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="unobserved-hatch h-2.5 w-2.5 rounded-sm" />
                Intervalo não observado
              </span>
            </div>
          </section>

          {/* Tabela limpa estritamente sem títulos, URLs, caminhos ou miniaturas */}
          <section
            id="activity-intervals-panel"
            role="tabpanel"
            aria-labelledby={`activity-tab-${filter}`}
            className="mica-panel overflow-hidden rounded-2xl"
          >
            <div className="px-5 py-3.5" style={{ borderBottom: "1px solid var(--border)" }}>
              <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                Intervalos registrados ({filteredIntervals.length})
              </h2>
            </div>
            <div className="overflow-x-auto">
              <table className="w-full border-collapse text-left text-xs">
                <thead>
                  <tr style={{ backgroundColor: "var(--bg-root)", color: "var(--text-3)", borderBottom: "1px solid var(--border)" }}>
                    <th className="px-4 py-2.5 font-medium">Início</th>
                    <th className="px-4 py-2.5 font-medium">Fim</th>
                    <th className="px-4 py-2.5 font-medium">Duração</th>
                    <th className="px-4 py-2.5 font-medium">Aplicativo</th>
                    <th className="px-4 py-2.5 font-medium">Estado</th>
                    <th className="px-4 py-2.5 font-medium">Qualidade</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredIntervals.map((interval) => (
                    <tr
                      key={interval.id}
                      style={{ borderBottom: "1px solid var(--border)", color: "var(--text-1)" }}
                    >
                      <td className="font-mono-tabular px-4 py-2.5" style={{ color: "var(--text-2)" }}>
                        {formatOffsetClock(interval.start_ms)}
                      </td>
                      <td className="font-mono-tabular px-4 py-2.5" style={{ color: "var(--text-2)" }}>
                        {formatOffsetClock(interval.end_ms)}
                      </td>
                      <td className="font-mono-tabular px-4 py-2.5">
                        {formatDurationMs(interval.duration_ms)}
                      </td>
                      <td
                        className="px-4 py-2.5 font-medium"
                        style={{
                          color:
                            interval.state === "unobserved"
                              ? "var(--text-3)"
                              : interval.state === "idle"
                                ? "var(--warn)"
                                : "var(--text-1)",
                        }}
                      >
                        {interval.state === "unobserved"
                          ? "Intervalo não observado"
                          : interval.state === "idle"
                            ? interval.app_label ?? "Ocioso"
                            : interval.app_label ?? "—"}
                      </td>
                      <td className="px-4 py-2.5" style={{ color: interval.state === "active" ? "var(--ok)" : interval.state === "idle" ? "var(--warn)" : "var(--text-2)" }}>
                        {activityStateLabel(interval.state)}
                      </td>
                      <td className="px-4 py-2.5" style={{ color: "var(--text-2)" }}>
                        {qualityLabel(interval.quality)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        </>
      )}
    </div>
  );
}