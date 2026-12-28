import { useState } from "react";
import { SessionSwitcher } from "../components/SessionSwitcher";
import type { OpportunityDto, ScreenId, StoredSessionSummaryDto } from "../ipc/types";

interface OpportunitiesPageProps {
  opportunities: OpportunityDto[];
  selectedOpportunityId: string | null;
  storedSessions?: StoredSessionSummaryDto[];
  selectedSessionId?: string | null;
  busyAction: boolean;
  onSelectOpportunity: (id: string) => void;
  onOpenReview: (id: string) => void;
  onLoadDemo: () => void;
  onSelectSession?: (sessionId: string | null) => void;
  onNavigate: (screen: ScreenId) => void;
}

const CONFIDENCE_LABEL: Record<OpportunityDto["confidence"], string> = {
  low: "Baixa",
  medium: "Média",
  confirmed: "Confirmada",
};

const STATUS_LABEL: Record<OpportunityDto["status"], string> = {
  candidate: "Candidata",
  needs_confirmation: "Aguarda confirmação",
  actionable: "Útil · salva",
  dismissed: "Descartada",
  trial: "Em ensaio",
  measured: "Medida",
  archived: "Arquivada",
};

function formatWindowMinutes(windowMs: number): string {
  const mins = Math.max(1, Math.round(windowMs / 60_000));
  return `${mins} min`;
}

