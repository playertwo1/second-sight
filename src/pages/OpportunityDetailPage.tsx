import { useEffect, useState } from "react";
import type {
  FeedbackVerdict,
  OpportunityDto,
  ScreenId,
  TrialRecordDto,
  TrialSummaryDto,
} from "../ipc/types";

interface OpportunityDetailPageProps {
  opportunity: OpportunityDto | null;
  trials: TrialRecordDto[];
  trialSummary: TrialSummaryDto | null;
  busyAction: boolean;
  onReview: (opportunityId: string, verdict: FeedbackVerdict, safeNote?: string) => Promise<void>;
  onRecordTrial: (args: {
    taskId: string;
    opportunityId: string;
    baselineMs: number;
    alternativeMs: number;
    comparable: boolean;
    declaredWeeklyFrequency: number | null;
  }) => Promise<void>;
  onLoadTrials: (taskId: string, declaredWeeklyFrequency: number | null) => Promise<void>;
  onNavigate: (screen: ScreenId) => void;
}

function formatSec(ms: number): string {
  const sec = ms / 1000;
  return Number.isInteger(sec) ? `${sec} s` : `${sec.toFixed(1)} s`;
}

export function OpportunityDetailPage({
  opportunity,
  trials,
  trialSummary,
  busyAction,
  onReview,
  onRecordTrial,
  onLoadTrials,
  onNavigate,
}: OpportunityDetailPageProps) {
  const [baselineSec, setBaselineSec] = useState("11");
  const [alternativeSec, setAlternativeSec] = useState("4");
  const [comparable, setComparable] = useState(true);
  const [weeklyFrequency, setWeeklyFrequency] = useState("");
  const [safeNote, setSafeNote] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);

  const parsedFreq =
    weeklyFrequency.trim() !== "" && Number(weeklyFrequency) > 0
      ? Math.floor(Number(weeklyFrequency))
      : null;

  useEffect(() => {
    if (!opportunity) return;
    void onLoadTrials(opportunity.id, parsedFreq);
  }, [opportunity, parsedFreq, onLoadTrials]);

  if (!opportunity) {
    return (
      <section className="mica-panel rounded-xl p-8 text-center">
        <p className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
          Selecione uma oportunidade para revisar
        </p>
        <p className="mt-1.5 text-xs" style={{ color: "var(--text-2)" }}>
          Abra a lista de Oportunidades para escolher uma hipótese e registrar ensaios pareados.
        </p>
        <button
          type="button"
          onClick={() => onNavigate("opportunities")}
          className="btn-primary mt-4 rounded-lg px-4 py-2 text-xs"
        >
          Ir para Oportunidades
        </button>
      </section>
    );
  }

  const maxMs = Math.max(
    1000,
    ...trials.flatMap((t) => [t.baseline_ms, t.alternative_ms]),
  );

  const handleSubmitTrial = async (event: React.FormEvent) => {
    event.preventDefault();
    const b = Number(baselineSec);
    const a = Number(alternativeSec);
    if (!Number.isFinite(b) || b < 0 || !Number.isFinite(a) || a < 0) {
      setLocalError("Informe durações numéricas válidas em segundos.");
      return;
    }
    setLocalError(null);
    await onRecordTrial({
      taskId: opportunity.id,
      opportunityId: opportunity.id,
      baselineMs: Math.round(b * 1000),
      alternativeMs: Math.round(a * 1000),
      comparable,
      declaredWeeklyFrequency: parsedFreq,
    });
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
            Tela 06 · AC12 · AC14
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Revisão de oportunidade
          </h1>
          <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
            {opportunity.rule_key}@{opportunity.rule_version} — {opportunity.hypothesis}
          </p>
        </div>
        <button
          type="button"
          onClick={() => onNavigate("opportunities")}
          className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
        >
          Voltar à lista
        </button>
      </div>

      {/* Auditoria estatística */}
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Amostra comparável (n)
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" data-testid="trial-sample-count" style={{ color: "var(--text-1)" }}>
            {trialSummary?.sample_count ?? 0}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            mínimo 3 para mediana
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Mediana pareada
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" data-testid="trial-median" style={{ color: (trialSummary?.median_diff_ms ?? 0) < 0 ? "var(--danger)" : "var(--text-1)" }}>
            {trialSummary?.median_diff_ms !== null && trialSummary?.median_diff_ms !== undefined
              ? formatSec(trialSummary.median_diff_ms)
              : "—"}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            {(trialSummary?.median_diff_ms ?? 0) < 0
              ? "Piora explícita detectada"
              : "antes − depois"}
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Ganho medido (soma)
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" data-testid="trial-total-gain" style={{ color: (trialSummary?.total_measured_gain_ms ?? 0) < 0 ? "var(--danger)" : "var(--ok)" }}>
            {formatSec(trialSummary?.total_measured_gain_ms ?? 0)}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            sem duplicação de ensaios
          </p>
        </div>
        <div className="mica-panel rounded-xl p-4">
          <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
            Ganho potencial semanal
          </p>
          <p className="font-mono-tabular mt-1 text-xl font-semibold" data-testid="trial-potential-gain" style={{ color: "var(--text-1)" }}>
            {trialSummary?.potential_gain_ms !== null && trialSummary?.potential_gain_ms !== undefined
              ? formatSec(trialSummary.potential_gain_ms)
              : "Não extrapolado"}
          </p>
          <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
            {parsedFreq ? `com ${parsedFreq}×/semana declarada` : "declare frequência semanal"}
          </p>
        </div>
      </div>

      <div className="grid gap-4 lg:grid-cols-12">
        {/* Gráfico dumbbell SVG + lista de ensaios */}
        <section className="mica-panel rounded-xl p-5 lg:col-span-7" aria-label="Gráfico dumbbell de ensaios pareados">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Ensaios pareados (Antes × Depois)
            </h2>
            <span className="text-[11px]" style={{ color: "var(--text-3)" }}>
              Evidência bruta permanece imutável
            </span>
          </div>

          {trials.length === 0 ? (
            <p className="mt-6 text-center text-xs" style={{ color: "var(--text-2)" }}>
              Nenhum ensaio registrado ainda. Adicione pares comparáveis ao lado para calcular mediana e ganho.
            </p>
          ) : (
            <svg
              viewBox={`0 0 560 ${Math.max(90, trials.length * 44 + 34)}`}
              className="mt-4 w-full"
              role="img"
              aria-label="Comparação dumbbell de duração antes e depois"
            >
              {trials.map((trial, idx) => {
                const y = 26 + idx * 44;
                const xBase = 90 + (trial.baseline_ms / maxMs) * 400;
                const xAlt = 90 + (trial.alternative_ms / maxMs) * 400;
                const delta = trial.baseline_ms - trial.alternative_ms;
                const lineColor = !trial.comparable
                  ? "#5D6370"
                  : delta > 0
                    ? "#38C985"
                    : delta < 0
                      ? "#E56B6F"
                      : "#9298A6";
                return (
                  <g key={trial.id}>
                    <text x="8" y={y + 4} fill="#9298A6" fontSize="11" fontFamily="Cascadia Mono, Consolas, monospace">
                      Ensaio #{idx + 1}
                    </text>
                    <line x1="90" y1={y} x2="490" y2={y} stroke="rgba(255,255,255,0.06)" strokeWidth="1" />
                    <line x1={xBase} y1={y} x2={xAlt} y2={y} stroke={lineColor} strokeWidth="3" strokeLinecap="round" />
                    <circle cx={xBase} cy={y} r="6" fill="#9298A6" />
                    <circle cx={xAlt} cy={y} r="6" fill="#6C8CFF" />
                    <text x="500" y={y + 4} fill={lineColor} fontSize="11" fontFamily="Cascadia Mono, Consolas, monospace">
                      {!trial.comparable ? "n/c" : `${delta >= 0 ? "+" : ""}${formatSec(delta)}`}
                    </text>
                  </g>
                );
              })}
              <text x="90" y={trials.length * 44 + 26} fill="#9298A6" fontSize="10">
                ● Antes (cinza) &nbsp;&nbsp; ● Depois (azul)
              </text>
            </svg>
          )}
        </section>

        {/* Formulário de novo ensaio */}
        <section className="mica-panel rounded-xl p-5 lg:col-span-5" aria-label="Registrar ensaio pareado">
          <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
            Registrar novo ensaio
          </h2>
          <form onSubmit={(e) => void handleSubmitTrial(e)} className="mt-3 space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <label className="block text-xs" style={{ color: "var(--text-2)" }}>
                <span>Antes (segundos)</span>
                <input
                  type="number"
                  step="0.5"
                  min="0"
                  aria-label="Antes em segundos"
                  value={baselineSec}
                  onChange={(e) => setBaselineSec(e.target.value)}
                  className="font-mono-tabular mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                  style={{
                    backgroundColor: "var(--bg-root)",
                    border: "1px solid var(--border-strong)",
                    color: "var(--text-1)",
                  }}
                />
              </label>
              <label className="block text-xs" style={{ color: "var(--text-2)" }}>
                <span>Depois (segundos)</span>
                <input
                  type="number"
                  step="0.5"
                  min="0"
                  aria-label="Depois em segundos"
                  value={alternativeSec}
                  onChange={(e) => setAlternativeSec(e.target.value)}
                  className="font-mono-tabular mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                  style={{
                    backgroundColor: "var(--bg-root)",
                    border: "1px solid var(--border-strong)",
                    color: "var(--text-1)",
                  }}
                />
              </label>
            </div>

            <label className="block text-xs" style={{ color: "var(--text-2)" }}>
              <span>Frequência semanal declarada (opcional)</span>
              <input
                type="number"
                min="1"
                step="1"
                placeholder="Ex.: 5 (vazio = não extrapolar)"
                aria-label="Frequência semanal declarada"
                value={weeklyFrequency}
                onChange={(e) => setWeeklyFrequency(e.target.value)}
                className="font-mono-tabular mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-1)",
                }}
              />
            </label>

            <label className="flex items-center gap-2 text-xs" style={{ color: "var(--text-2)" }}>
              <input
                type="checkbox"
                checked={comparable}
                onChange={(e) => setComparable(e.target.checked)}
              />
              <span>Tarefa comparável (entra na mediana e soma)</span>
            </label>

            {localError && (
              <p className="text-xs" style={{ color: "var(--danger)" }}>
                {localError}
              </p>
            )}

            <button
              type="submit"
              disabled={busyAction}
              className="btn-primary w-full rounded-lg px-4 py-2 text-xs"
            >
              Registrar ensaio
            </button>
          </form>
        </section>
      </div>

      {/* Veredito humano (AC12) */}
      <section className="mica-panel rounded-xl p-5" aria-label="Veredito humano">
        <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
          Veredito humano
        </h2>
        <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
          Seu feedback nunca altera os intervalos ou evidências brutas observadas.
        </p>

        <textarea
          value={safeNote}
          onChange={(e) => setSafeNote(e.target.value)}
          rows={2}
          maxLength={512}
          placeholder="Nota voluntária (sem URLs, caminhos de arquivo ou senhas)…"
          aria-label="Nota voluntária"
          className="mt-3 w-full rounded-lg px-3 py-2 text-xs outline-none"
          style={{
            backgroundColor: "var(--bg-root)",
            border: "1px solid var(--border-strong)",
            color: "var(--text-1)",
          }}
        />

        <div className="mt-3 flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busyAction}
            onClick={() => void onReview(opportunity.id, "useful", safeNote || undefined)}
            className="btn-primary rounded-lg px-4 py-2 text-xs"
          >
            Útil · salvar
          </button>
          <button
            type="button"
            disabled={busyAction}
            onClick={() => void onReview(opportunity.id, "not_applicable", safeNote || undefined)}
            className="btn-secondary rounded-lg px-4 py-2 text-xs"
          >
            Não se aplica
          </button>
          <button
            type="button"
            disabled={busyAction}
            onClick={() => void onReview(opportunity.id, "dismiss", safeNote || undefined)}
            className="btn-danger-outline rounded-lg px-4 py-2 text-xs"
          >
            Descartar
          </button>
        </div>

        {opportunity.review_verdict && (
          <p className="mt-3 text-xs" data-testid="review-verdict-status" style={{ color: "var(--ok)" }}>
            Veredito salvo: {opportunity.review_verdict} · status atual: {opportunity.status}
          </p>
        )}
      </section>
    </div>
  );
}
