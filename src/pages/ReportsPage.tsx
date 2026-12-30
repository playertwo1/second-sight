import { useEffect, useMemo, useRef, useState } from "react";
import { formatSessionOptionLabel, parseIpcError } from "../components/format";
import { handleRovingKeyDown } from "../components/rovingFocus";
import { FIXTURE_DEMO_SESSION_ID } from "../components/SessionSwitcher";
import {
  fallbackDocumentsFilePath,
  isNativeFileDialogAvailable,
  pickSaveFile,
  resolveDefaultDocumentsFile,
} from "../ipc/fileDialog";
import type {
  ExportFormat,
  ExportPreviewDto,
  ExportReceiptDto,
  StoredSessionSummaryDto,
  WeeklyReportKpisDto,
} from "../ipc/types";

interface ReportsPageProps {
  kpis: WeeklyReportKpisDto;
  storedSessions?: StoredSessionSummaryDto[];
  selectedSessionId?: string | null;
  exportPreview: ExportPreviewDto | null;
  exportReceipt: ExportReceiptDto | null;
  defaultIncludePlans?: boolean;
  busyAction: boolean;
  onGeneratePreview: (
    format: ExportFormat,
    destination: string,
    includePlans: boolean,
    sessionIds?: string[] | null,
  ) => Promise<void>;
  onInvalidatePreview?: () => void;
  onConfirmExport: (previewId: string) => Promise<void>;
  onClearPreview?: () => void;
  onLoadDemo: () => void;
}

const DEFAULT_EXPORT_FILENAME = "second-sight-relatorio.md";
const DEFAULT_EXPORT_DESTINATION = fallbackDocumentsFilePath(DEFAULT_EXPORT_FILENAME);

function buildExportFilters(activeFormat: ExportFormat) {
  const all = [
    { format: "markdown" as const, name: "Markdown", extensions: ["md"] },
    { format: "json" as const, name: "JSON", extensions: ["json"] },
    { format: "csv" as const, name: "CSV", extensions: ["csv"] },
  ];
  const prioritized = [
    ...all.filter((f) => f.format === activeFormat),
    ...all.filter((f) => f.format !== activeFormat),
  ];
  return prioritized.map(({ name, extensions }) => ({ name, extensions }));
}

function inferExportFormatFromPath(path: string): ExportFormat | null {
  const lower = path.trim().toLowerCase();
  if (lower.endsWith(".json")) return "json";
  if (lower.endsWith(".csv")) return "csv";
  if (lower.endsWith(".md") || lower.endsWith(".markdown")) return "markdown";
  return null;
}

function formatExtension(format: ExportFormat): string {
  return format === "markdown" ? ".md" : `.${format}`;
}

function replaceDestinationExtension(current: string, format: ExportFormat): string {
  const nextExt = formatExtension(format);
  const trimmed = current.trim();
  if (!trimmed) {
    return `C:\\Users\\Public\\Documents\\second-sight-relatorio${nextExt}`;
  }
  if (/\.(md|markdown|json|csv)$/i.test(trimmed)) {
    return trimmed.replace(/\.(md|markdown|json|csv)$/i, nextExt);
  }
  return `${trimmed}${nextExt}`;
}

function formatDurationMinutes(ms: number): string {
  const mins = Math.round(ms / 60_000);
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return `${h}h ${String(m).padStart(2, "0")}m`;
}

const EXPORT_CONTENT_OPTIONS: Array<{ includePlans: boolean; label: string }> = [
  { includePlans: false, label: "Relatório de sessões" },
  { includePlans: true, label: "Planos revisáveis (.md)" },
];

type SessionScopeMode = "all" | "custom";

const SESSION_SCOPE_OPTIONS: Array<{ mode: SessionScopeMode; label: string }> = [
  { mode: "all", label: "Todas as sessões" },
  { mode: "custom", label: "Selecionar sessões" },
];