export function OpportunitiesPage({
  opportunities,
  selectedOpportunityId,
  storedSessions = [],
  selectedSessionId = null,
  busyAction,
  onSelectOpportunity,
  onOpenReview,
  onLoadDemo,
  onSelectSession,
  onNavigate,
}: OpportunitiesPageProps) {
  const [statusFilter, setStatusFilter] = useState<"all" | "pending" | "reviewed">("all");

  const filtered = opportunities.filter((opp) => {
    if (statusFilter === "pending") return opp.status === "needs_confirmation" || opp.status === "candidate";
    if (statusFilter === "reviewed") return opp.status === "actionable" || opp.status === "dismissed" || opp.status === "measured";
    return true;
  });

  const activeOpp =
    filtered.find((o) => o.id === selectedOpportunityId) ??
    filtered[0] ??
    null;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
            Oportunidades
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Oportunidades
          </h1>
          <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
            Hipóteses determinísticas geradas sobre metadados observados (máximo 3 por sessão).
            Fatos observados ficam sempre separados de interpretação.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busyAction}
            onClick={onLoadDemo}
            className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
          >
            Carregar demonstração
          </button>
          <button
            type="button"
            onClick={() => onNavigate("activity")}
            className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
          >
            Ver atividade
          </button>
        </div>
      </div>

      {onSelectSession && storedSessions.length > 0 && (
        <SessionSwitcher
          sessions={storedSessions}
          selectedSessionId={selectedSessionId}
          busy={busyAction}
          onSelectSession={onSelectSession}
        />
      )}

      {/* Filtros segmentados */}
      <div className="flex flex-wrap items-center gap-2">
        {(
          [
            { id: "all", label: `Todas (${opportunities.length})` },
            {
              id: "pending",
              label: `Pendentes (${opportunities.filter((o) => o.status === "needs_confirmation" || o.status === "candidate").length})`,
            },
            {
              id: "reviewed",
              label: `Revisadas (${opportunities.filter((o) => o.status === "actionable" || o.status === "dismissed" || o.status === "measured").length})`,
            },
          ] as const
        ).map((tab) => {
          const active = statusFilter === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              aria-pressed={active}
              onClick={() => setStatusFilter(tab.id)}
              className="rounded-lg px-3 py-1.5 text-xs transition-colors"
              style={{
                backgroundColor: active ? "var(--bg-surface-2)" : "transparent",
                color: active ? "var(--text-1)" : "var(--text-2)",
                border: active ? "1px solid var(--accent)" : "1px solid var(--border-control)",
                fontWeight: active ? 600 : 400,
              }}
            >
              {tab.label}
            </button>
          );
        })}
      </div>

      {filtered.length === 0 ? (
        <section className="mica-panel rounded-xl p-8 text-center">
          <p className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
            Nenhuma oportunidade disponível ainda
          </p>
          <p className="mx-auto mt-1.5 max-w-md text-xs" style={{ color: "var(--text-2)" }}>
            Carregue o cenário de demonstração sintética ou conclua uma sessão observada com ao menos
            5 minutos de metadados permitidos para gerar hipóteses R01/R02.
          </p>
          <div className="mt-4 flex justify-center gap-2">
            <button
              type="button"
              disabled={busyAction}
              onClick={onLoadDemo}
              className="btn-primary rounded-lg px-4 py-2 text-xs"
            >
              Carregar demonstração sintética
            </button>
          </div>
        </section>
      ) : (
        /* Layout mestre-detalhe (inbox split) */
        <div className="grid gap-4 lg:grid-cols-12">
          <aside className="space-y-2 lg:col-span-5" aria-label="Lista de hipóteses">
            {filtered.map((opp) => {
              const isSelected = activeOpp?.id === opp.id;
              return (
                <button
                  key={opp.id}
                  type="button"
                  aria-current={isSelected ? "true" : undefined}
                  onClick={() => onSelectOpportunity(opp.id)}
                  className="mica-panel block w-full rounded-xl p-4 text-left transition-colors"
                  style={{
                    borderColor: isSelected ? "var(--accent)" : "var(--border-control)",
                    backgroundColor: isSelected ? "var(--bg-surface-2)" : "var(--bg-surface)",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span
                      className="font-mono-tabular rounded px-1.5 py-0.5 text-[11px] font-semibold"
                      style={{
                        backgroundColor: "var(--accent-soft)",
                        color: "var(--accent)",
                      }}
                    >
                      {opp.rule_key}@{opp.rule_version}
                    </span>
                    <span className="text-[11px]" style={{ color: "var(--text-3)" }}>
                      {STATUS_LABEL[opp.status]}
                    </span>
                  </div>
                  <p className="mt-2 text-[13px] font-medium leading-snug" style={{ color: "var(--text-1)" }}>
                    {opp.hypothesis}
                  </p>
                  <div className="mt-3 flex flex-wrap items-center gap-3 text-[11px]" style={{ color: "var(--text-2)" }}>
                    <span className="font-mono-tabular">Ocorrências: {opp.count}</span>
                    <span className="font-mono-tabular">Cobertura: {opp.coverage_pct}%</span>
                    <span>Confiança: {CONFIDENCE_LABEL[opp.confidence]}</span>
                  </div>
                </button>
              );
            })}
          </aside>

          {activeOpp && (
            <section className="mica-panel rounded-xl p-5 lg:col-span-7" aria-label="Detalhes da oportunidade">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <div className="flex items-center gap-2">
                    <span
                      className="font-mono-tabular rounded px-2 py-0.5 text-[11px] font-semibold"
                      style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent)" }}
                    >
                      Regra {activeOpp.rule_key}@{activeOpp.rule_version}
                    </span>
                    <span className="text-xs" style={{ color: "var(--text-2)" }}>
                      Confiança {CONFIDENCE_LABEL[activeOpp.confidence].toLowerCase()} · {STATUS_LABEL[activeOpp.status]}
                    </span>
                  </div>
                  <h2 className="font-display mt-2 text-lg font-semibold" style={{ color: "var(--text-1)" }}>
                    {activeOpp.hypothesis}
                  </h2>
                </div>

                <button
                  type="button"
                  onClick={() => onOpenReview(activeOpp.id)}
                  className="btn-primary shrink-0 rounded-lg px-3.5 py-2 text-xs"
                >
                  Revisar e medir ensaio
                </button>
              </div>

              {/* Faixa contínua de metadados */}
              <div
                className="mt-4 grid grid-cols-3 divide-x rounded-lg"
                style={{
                  border: "1px solid var(--border)",
                  backgroundColor: "var(--bg-root)",
                }}
              >
                <div className="p-3" style={{ borderColor: "var(--border)" }}>
                  <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
                    Regra
                  </p>
                  <p className="font-mono-tabular mt-0.5 text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                    {activeOpp.rule_key}@{activeOpp.rule_version}
                  </p>
                </div>
                <div className="p-3" style={{ borderColor: "var(--border)" }}>
                  <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
                    Janela
                  </p>
                  <p className="font-mono-tabular mt-0.5 text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                    {formatWindowMinutes(activeOpp.window_ms)}
                  </p>
                </div>
                <div className="p-3" style={{ borderColor: "var(--border)" }}>
                  <p className="text-[11px]" style={{ color: "var(--text-3)" }}>
                    Cobertura
                  </p>
                  <p className="font-mono-tabular mt-0.5 text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                    {activeOpp.coverage_pct}%
                  </p>
                </div>
              </div>

              {/* Prova visual de transições/evidência */}
              <div className="mt-4 rounded-lg p-3.5" style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border)" }}>
                <div className="flex items-center justify-between text-[11px]" style={{ color: "var(--text-3)" }}>
                  <span>Evidência observada ({activeOpp.interval_count} intervalos · faixa {activeOpp.bounded_range})</span>
                  <span className="font-mono-tabular">n = {activeOpp.count}</span>
                </div>
                <div className="mt-2.5 flex items-center gap-1.5" aria-hidden="true">
                  {Array.from({ length: Math.min(8, Math.max(3, activeOpp.count)) }).map((_, i) => (
                    <div key={i} className="flex items-center gap-1.5">
                      <span
                        className="h-2.5 w-6 rounded-sm"
                        style={{
                          backgroundColor: i % 2 === 0 ? "var(--accent)" : "var(--bg-surface-2)",
                          border: "1px solid var(--border-strong)",
                        }}
                      />
                      {i < Math.min(8, Math.max(3, activeOpp.count)) - 1 && (
                        <span className="text-[10px]" style={{ color: "var(--text-3)" }}>
                          ↔
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              </div>

              {/* Bloco explícito obrigatório "O que não sabemos" (AC11) */}
              <div
                className="mt-4 rounded-lg p-3.5"
                style={{
                  backgroundColor: "var(--warn-soft)",
                  border: "1px solid rgba(229, 169, 59, 0.35)",
                }}
              >
                <p className="text-xs font-semibold" style={{ color: "var(--warn)" }}>
                  O que não sabemos
                </p>
                <p className="mt-1 text-xs leading-relaxed" style={{ color: "var(--text-1)" }}>
                  {activeOpp.limitation}
                </p>
              </div>

              {/* Pergunta de confirmação */}
              <div className="mt-4 rounded-lg p-3.5" style={{ backgroundColor: "var(--bg-surface-2)", border: "1px solid var(--border)" }}>
                <p className="text-[11px] font-medium uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
                  Pergunta de confirmação
                </p>
                <p className="mt-1 text-xs" style={{ color: "var(--text-1)" }}>
                  {activeOpp.next_action}
                </p>
              </div>
            </section>
          )}
        </div>
      )}
    </div>
  );
}
