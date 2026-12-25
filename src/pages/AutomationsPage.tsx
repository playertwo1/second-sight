import { useEffect, useState } from "react";
import type { AutomationPlanDto, OpportunityDto } from "../ipc/types";

interface AutomationsPageProps {
  plans: AutomationPlanDto[];
  opportunities?: OpportunityDto[];
  selectedOpportunityId?: string | null;
  busyAction: boolean;
  onDraftPlan: (args: {
    taskId: string;
    voluntaryDescription: string;
    safeTemplateId: string;
  }) => Promise<boolean>;
  onDiscardPlan: (planId: string) => Promise<boolean>;
  onExportPlans: () => void;
}

const CHECKLIST_STORAGE_KEY = "second-sight:plan-checklist:v1";
const FALLBACK_MANUAL_TASK_ID = "00000000-0000-4000-8000-0000000000e1";

const TEMPLATE_OPTIONS = [
  { id: "manual_checklist", label: "Checklist manual" },
  { id: "organize_synthetic_copies", label: "Organizar cópias sintéticas" },
  { id: "shortcut_practice_plan", label: "Treino manual de atalhos" },
  { id: "diagnostic_review", label: "Revisão diagnóstica" },
];

function loadCheckedSteps(): Record<string, boolean> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(CHECKLIST_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return {};
    }
    const sanitized: Record<string, boolean> = {};
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === "boolean") {
        sanitized[key] = value;
      }
    }
    return sanitized;
  } catch {
    return {};
  }
}

function saveCheckedSteps(steps: Record<string, boolean>): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(CHECKLIST_STORAGE_KEY, JSON.stringify(steps));
  } catch {
    // Ignora falhas de armazenamento local (ex.: quota ou modo restrito).
  }
}

function formatOpportunityOption(opp: OpportunityDto): string {
  return `${opp.rule_key}@${opp.rule_version} — ${opp.hypothesis}`;
}