export function ReportsPage({
  kpis,
  storedSessions = [],
  selectedSessionId = null,
  exportPreview,
  exportReceipt,
  defaultIncludePlans = false,
  busyAction,
  onGeneratePreview,
  onInvalidatePreview,
  onConfirmExport,
  onClearPreview,
  onLoadDemo,
}: ReportsPageProps) {
  const [format, setFormat] = useState<ExportFormat>("markdown");
  const [includePlans, setIncludePlans] = useState(defaultIncludePlans);
  const [sessionScopeMode, setSessionScopeMode] = useState<SessionScopeMode>("all");
  const [selectedSessionIds, setSelectedSessionIds] = useState<string[]>([]);
  const [hasCustomizedSessions, setHasCustomizedSessions] = useState(false);
  const [destination, setDestination] = useState(DEFAULT_EXPORT_DESTINATION);
  const [pickerNotice, setPickerNotice] = useState<string | null>(null);
  const [previewInvalidatedNotice, setPreviewInvalidatedNotice] = useState<string | null>(null);
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);
  const userEditedDestinationRef = useRef(false);
  const formatRef = useRef<ExportFormat>(format);
  const exportContentRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const sessionScopeRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const storedSessionIds = useMemo(
    () => storedSessions.map((session) => session.id),
    [storedSessions],
  );
  const storedSessionIdSet = useMemo(() => new Set(storedSessionIds), [storedSessionIds]);
  const effectiveSelectedSessionIds = useMemo(
    () => selectedSessionIds.filter((id) => storedSessionIdSet.has(id)),
    [selectedSessionIds, storedSessionIdSet],
  );
  const hasDemoSession = useMemo(
    () => storedSessions.some((session) => session.id === FIXTURE_DEMO_SESSION_ID),
    [storedSessions],
  );
  const hasValidSelectedSession = Boolean(
    selectedSessionId && storedSessionIdSet.has(selectedSessionId),
  );
  const showSessionPicker = !includePlans && storedSessions.length > 0;
  const isCustomSelectionEmpty =
    showSessionPicker &&
    sessionScopeMode === "custom" &&
    effectiveSelectedSessionIds.length === 0;

  const triggerPreviewInvalidation = () => {
    if (exportPreview) {
      setPreviewInvalidatedNotice(
        "Parâmetros alterados — gere um novo preview antes de confirmar a exportação.",
      );
    }
    (onInvalidatePreview ?? onClearPreview)?.();
  };

  const handleChangeIncludePlans = (nextIncludePlans: boolean) => {
    if (nextIncludePlans === includePlans) return;
    setIncludePlans(nextIncludePlans);
    triggerPreviewInvalidation();
  };

  const handleChangeSessionScopeMode = (nextMode: SessionScopeMode) => {
    if (nextMode === sessionScopeMode) return;
    setSessionScopeMode(nextMode);
    if (nextMode === "custom" && !hasCustomizedSessions) {
      setSelectedSessionIds(storedSessionIds);
      setHasCustomizedSessions(true);
    }
    triggerPreviewInvalidation();
  };

  const handleToggleSessionId = (sessionId: string) => {
    setHasCustomizedSessions(true);
    setSelectedSessionIds((prev) => {
      const pruned = prev.filter((id) => storedSessionIdSet.has(id));
      if (pruned.includes(sessionId)) {
        return pruned.filter((id) => id !== sessionId);
      }
      return [...pruned, sessionId];
    });
    triggerPreviewInvalidation();
  };

  const handleSelectAllSessions = () => {
    setHasCustomizedSessions(true);
    setSelectedSessionIds(storedSessionIds);
    triggerPreviewInvalidation();
  };

  const handleExcludeDemoSessions = () => {
    setHasCustomizedSessions(true);
    setSelectedSessionIds(storedSessionIds.filter((id) => id !== FIXTURE_DEMO_SESSION_ID));
    triggerPreviewInvalidation();
  };

  const handleSelectCurrentSessionOnly = () => {
    if (!selectedSessionId || !storedSessionIdSet.has(selectedSessionId)) return;
    setHasCustomizedSessions(true);
    setSelectedSessionIds([selectedSessionId]);
    triggerPreviewInvalidation();
  };

  useEffect(() => {
    formatRef.current = format;
  }, [format]);

  useEffect(() => {
    let active = true;
    void resolveDefaultDocumentsFile(DEFAULT_EXPORT_FILENAME).then((resolved) => {
      if (!active || userEditedDestinationRef.current) return;
      setDestination(replaceDestinationExtension(resolved, formatRef.current));
    });
    return () => {
      active = false;
    };
  }, []);

  const handleSelectFormat = (nextFormat: ExportFormat) => {
    if (nextFormat === format) return;
    setFormat(nextFormat);
    formatRef.current = nextFormat;
    setDestination((prev) => replaceDestinationExtension(prev, nextFormat));
    triggerPreviewInvalidation();
  };

  const handlePickDestination = async () => {
    setPickerNotice(null);
    if (!isNativeFileDialogAvailable()) {
      setPickerNotice(
        "Seletor nativo disponível no aplicativo desktop Tauri; no modo preview, edite o destino diretamente.",
      );
      return;
    }
    try {
      const selected = await pickSaveFile({
        title: "Escolher destino da exportação",
        defaultPath: destination.trim() || undefined,
        filters: buildExportFilters(format),
      });
      if (selected) {
        userEditedDestinationRef.current = true;
        setDestination(selected);
        const inferred = inferExportFormatFromPath(selected);
        if (inferred) {
          setFormat(inferred);
          formatRef.current = inferred;
        }
        triggerPreviewInvalidation();
      }
    } catch (err) {
      setPickerNotice(parseIpcError(err));
    }
  };

  const series = kpis.daily_series;
  const maxMs = Math.max(
    60_000,
    ...series.map((p) => p.active_ms + p.idle_ms + p.unobserved_ms),
  );

  const hoveredPoint = hoveredIdx !== null ? series[hoveredIdx] ?? null : null;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
            Relatórios locais
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Relatórios e Exportação
          </h1>
          <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
            Comparação da própria rotina sem índice de produtividade. Exportação local sempre em 2
            passos com prévia e SHA-256.
          </p>
        </div>
        {kpis.sessions_count === 0 && (
          <button
            type="button"
            disabled={busyAction}
            onClick={onLoadDemo}
            className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
          >
            Carregar demonstração
          </button>
        )}
      </div>

      {/* KPIs semanais (sem score de produtividade) */}
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Tempo ativo observado
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" style={{ color: "var(--text-1)" }}>
            {formatDurationMinutes(kpis.total_active_ms)}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            {kpis.sessions_count} sessão(ões)
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Cobertura média
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" style={{ color: "var(--accent)" }}>
            {kpis.average_coverage_pct}%
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            observado / total
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Hipóteses validadas
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" style={{ color: "var(--text-1)" }}>
            {kpis.validated_opportunities}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            marcadas como úteis
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Ganho medido (ensaios)
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" style={{ color: kpis.total_measured_gain_ms < 0 ? "var(--danger)" : "var(--ok)" }}>
            {Math.round(kpis.total_measured_gain_ms / 1000)} s
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            n = {kpis.measured_trials_count} ensaio(s)
          </p>
        </div>
      </div>

      {/* Gráfico duplo SVG (colunas + linha de cobertura %) */}
      <section className="mica-panel relative rounded-xl p-5" aria-label="Gráfico duplo de tempo e cobertura">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
            Tempo observado e cobertura (%)
          </h2>
          {hoveredPoint ? (
            <span className="font-mono-tabular text-[11px]" style={{ color: "var(--text-1)" }}>
              {hoveredPoint.label}: {formatDurationMinutes(hoveredPoint.active_ms)} ativo ·{" "}
              {hoveredPoint.coverage_pct}% cobertura
            </span>
          ) : (
            <span className="text-[11px]" style={{ color: "var(--text-3)" }}>
              Passe o cursor ou use Tab para ler detalhes
            </span>
          )}
        </div>

        {series.length === 0 ? (
          <p className="mt-6 text-center text-xs" style={{ color: "var(--text-2)" }}>
            Sem sessões registradas para traçar a série de cobertura.
          </p>
        ) : (
          <svg viewBox="0 0 600 180" className="mt-4 w-full" role="img" aria-label="Colunas de tempo e linha de cobertura percentual">
            {/* Grade horizontal */}
            {[0, 50, 100].map((pct) => {
              const y = 140 - (pct / 100) * 110;
              return (
                <g key={pct}>
                  <line x1="40" y1={y} x2="560" y2={y} stroke="rgba(255,255,255,0.06)" strokeWidth="1" />
                  <text x="10" y={y + 4} fill="var(--text-3)" fontSize="10" fontFamily="Cascadia Mono, Consolas, monospace">
                    {pct}%
                  </text>
                </g>
              );
            })}

            {/* Colunas */}
            {series.map((point, idx) => {
              const slotW = 520 / Math.max(1, series.length);
              const barW = Math.min(48, slotW * 0.52);
              const x = 40 + idx * slotW + (slotW - barW) / 2;
              const barH = ((point.active_ms + point.idle_ms) / maxMs) * 110;
              const y = 140 - barH;
              return (
                <g
                  key={point.label}
                  role="img"
                  tabIndex={0}
                  aria-label={`${point.label}: ${formatDurationMinutes(point.active_ms)} ativo, ${point.coverage_pct}% cobertura`}
                  onMouseEnter={() => setHoveredIdx(idx)}
                  onMouseLeave={() => setHoveredIdx(null)}
                  onFocus={() => setHoveredIdx(idx)}
                  onBlur={() => setHoveredIdx(null)}
                >
                  <rect x={x} y={y} width={barW} height={Math.max(4, barH)} rx={4} fill="#6C8CFF" opacity={hoveredIdx === idx ? 1 : 0.72} />
                  <text x={x + barW / 2} y="160" textAnchor="middle" fill="#9298A6" fontSize="10" fontFamily="Cascadia Mono, Consolas, monospace">
                    {point.label}
                  </text>
                </g>
              );
            })}

            {/* Linha de cobertura */}
            {series.length > 0 && (
              <polyline
                fill="none"
                stroke="#38C985"
                strokeWidth="2"
                points={series
                  .map((p, idx) => {
                    const slotW = 520 / Math.max(1, series.length);
                    const cx = 40 + idx * slotW + slotW / 2;
                    const cy = 140 - (p.coverage_pct / 100) * 110;
                    return `${cx},${cy}`;
                  })
                  .join(" ")}
              />
            )}
          </svg>
        )}
      </section>

      {/* Fluxo de exportação em 2 passos (AC16) */}
      <section className="mica-panel rounded-xl p-5" aria-label="Exportação manual em 2 passos">
        <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
          Exportação manual (preview obrigatório com SHA-256)
        </h2>

        <div className="mt-4 space-y-4">
          <div role="radiogroup" aria-label="Conteúdo da exportação" className="flex flex-wrap gap-2">
            {EXPORT_CONTENT_OPTIONS.map((opt, idx) => {
              const selected = includePlans === opt.includePlans;
              return (
                <button
                  key={opt.label}
                  ref={(el) => {
                    exportContentRefs.current[idx] = el;
                  }}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  tabIndex={selected ? 0 : -1}
                  onClick={() => handleChangeIncludePlans(opt.includePlans)}
                  onKeyDown={(e) =>
                    handleRovingKeyDown(e, {
                      items: EXPORT_CONTENT_OPTIONS,
                      currentIndex: idx,
                      orientation: "both",
                      onSelect: (nextOpt) => handleChangeIncludePlans(nextOpt.includePlans),
                      itemRefs: exportContentRefs,
                    })
                  }
                  className="rounded-lg px-3 py-1.5 text-xs font-medium"
                  style={{
                    backgroundColor: selected ? "var(--accent-soft)" : "var(--bg-surface-2)",
                    color: selected ? "var(--text-1)" : "var(--text-2)",
                    border: selected
                      ? "1px solid var(--accent)"
                      : "1px solid var(--border-control)",
                  }}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          {showSessionPicker && (
            <div
              data-testid="export-session-scope-section"
              className="space-y-3 rounded-xl p-3.5"
              style={{
                backgroundColor: "var(--bg-root)",
                border: "1px solid var(--border)",
              }}
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-medium" style={{ color: "var(--text-2)" }}>
                  Escopo das sessões
                </span>
                <div
                  role="radiogroup"
                  aria-label="Escopo das sessões"
                  className="flex flex-wrap gap-2"
                >
                  {SESSION_SCOPE_OPTIONS.map((opt, idx) => {
                    const selected = sessionScopeMode === opt.mode;
                    return (
                      <button
                        key={opt.mode}
                        ref={(el) => {
                          sessionScopeRefs.current[idx] = el;
                        }}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        tabIndex={selected ? 0 : -1}
                        onClick={() => handleChangeSessionScopeMode(opt.mode)}
                        onKeyDown={(e) =>
                          handleRovingKeyDown(e, {
                            items: SESSION_SCOPE_OPTIONS,
                            currentIndex: idx,
                            orientation: "both",
                            onSelect: (nextOpt) => handleChangeSessionScopeMode(nextOpt.mode),
                            itemRefs: sessionScopeRefs,
                          })
                        }
                        className="rounded-lg px-3 py-1.5 text-xs font-medium"
                        style={{
                          backgroundColor: selected ? "var(--accent-soft)" : "var(--bg-surface-2)",
                          color: selected ? "var(--text-1)" : "var(--text-2)",
                          border: selected
                            ? "1px solid var(--accent)"
                            : "1px solid var(--border-control)",
                        }}
                      >
                        {opt.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              {sessionScopeMode === "custom" && (
                <div className="space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span
                      className="font-mono-tabular text-[11px]"
                      data-testid="export-session-selection-count"
                      style={{ color: "var(--text-3)" }}
                    >
                      {effectiveSelectedSessionIds.length} de {storedSessions.length} sessão(ões)
                      selecionada(s)
                    </span>
                    <div className="flex flex-wrap gap-2">
                      <button
                        type="button"
                        onClick={handleSelectAllSessions}
                        className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                      >
                        Selecionar todas
                      </button>
                      {hasDemoSession && (
                        <button
                          type="button"
                          onClick={handleExcludeDemoSessions}
                          className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                        >
                          Excluir demo
                        </button>
                      )}
                      {hasValidSelectedSession && (
                        <button
                          type="button"
                          onClick={handleSelectCurrentSessionOnly}
                          className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                        >
                          Apenas sessão exibida
                        </button>
                      )}
                    </div>
                  </div>

                  <div
                    role="group"
                    aria-label="Sessões incluídas na exportação"
                    className="max-h-44 space-y-1.5 overflow-y-auto pr-1"
                  >
                    {storedSessions.map((session, idx) => {
                      const checked = effectiveSelectedSessionIds.includes(session.id);
                      const isDemo = session.id === FIXTURE_DEMO_SESSION_ID;
                      const isCurrent = session.id === selectedSessionId;
                      return (
                        <label
                          key={session.id}
                          className="flex cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-xs"
                          style={{
                            backgroundColor: checked ? "var(--bg-surface-2)" : "var(--bg-surface)",
                            border: checked
                              ? "1px solid var(--border-control)"
                              : "1px solid var(--border)",
                            color: "var(--text-1)",
                          }}
                        >
                          <span className="flex min-w-0 items-center gap-2">
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => handleToggleSessionId(session.id)}
                              data-testid={`export-session-checkbox-${session.id}`}
                              className="h-3.5 w-3.5 shrink-0 accent-[#6C8CFF]"
                            />
                            <span className="font-mono-tabular truncate">
                              {formatSessionOptionLabel(session, idx === 0, FIXTURE_DEMO_SESSION_ID)}
                            </span>
                          </span>
                          <span className="flex shrink-0 items-center gap-1.5">
                            {isCurrent && (
                              <span
                                className="font-mono-tabular rounded-full px-2 py-0.5 text-xs"
                                style={{
                                  backgroundColor: "var(--warn-soft)",
                                  color: "var(--warn)",
                                }}
                              >
                                Exibida
                              </span>
                            )}
                            {isDemo && (
                              <span
                                className="font-mono-tabular rounded-full px-2 py-0.5 text-xs"
                                style={{
                                  backgroundColor: "var(--accent-soft)",
                                  color: "var(--accent)",
                                }}
                              >
                                Demo
                              </span>
                            )}
                          </span>
                        </label>
                      );
                    })}
                  </div>

                  {isCustomSelectionEmpty && (
                    <p
                      role="status"
                      aria-live="polite"
                      data-testid="export-session-empty-hint"
                      className="text-[11px]"
                      style={{ color: "var(--warn)" }}
                    >
                      Selecione ao menos uma sessão para gerar o preview de exportação.
                    </p>
                  )}
                </div>
              )}
            </div>
          )}

          <div>
            <label
              htmlFor="export-destination-input"
              className="block text-xs font-medium"
              style={{ color: "var(--text-2)" }}
            >
              Destino local do arquivo
            </label>
            <div className="mt-1.5 flex flex-wrap items-center gap-2 sm:flex-nowrap">
              <input
                id="export-destination-input"
                type="text"
                value={destination}
                onChange={(e) => {
                  userEditedDestinationRef.current = true;
                  setDestination(e.target.value);
                  triggerPreviewInvalidation();
                }}
                aria-label="Destino local do arquivo"
                data-testid="export-destination-input"
                placeholder={DEFAULT_EXPORT_DESTINATION}
                className="font-mono-tabular min-w-0 flex-1 rounded-lg px-3 py-2 text-xs"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-control)",
                  color: "var(--text-1)",
                }}
              />
              <button
                type="button"
                disabled={busyAction}
                onClick={() => void handlePickDestination()}
                data-testid="export-pick-destination-btn"
                className="btn-secondary shrink-0 rounded-lg px-3 py-2 text-xs"
              >
                Escolher destino…
              </button>
            </div>
            {pickerNotice && (
              <p
                role="status"
                className="mt-1.5 text-[11px]"
                style={{ color: "var(--text-3)" }}
              >
                {pickerNotice}
              </p>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <div
              role="group"
              aria-label="Formato de exportação"
              className="flex flex-wrap items-center gap-2"
            >
              {(["markdown", "json", "csv"] as ExportFormat[]).map((fmt) => {
                const active = format === fmt;
                return (
                  <button
                    key={fmt}
                    type="button"
                    aria-pressed={active}
                    onClick={() => handleSelectFormat(fmt)}
                    className="font-mono-tabular rounded-lg px-3 py-1.5 text-xs uppercase"
                    style={{
                      backgroundColor: active ? "var(--bg-surface-2)" : "transparent",
                      color: active ? "var(--text-1)" : "var(--text-2)",
                      border: active ? "1px solid var(--accent)" : "1px solid var(--border-control)",
                    }}
                  >
                    .{fmt === "markdown" ? "md" : fmt}
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              disabled={busyAction || !destination.trim() || isCustomSelectionEmpty}
              onClick={() => {
                setPreviewInvalidatedNotice(null);
                const sessionIdsToExport =
                  includePlans || sessionScopeMode === "all"
                    ? null
                    : effectiveSelectedSessionIds;
                void onGeneratePreview(
                  format,
                  destination.trim(),
                  includePlans,
                  sessionIdsToExport,
                );
              }}
              className="btn-primary rounded-lg px-4 py-2 text-xs"
            >
              Gerar preview de exportação
            </button>
          </div>

          {previewInvalidatedNotice && !exportPreview && (
            <p
              role="status"
              data-testid="export-preview-invalidated-notice"
              className="text-xs"
              style={{ color: "var(--warn)" }}
            >
              {previewInvalidatedNotice}
            </p>
          )}
        </div>

        {exportPreview && (
          <div className="mt-4 space-y-3 rounded-xl p-4" style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border-strong)" }}>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <span style={{ color: "var(--text-2)" }}>
                Formato: <strong className="uppercase">{exportPreview.format}</strong> · {exportPreview.record_count} registro(s)
              </span>
              <span className="font-mono-tabular text-[11px]" data-testid="export-preview-sha256" style={{ color: "var(--accent)" }}>
                SHA-256: {exportPreview.payload_hash_sha256}
              </span>
            </div>

            <p className="text-xs" data-testid="export-preview-destination" style={{ color: "var(--text-2)" }}>
              Destino local:{" "}
              <span className="font-mono-tabular" style={{ color: "var(--text-1)" }}>
                {exportPreview.destination}
              </span>
            </p>

            <pre
              className="font-mono-tabular max-h-56 overflow-auto whitespace-pre-wrap rounded-lg p-3 text-[11px]"
              style={{
                backgroundColor: "var(--bg-surface)",
                border: "1px solid var(--border)",
                color: "var(--text-1)",
              }}
            >
              {exportPreview.payload_minimal}
            </pre>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={busyAction}
                onClick={() => {
                  setPreviewInvalidatedNotice(null);
                  void onConfirmExport(exportPreview.preview_id);
                }}
                className="btn-primary rounded-lg px-4 py-2 text-xs"
              >
                Confirmar exportação
              </button>
              {(onClearPreview || onInvalidatePreview) && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => {
                    setPreviewInvalidatedNotice(null);
                    (onClearPreview ?? onInvalidatePreview)?.();
                  }}
                  className="btn-secondary rounded-lg px-4 py-2 text-xs"
                >
                  Cancelar preview
                </button>
              )}
            </div>
          </div>
        )}

        {exportReceipt && (
          <div
            role="status"
            aria-live="polite"
            className="mt-4 space-y-1 rounded-lg p-3 text-xs"
            data-testid="export-receipt"
            style={{
              backgroundColor: "var(--ok-soft)",
              border: "1px solid rgba(56, 201, 133, 0.35)",
              color: "var(--ok)",
            }}
          >
            <p>
              Exportação concluída ({exportReceipt.format}) · SHA-256:{" "}
              <span className="font-mono-tabular">{exportReceipt.payload_hash_sha256}</span>
            </p>
            <p data-testid="export-receipt-destination" style={{ color: "var(--text-1)" }}>
              Destino: <span className="font-mono-tabular">{exportReceipt.destination}</span>
            </p>
          </div>
        )}
      </section>
    </div>
  );
}
