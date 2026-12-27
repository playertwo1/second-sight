import { memo, useMemo, useState } from "react";
import {
  formatCountdown,
  formatDurationMs,
  formatDurationShort,
  friendlyAppMeta,
  sessionStateMeta,
} from "../components/format";
import { SessionSwitcher } from "../components/SessionSwitcher";
import { StatusBadge } from "../components/StatusBadge";
import { coalesceTimelineBlocks, MAX_TIMELINE_BLOCKS } from "../components/timeline";
import type {
  DashboardSummaryDto,
  IntervalDto,
  ScreenId,
  SessionSnapshot,
  StoredSessionSummaryDto,
  TrayStatusDto,
} from "../ipc/types";

interface DashboardPageProps {
  snapshot: SessionSnapshot;
  trayStatus: TrayStatusDto;
  backendUnavailable?: boolean;
  summary: DashboardSummaryDto;
  intervals: IntervalDto[];
  storedSessions?: StoredSessionSummaryDto[];
  selectedSessionId?: string | null;
  busyAction: boolean;
  onNavigate: (screen: ScreenId) => void;
  onLoadDemo: () => void;
  onSelectSession?: (sessionId: string | null) => void;
  onPause: () => void;
  onResume: () => void;
  onStop: () => void;
}

const APP_COLORS = ["#6C8CFF", "#38C985", "#9B8CFF", "#E5A93B", "#56B6C2", "#9298A6"];

const DashboardMiniTimeline = memo(function DashboardMiniTimeline({
  intervals,
  onNavigate,
}: {
  intervals: IntervalDto[];
  onNavigate: (screen: ScreenId) => void;
}) {
  const { totalIntervalSpan, blocks } = useMemo(() => {
    if (intervals.length === 0) {
      return { totalIntervalSpan: 1, blocks: [] };
    }
    const min = intervals[0].start_ms;
    const max = intervals[intervals.length - 1].end_ms;
    return {
      totalIntervalSpan: Math.max(1, max - min),
      blocks: coalesceTimelineBlocks(intervals, min, max, MAX_TIMELINE_BLOCKS),
    };
  }, [intervals]);

  return (
    <section className="mica-panel flex flex-col justify-between rounded-2xl p-5 lg:col-span-6" aria-label="Mini linha do tempo">
      <div>
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Mini-timeline de intervalos
            </h2>
            <p className="text-xs" style={{ color: "var(--text-2)" }}>
              Lacunas hachuradas representam períodos bloqueados sem identificação.
            </p>
          </div>
          <button type="button" onClick={() => onNavigate("activity")} className="btn-secondary rounded-lg px-2.5 py-1 text-xs">
            Ver atividade
          </button>
        </div>
        <div className="mt-5 flex h-10 w-full overflow-hidden rounded-lg" style={{ border: "1px solid var(--border)" }}>
          {blocks.map((block) => {
            const widthPct = (block.duration_ms / totalIntervalSpan) * 100;
            const isUnobserved = block.state === "unobserved";
            const isIdle = block.state === "idle";
            const blockLabel = isUnobserved
              ? "Intervalo não observado"
              : isIdle
                ? block.app_label
                  ? `${block.app_label} (Ocioso)`
                  : "Ocioso"
                : block.app_label ?? "Ativo";
            const titleSuffix = block.count > 1 ? ` (${block.count} intervalos)` : "";
            return (
              <div
                key={block.id}
                data-testid="dashboard-mini-timeline-block"
                data-state={block.state}
                title={`${blockLabel} · ${formatDurationMs(block.duration_ms)}${titleSuffix}`}
                className={isUnobserved ? "unobserved-hatch h-full" : "h-full"}
                style={{
                  width: `${widthPct}%`,
                  backgroundColor: isUnobserved
                    ? undefined
                    : isIdle
                      ? "rgba(229, 169, 59, 0.58)"
                      : "rgba(108, 140, 255, 0.52)",
                  borderRight: "1px solid rgba(10, 11, 13, 0.7)",
                }}
              />
            );
          })}
        </div>
        <div className="mt-3 flex flex-wrap gap-4 text-[11px]" style={{ color: "var(--text-2)" }}>
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-sm" style={{ backgroundColor: "rgba(108, 140, 255, 0.52)" }} />
            Ativo (app permitido)
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2.5 w-2.5 rounded-sm" style={{ backgroundColor: "rgba(229, 169, 59, 0.58)", border: "1px solid rgba(229, 169, 59, 0.75)" }} />
            Ocioso
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="unobserved-hatch h-2.5 w-2.5 rounded-sm" />
            Intervalo não observado
          </span>
        </div>
      </div>
      <p className="mt-4 text-[11px]" style={{ color: "var(--text-3)" }}>
        Trocas de aplicativo não são perda por si só. Nenhum título de janela, URL ou caminho foi coletado.
      </p>
    </section>
  );
});