export function AutomationsPage({
  plans,
  opportunities = [],
  selectedOpportunityId = null,
  busyAction,
  onDraftPlan,
  onDiscardPlan,
  onExportPlans,
}: AutomationsPageProps) {
  const [description, setDescription] = useState("");
  const [templateId, setTemplateId] = useState("manual_checklist");
  const [linkedOpportunityId, setLinkedOpportunityId] = useState<string>(() =>
    selectedOpportunityId && opportunities.some((opp) => opp.id === selectedOpportunityId)
      ? selectedOpportunityId
      : "",
  );
  const [selectedPlanId, setSelectedPlanId] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(true);
  const [checkedSteps, setCheckedSteps] = useState<Record<string, boolean>>(() =>
    loadCheckedSteps(),
  );
  const [pendingDiscardPlan, setPendingDiscardPlan] = useState<AutomationPlanDto | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    saveCheckedSteps(checkedSteps);
  }, [checkedSteps]);

  useEffect(() => {
    if (!pendingDiscardPlan) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busyAction) {
        event.preventDefault();
        setPendingDiscardPlan(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [pendingDiscardPlan, busyAction]);

  const effectiveOpportunityId = opportunities.some((opp) => opp.id === linkedOpportunityId)
    ? linkedOpportunityId
    : "";

  const selectedPlan =
    plans.find((p) => p.id === selectedPlanId) ??
    plans[0] ??
    null;

  const selectedPlanOpportunity = selectedPlan
    ? opportunities.find((opp) => opp.id === selectedPlan.task_id) ?? null
    : null;

  const handleDraft = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!description.trim()) {
      setLocalError("Descreva a tarefa voluntariamente para gerar o rascunho.");
      return;
    }
    setLocalError(null);
    const ok = await onDraftPlan({
      taskId: effectiveOpportunityId || FALLBACK_MANUAL_TASK_ID,
      voluntaryDescription: description.trim(),
      safeTemplateId: templateId,
    });
    if (ok) {
      setDescription("");
      setSelectedPlanId(null);
      setPreviewOpen(true);
    } else {
      setLocalError(
        "Não foi possível gerar o rascunho. Seu texto foi preservado — revise a descrição e tente novamente.",
      );
    }
  };

  const handleConfirmDiscard = async () => {
    const planToDiscard = pendingDiscardPlan;
    if (!planToDiscard) return;
    const ok = await onDiscardPlan(planToDiscard.id);
    setPendingDiscardPlan(null);
    if (!ok) return;
    setCheckedSteps((prev) => {
      const prefix = `${planToDiscard.id}-`;
      const next: Record<string, boolean> = {};
      for (const [key, value] of Object.entries(prev)) {
        if (!key.startsWith(prefix)) {
          next[key] = value;
        }
      }
      return next;
    });
    if (selectedPlanId === planToDiscard.id) {
      setSelectedPlanId(null);
    }
  };

  const manualSteps = selectedPlan
    ? selectedPlan.plan_markdown
        .split("\n")
        .filter((line) => /^\d+\.\s+/.test(line.trim()))
        .map((line) => line.trim())
    : [];

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
            Planos revisáveis
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Automações (Rascunhos MD)
          </h1>
          <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
            Planos revisáveis em Markdown para leitura e decisão humana.{" "}
            <strong style={{ color: "var(--warn)" }}>Nenhum script foi executado.</strong>
          </p>
        </div>
      </div>

      {/* Gerador de rascunhos */}
      <form onSubmit={(e) => void handleDraft(e)} className="mica-panel rounded-xl p-5">
        <div className="grid gap-3 md:grid-cols-12">
          <div className="md:col-span-8">
            <label className="block text-xs" style={{ color: "var(--text-2)" }}>
              <span>Descrição voluntária da tarefa</span>
              <input
                type="text"
                value={description}
                onChange={(e) => {
                  setDescription(e.target.value);
                  if (localError) setLocalError(null);
                }}
                placeholder="Ex.: Organizar cópias sintéticas do projeto"
                aria-label="Descrição voluntária da tarefa"
                className="mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-1)",
                }}
              />
            </label>
          </div>
          <div className="md:col-span-4">
            <label className="block text-xs" style={{ color: "var(--text-2)" }}>
              <span>Template seguro</span>
              <select
                value={templateId}
                onChange={(e) => setTemplateId(e.target.value)}
                aria-label="Template seguro"
                className="mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-1)",
                }}
              >
                {TEMPLATE_OPTIONS.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="md:col-span-9">
            <label className="block text-xs" style={{ color: "var(--text-2)" }}>
              <span>Oportunidade vinculada (opcional)</span>
              <select
                value={effectiveOpportunityId}
                onChange={(e) => setLinkedOpportunityId(e.target.value)}
                aria-label="Oportunidade vinculada (opcional)"
                className="mt-1 w-full rounded-lg px-3 py-2 text-xs outline-none"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-1)",
                }}
              >
                <option value="">Tarefa manual avulsa (sem vínculo)</option>
                {opportunities.map((opp) => (
                  <option key={opp.id} value={opp.id}>
                    {formatOpportunityOption(opp)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="flex items-end md:col-span-3">
            <button
              type="submit"
              disabled={busyAction}
              className="btn-primary w-full rounded-lg px-4 py-2 text-xs"
            >
              Gerar rascunho .md
            </button>
          </div>
        </div>
        {localError && (
          <p role="alert" className="mt-2 text-xs" style={{ color: "var(--danger)" }}>
            {localError}
          </p>
        )}
      </form>

      {plans.length === 0 ? (
        <section className="mica-panel rounded-xl p-8 text-center">
          <p className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
            Nenhum rascunho gerado
          </p>
          <p className="mt-1.5 text-xs" style={{ color: "var(--text-2)" }}>
            Use o formulário acima para criar um plano Markdown revisável. O aplicativo apenas gera
            texto — nunca executa comandos nem altera arquivos do usuário.
          </p>
        </section>
      ) : (
        <div className="grid gap-4 lg:grid-cols-12">
          <aside className="space-y-2 lg:col-span-4" aria-label="Lista de planos Markdown">
            {plans.map((plan) => {
              const active = selectedPlan?.id === plan.id;
              return (
                <button
                  key={plan.id}
                  type="button"
                  onClick={() => setSelectedPlanId(plan.id)}
                  className="mica-panel block w-full rounded-xl p-3.5 text-left transition-colors"
                  style={{
                    borderColor: active ? "var(--accent)" : "var(--border)",
                    backgroundColor: active ? "var(--bg-surface-2)" : "var(--bg-surface)",
                  }}
                >
                  <p className="text-[13px] font-medium" style={{ color: "var(--text-1)" }}>
                    {plan.title}
                  </p>
                  <p className="font-mono-tabular mt-1 text-[11px]" style={{ color: "var(--text-3)" }}>
                    risco: {plan.risk} · status: {plan.status}
                  </p>
                </button>
              );
            })}
          </aside>

          {selectedPlan && (
            <section className="mica-panel rounded-xl p-5 lg:col-span-8" aria-label="Prévia do plano Markdown">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
                    {selectedPlan.title}
                  </h2>
                  <p className="text-[11px]" style={{ color: "var(--warn)" }}>
                    Nenhum script foi executado — apenas revisão manual.
                  </p>
                  {selectedPlanOpportunity && (
                    <p
                      data-testid="plan-linked-opportunity"
                      className="font-mono-tabular mt-0.5 text-[11px]"
                      style={{ color: "var(--text-3)" }}
                    >
                      Oportunidade vinculada: {selectedPlanOpportunity.rule_key}@
                      {selectedPlanOpportunity.rule_version}
                    </p>
                  )}
                </div>

                {/* Estritamente: Pré-visualizar .md, Exportar, Descartar (SEM botão Executar!) */}
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => setPreviewOpen((prev) => !prev)}
                    className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                  >
                    Pré-visualizar .md
                  </button>
                  <button
                    type="button"
                    onClick={onExportPlans}
                    className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                  >
                    Exportar
                  </button>
                  <button
                    type="button"
                    disabled={busyAction}
                    onClick={() => setPendingDiscardPlan(selectedPlan)}
                    className="btn-danger-outline rounded-lg px-3 py-1.5 text-xs"
                  >
                    Descartar
                  </button>
                </div>
              </div>

              {manualSteps.length > 0 && (
                <div className="mt-4 space-y-1.5">
                  <p className="text-[11px] font-medium uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
                    Checklist manual
                  </p>
                  {manualSteps.map((step, idx) => {
                    const key = `${selectedPlan.id}-${idx}`;
                    return (
                      <label key={key} className="flex items-start gap-2 text-xs" style={{ color: "var(--text-2)" }}>
                        <input
                          type="checkbox"
                          checked={Boolean(checkedSteps[key])}
                          onChange={(e) =>
                            setCheckedSteps((prev) => ({ ...prev, [key]: e.target.checked }))
                          }
                        />
                        <span>{step}</span>
                      </label>
                    );
                  })}
                </div>
              )}

              {previewOpen && (
                <pre
                  className="font-mono-tabular mt-4 max-h-80 overflow-auto whitespace-pre-wrap rounded-lg p-4 text-[11.5px] leading-relaxed"
                  style={{
                    backgroundColor: "var(--bg-root)",
                    border: "1px solid var(--border)",
                    color: "var(--text-1)",
                  }}
                >
                  {selectedPlan.plan_markdown}
                </pre>
              )}
            </section>
          )}
        </div>
      )}

      {/* Modal de confirmação antes de descartar rascunho salvo */}
      {pendingDiscardPlan && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="discard-plan-dialog-title"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 px-4"
          onClick={(event) => {
            if (event.target === event.currentTarget && !busyAction) {
              setPendingDiscardPlan(null);
            }
          }}
        >
          <div className="mica-elevated w-full max-w-lg rounded-2xl p-6">
            <h3
              id="discard-plan-dialog-title"
              className="font-display text-lg font-semibold"
              style={{ color: "var(--text-1)" }}
            >
              Confirmar descarte do rascunho
            </h3>
            <p className="mt-2 text-xs leading-relaxed" style={{ color: "var(--text-2)" }}>
              Esta ação remove permanentemente o plano Markdown abaixo e limpa o progresso salvo do
              seu checklist manual:
            </p>
            <p
              className="mt-2 rounded-lg px-3 py-2 text-xs font-medium"
              style={{
                backgroundColor: "var(--bg-root)",
                border: "1px solid var(--border-strong)",
                color: "var(--text-1)",
              }}
            >
              {pendingDiscardPlan.title}
            </p>
            <div className="mt-5 flex justify-end gap-2.5">
              <button
                type="button"
                disabled={busyAction}
                onClick={() => setPendingDiscardPlan(null)}
                className="btn-secondary rounded-lg px-4 py-2 text-xs"
              >
                Cancelar
              </button>
              <button
                type="button"
                disabled={busyAction}
                onClick={() => void handleConfirmDiscard()}
                className="btn-danger-outline rounded-lg px-4 py-2 text-xs font-semibold"
              >
                Confirmar descarte
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