export const DashboardPage = memo(function DashboardPage({
  snapshot,
  trayStatus,
  backendUnavailable = false,
  summary,
  intervals,
  storedSessions = [],
  selectedSessionId = null,
  busyAction,
  onNavigate,
  onLoadDemo,
  onSelectSession,
  onPause,
  onResume,
  onStop,
}: DashboardPageProps) {
  const [hoveredBucket, setHoveredBucket] = useState<number | null>(null);
  const meta = sessionStateMeta(snapshot.state);
  const hasData = summary.total_ms > 0;
  const isActive = !backendUnavailable && snapshot.state === "ACTIVE_METADATA";
  const isPaused = !backendUnavailable && snapshot.state === "PAUSED";

  const plannedSeconds = Math.max(1, Math.round((snapshot.planned_ms || 3600_000) / 1000));
  const ringProgress =
    isActive || isPaused ? Math.min(1, Math.max(0, trayStatus.remaining_seconds / plannedSeconds)) : 0;
  const ringRadius = 46;
  const ringCirc = 2 * Math.PI * ringRadius;
  const ringOffset = ringCirc * (1 - ringProgress);

  const areaPaths = useMemo(() => {
    const buckets = summary.rhythm_buckets;
    if (buckets.length === 0) return { line: "", area: "", points: [] as Array<{ x: number; y: number }> };
    const w = 520;
    const h = 148;
    const padX = 16;
    const padY = 18;
    const maxVal = Math.max(1, ...buckets.map((b) => b.active_ms + b.idle_ms + b.unobserved_ms));
    const stepX = buckets.length > 1 ? (w - padX * 2) / (buckets.length - 1) : 0;
    const points = buckets.map((b, idx) => {
      const x = padX + idx * stepX;
      const y = h - padY - (b.active_ms / maxVal) * (h - padY * 2);
      return { x, y };
    });
    const line = points.map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(" ");
    const baseY = h - padY;
    const area = `${line} L ${points[points.length - 1].x.toFixed(1)} ${baseY} L ${points[0].x.toFixed(1)} ${baseY} Z`;
    return { line, area, points };
  }, [summary.rhythm_buckets]);

  const donutSegments = useMemo(() => {
    const items = summary.app_breakdown;
    const total = items.reduce((acc, item) => acc + item.active_ms, 0);
    if (total === 0) return [];
    const r = 42;
    const circ = 2 * Math.PI * r;
    let offset = 0;
    return items.slice(0, 6).map((item, idx) => {
      const len = (item.active_ms / total) * circ;
      const seg = {
        key: item.app_key,
        color: APP_COLORS[idx % APP_COLORS.length],
        dashArray: `${len} ${circ - len}`,
        dashOffset: -offset,
      };
      offset += len;
      return seg;
    });
  }, [summary.app_breakdown]);

  return (
    <div className="space-y-5">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-widest" style={{ color: "var(--text-3)" }}>
            Visão geral
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Ritmo da sessão
          </h1>
          <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
            {summary.data_source === "fixture_demo"
              ? "Exibindo cenário sintético controlado sobre aplicativos permitidos."
              : "Resumo de tempo observado e cobertura — somente metadados locais."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <StatusBadge
            state={snapshot.state}
            unknown={backendUnavailable}
            testId="dashboard-state-badge"
          />
          <button type="button" disabled={busyAction} onClick={onLoadDemo} className="btn-secondary rounded-lg px-3 py-1.5 text-xs">
            {hasData ? "Recarregar demo" : "Carregar demonstração"}
          </button>
          <button type="button" onClick={() => onNavigate("session")} className="btn-primary rounded-lg px-3.5 py-1.5 text-xs">
            Nova sessão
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

      <section aria-label="Métricas resumidas da sessão" className="mica-panel grid grid-cols-2 overflow-hidden rounded-2xl md:grid-cols-5">
        {[
          { label: "Tempo ativo", value: formatDurationMs(summary.active_ms), sub: "Apps autorizados", color: "var(--ok)" },
          { label: "Tempo ocioso", value: formatDurationMs(summary.idle_ms), sub: "Pausas naturais", color: "var(--warn)" },
          { label: "Não observado", value: formatDurationMs(summary.unobserved_ms), sub: "Lacunas anônimas", color: "var(--text-2)" },
          { label: "Cobertura", value: `${summary.coverage_pct}%`, sub: "Do período da sessão", color: "var(--accent)" },
          { label: "Transições", value: String(summary.transitions), sub: "Não são perda por si só", color: "var(--text-1)" },
        ].map((metric, idx) => (
          <div
            key={metric.label}
            className="p-4"
            style={{
              borderLeft: idx > 0 ? "1px solid var(--border)" : "none",
              borderTop: idx >= 2 ? "1px solid var(--border)" : "none",
            }}
          >
            <p className="text-[11px] font-medium uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
              {metric.label}
            </p>
            <p className="font-mono-tabular mt-1.5 text-xl font-semibold" style={{ color: metric.color }}>
              {metric.value}
            </p>
            <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-2)" }}>
              {metric.sub}
            </p>
          </div>
        ))}
      </section>

      {!hasData ? (
        <section className="mica-panel rounded-2xl p-8 text-center">
          <p className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
            Nenhum dado de sessão registrado ainda
          </p>
          <p className="mx-auto mt-1.5 max-w-md text-xs" style={{ color: "var(--text-2)" }}>
            Enquanto o estado estiver em OFF, nada é coletado. Configure uma nova sessão com escopo
            explícito ou carregue uma demonstração sintética local para inspecionar os gráficos.
          </p>
          <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
            <button type="button" onClick={onLoadDemo} disabled={busyAction} className="btn-primary rounded-lg px-4 py-2 text-xs">
              Carregar demonstração sintética
            </button>
            <button type="button" onClick={() => onNavigate("session")} className="btn-secondary rounded-lg px-4 py-2 text-xs">
              Configurar nova sessão
            </button>
          </div>
        </section>
      ) : (
        <div className="grid gap-5 lg:grid-cols-12">
          <section className="mica-panel rounded-2xl p-5 lg:col-span-8" aria-label="Gráfico de ritmo observado">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                  Ritmo de atividade autorizada
                </h2>
                <p className="text-xs" style={{ color: "var(--text-2)" }}>
                  Distribuição temporal em 12 blocos — sem julgamento ou pontuação.
                </p>
              </div>
              {hoveredBucket !== null && summary.rhythm_buckets[hoveredBucket] && (
                <div
                  className="font-mono-tabular rounded-md px-2.5 py-1 text-[11px]"
                  style={{ backgroundColor: "var(--bg-surface-2)", border: "1px solid var(--border-strong)", color: "var(--text-1)" }}
                >
                  {summary.rhythm_buckets[hoveredBucket].label} · Ativo{" "}
                  {formatDurationShort(summary.rhythm_buckets[hoveredBucket].active_ms)} · Não obs.{" "}
                  {formatDurationShort(summary.rhythm_buckets[hoveredBucket].unobserved_ms)}
                </div>
              )}
            </div>

            <div className="mt-3">
              <svg viewBox="0 0 520 156" className="h-auto w-full" role="img" aria-label="Gráfico de área de ritmo">
                <defs>
                  <linearGradient id="accentArea" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stopColor="#6C8CFF" stopOpacity="0.34" />
                    <stop offset="100%" stopColor="#6C8CFF" stopOpacity="0.02" />
                  </linearGradient>
                </defs>
                {[0.25, 0.5, 0.75].map((tick) => (
                  <line key={tick} x1="16" y1={18 + tick * 112} x2="504" y2={18 + tick * 112} stroke="rgba(255,255,255,0.06)" strokeDasharray="3 3" />
                ))}
                {areaPaths.area && <path d={areaPaths.area} fill="url(#accentArea)" />}
                {areaPaths.line && <path d={areaPaths.line} fill="none" stroke="#6C8CFF" strokeWidth="2" />}
                {areaPaths.points.map((pt, idx) => (
                  <g key={idx}>
                    <circle
                      cx={pt.x}
                      cy={pt.y}
                      r={hoveredBucket === idx ? 5 : 3}
                      fill={hoveredBucket === idx ? "#F2F3F5" : "#6C8CFF"}
                      stroke="#0A0B0D"
                      strokeWidth="1.5"
                      role="img"
                      tabIndex={0}
                      aria-label={`Bloco ${summary.rhythm_buckets[idx]?.label}: ${formatDurationMs(summary.rhythm_buckets[idx]?.active_ms ?? 0)} ativo`}
                      onMouseEnter={() => setHoveredBucket(idx)}
                      onMouseLeave={() => setHoveredBucket(null)}
                      onFocus={() => setHoveredBucket(idx)}
                      onBlur={() => setHoveredBucket(null)}
                    />
                    {idx % 2 === 0 && (
                      <text x={pt.x} y="148" textAnchor="middle" fill="#8E99AD" fontSize="10">
                        {summary.rhythm_buckets[idx]?.label}
                      </text>
                    )}
                  </g>
                ))}
              </svg>
            </div>
          </section>

          <section className="mica-panel flex flex-col items-center justify-between rounded-2xl p-5 lg:col-span-4">
            <div className="w-full text-left">
              <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                Relógio da sessão
              </h2>
              <p className="text-xs" style={{ color: "var(--text-2)" }}>
                Sincronizado com o System Tray
              </p>
            </div>

            <div className="relative my-3 flex h-32 w-32 items-center justify-center">
              <svg viewBox="0 0 112 112" className="h-full w-full -rotate-90" aria-hidden="true">
                <circle cx="56" cy="56" r={ringRadius} fill="none" stroke="rgba(255,255,255,0.07)" strokeWidth="8" />
                <circle
                  cx="56"
                  cy="56"
                  r={ringRadius}
                  fill="none"
                  stroke={backendUnavailable ? "#E56B6F" : isActive ? "#38C985" : isPaused ? "#E5A93B" : "#8E99AD"}
                  strokeWidth="8"
                  strokeLinecap="round"
                  strokeDasharray={ringCirc}
                  strokeDashoffset={backendUnavailable ? ringCirc : ringOffset}
                />
              </svg>
              <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
                <span
                  data-testid="dashboard-clock-value"
                  className="font-mono-tabular text-sm font-semibold"
                  style={{ color: backendUnavailable ? "var(--danger)" : "var(--text-1)" }}
                >
                  {backendUnavailable
                    ? "Indisponível"
                    : isActive || isPaused
                      ? formatCountdown(trayStatus.remaining_seconds)
                      : meta.shortLabel}
                </span>
                <span className="text-[10.5px]" style={{ color: backendUnavailable ? "var(--danger)" : "var(--text-3)" }}>
                  {backendUnavailable
                    ? "Estado desconhecido"
                    : isActive
                      ? "restante"
                      : isPaused
                        ? "pausada"
                        : "sem sessão"}
                </span>
              </div>
            </div>
            {backendUnavailable && (
              <p className="mb-3 text-center text-[11px] font-medium" style={{ color: "var(--danger)" }}>
                Estado desconhecido — Backend indisponível
              </p>
            )}

            <div className="flex w-full gap-2">
              {isActive && (
                <button type="button" disabled={busyAction} onClick={onPause} className="btn-secondary flex-1 rounded-lg py-1.5 text-xs">
                  Pausar
                </button>
              )}
              {isPaused && (
                <button type="button" disabled={busyAction} onClick={onResume} className="btn-primary flex-1 rounded-lg py-1.5 text-xs">
                  Retomar
                </button>
              )}
              {isActive || isPaused ? (
                <button type="button" disabled={busyAction} onClick={onStop} className="btn-danger-outline flex-1 rounded-lg py-1.5 text-xs">
                  Encerrar
                </button>
              ) : (
                <button type="button" onClick={() => onNavigate("session")} className="btn-primary w-full rounded-lg py-1.5 text-xs">
                  Iniciar sessão
                </button>
              )}
            </div>
          </section>

          <section className="mica-panel rounded-2xl p-5 lg:col-span-6" aria-label="Distribuição por aplicativo permitido">
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Distribuição por app permitido
            </h2>
            <p className="text-xs" style={{ color: "var(--text-2)" }}>
              Apenas aplicativos da allowlist aparecem aqui.
            </p>
            <div className="mt-4 flex flex-col items-center gap-5 sm:flex-row">
              <svg viewBox="0 0 112 112" className="h-32 w-32 shrink-0 -rotate-90" role="img" aria-label="Donut de distribuição por aplicativo">
                <circle cx="56" cy="56" r="42" fill="none" stroke="rgba(255,255,255,0.06)" strokeWidth="14" />
                {donutSegments.map((seg) => (
                  <circle key={seg.key} cx="56" cy="56" r="42" fill="none" stroke={seg.color} strokeWidth="14" strokeDasharray={seg.dashArray} strokeDashoffset={seg.dashOffset} />
                ))}
              </svg>
              <ul className="w-full space-y-2">
                {summary.app_breakdown.map((app, idx) => {
                  const appMeta = friendlyAppMeta(app.app_key);
                  return (
                    <li key={app.app_id} className="flex items-center justify-between gap-3 text-xs">
                      <div className="flex min-w-0 items-center gap-2">
                        <span aria-hidden="true" className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ backgroundColor: APP_COLORS[idx % APP_COLORS.length] }} />
                        <span aria-hidden="true" className="font-mono-tabular flex h-5 w-5 shrink-0 items-center justify-center rounded text-[9px] font-semibold" style={{ backgroundColor: "var(--bg-surface-2)", color: "var(--text-2)", border: "1px solid var(--border)" }}>
                          {appMeta.monogram}
                        </span>
                        <span className="truncate font-medium" style={{ color: "var(--text-1)" }}>
                          {app.label}
                        </span>
                      </div>
                      <span className="font-mono-tabular shrink-0" style={{ color: "var(--text-2)" }}>
                        {formatDurationShort(app.active_ms)} · {app.share_pct}%
                      </span>
                    </li>
                  );
                })}
              </ul>
            </div>
          </section>

          <DashboardMiniTimeline intervals={intervals} onNavigate={onNavigate} />
        </div>
      )}
    </div>
  );
});