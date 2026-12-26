import { useCallback, useEffect, useRef, useState } from "react";
import { parseIpcError } from "../components/format";
import { healthDoctor, settingsGet, settingsUpdate } from "../ipc/client";
import type { DoctorReport, SettingsDto } from "../ipc/types";

const CPU_SLIDER_DEBOUNCE_MS = 300;
const IDLE_THRESHOLD_PRESETS = [60, 120, 180, 300, 600] as const;
const MIN_IDLE_THRESHOLD_SECS = 30;
const MAX_IDLE_THRESHOLD_SECS = 900;

const LOCKED_INTEGRATIONS = [
  {
    key: "lumen",
    name: "Lúmen",
    description: "Integração de agenda/foco mantida fora do MVP.",
  },
  {
    key: "segundamente",
    name: "Segundamente",
    description: "Exportação direta para base de conhecimento desativada.",
  },
  {
    key: "command",
    name: "Command",
    description: "Sincronização externa de tarefas travada em modo offline.",
  },
] as const;

interface SettingsPageProps {
  initialSettings?: SettingsDto | null;
  onSettingsChanged?: (next: SettingsDto) => void;
}

export function SettingsPage({
  initialSettings = null,
  onSettingsChanged,
}: SettingsPageProps = {}) {
  const [settings, setSettings] = useState<SettingsDto | null>(initialSettings);
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [sliderSaving, setSliderSaving] = useState(false);
  const [doctorBusy, setDoctorBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const [draftCpuLimit, setDraftCpuLimit] = useState<number>(initialSettings?.cpu_limit_pct ?? 5);
  const [draftIdleSecs, setDraftIdleSecs] = useState<string>(
    String(initialSettings?.idle_threshold_secs ?? 120),
  );

  const draftCpuLimitRef = useRef<number>(draftCpuLimit);
  const lastCommittedCpuRef = useRef<number>(initialSettings?.cpu_limit_pct ?? 5);
  const isPointerDraggingRef = useRef(false);
  const userEditedCpuRef = useRef(false);
  const userEditedIdleRef = useRef(false);
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const sliderSaveSeqRef = useRef(0);

  useEffect(() => {
    let active = true;
    settingsGet()
      .then((next) => {
        if (!active) return;
        setSettings(next);
        onSettingsChanged?.(next);
        if (!userEditedCpuRef.current) {
          setDraftCpuLimit(next.cpu_limit_pct);
          draftCpuLimitRef.current = next.cpu_limit_pct;
          lastCommittedCpuRef.current = next.cpu_limit_pct;
        }
        if (!userEditedIdleRef.current) {
          setDraftIdleSecs(String(next.idle_threshold_secs));
        }
      })
      .catch((err: unknown) => {
        if (!active) return;
        setFeedback({ kind: "error", text: parseIpcError(err) });
      });
    return () => {
      active = false;
    };
  }, [onSettingsChanged]);

  useEffect(() => {
    return () => {
      if (debounceTimerRef.current !== null) {
        clearTimeout(debounceTimerRef.current);
      }
    };
  }, []);

  const currentSettings = settings ?? initialSettings;

  const handleSavePatch = useCallback(
    async (
      patch: Parameters<typeof settingsUpdate>[0],
      options?: { isSlider?: boolean },
    ) => {
      const isSlider = options?.isSlider ?? false;
      const seq = isSlider ? ++sliderSaveSeqRef.current : 0;
      if (isSlider) {
        setSliderSaving(true);
      } else {
        setBusy(true);
      }
      setFeedback(null);
      try {
        const updated = await settingsUpdate(patch);
        if (!isSlider || seq === sliderSaveSeqRef.current) {
          setSettings(updated);
          onSettingsChanged?.(updated);
          lastCommittedCpuRef.current = updated.cpu_limit_pct;
          setDraftIdleSecs(String(updated.idle_threshold_secs));
          setFeedback({ kind: "ok", text: "Ajustes locais salvos com segurança." });
        }
      } catch (err) {
        if (isSlider && seq === sliderSaveSeqRef.current) {
          lastCommittedCpuRef.current = currentSettings?.cpu_limit_pct ?? 5;
        }
        setFeedback({ kind: "error", text: parseIpcError(err) });
      } finally {
        if (isSlider) {
          if (seq === sliderSaveSeqRef.current) {
            setSliderSaving(false);
          }
        } else {
          setBusy(false);
        }
      }
    },
    [currentSettings?.cpu_limit_pct, onSettingsChanged],
  );

  const clearCpuDebounce = useCallback(() => {
    if (debounceTimerRef.current !== null) {
      clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
  }, []);

  const commitCpuLimit = useCallback(
    (targetValue: number) => {
      clearCpuDebounce();
      if (!currentSettings) return;
      if (targetValue === lastCommittedCpuRef.current) return;
      lastCommittedCpuRef.current = targetValue;
      void handleSavePatch({ cpu_limit_pct: targetValue }, { isSlider: true });
    },
    [clearCpuDebounce, currentSettings, handleSavePatch],
  );

  const handleCpuSliderChange = (nextValue: number) => {
    userEditedCpuRef.current = true;
    draftCpuLimitRef.current = nextValue;
    setDraftCpuLimit(nextValue);
    clearCpuDebounce();
    if (!isPointerDraggingRef.current) {
      debounceTimerRef.current = setTimeout(() => {
        debounceTimerRef.current = null;
        commitCpuLimit(draftCpuLimitRef.current);
      }, CPU_SLIDER_DEBOUNCE_MS);
    }
  };

  const handleCpuSliderPointerDown = () => {
    isPointerDraggingRef.current = true;
    clearCpuDebounce();
  };

  const handleCpuSliderCommitInteraction = () => {
    isPointerDraggingRef.current = false;
    commitCpuLimit(draftCpuLimitRef.current);
  };

  const handleSelectIdlePreset = (secs: number) => {
    userEditedIdleRef.current = true;
    setDraftIdleSecs(String(secs));
    void handleSavePatch({ idle_threshold_secs: secs });
  };

  const handleCommitIdleInput = () => {
    const parsed = Number(draftIdleSecs.trim());
    if (
      !Number.isInteger(parsed) ||
      parsed < MIN_IDLE_THRESHOLD_SECS ||
      parsed > MAX_IDLE_THRESHOLD_SECS
    ) {
      setFeedback({
        kind: "error",
        text: `Informe um número inteiro entre ${MIN_IDLE_THRESHOLD_SECS} e ${MAX_IDLE_THRESHOLD_SECS} segundos.`,
      });
      return;
    }
    if (parsed === currentSettings?.idle_threshold_secs) return;
    void handleSavePatch({ idle_threshold_secs: parsed });
  };

  const handleRunDoctor = async () => {
    setDoctorBusy(true);
    setFeedback(null);
    try {
      const report = await healthDoctor();
      setDoctor(report);
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setDoctorBusy(false);
    }
  };

  return (
    <div className="space-y-6">
      <header>
        <p
          className="font-mono-tabular text-[11px] uppercase tracking-widest"
          style={{ color: "var(--text-3)" }}
        >
          Tela 11 · Ajustes e diagnóstico
        </p>
        <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
          Desempenho, acessibilidade e Doctor
        </h1>
        <p className="mt-1.5 max-w-2xl text-sm" style={{ color: "var(--text-2)" }}>
          Configure limites locais sem rede, mantenha integrações externas travadas no MVP e
          execute o diagnóstico redigido do sistema.
        </p>
      </header>

      {feedback && (
        <div
          role={feedback.kind === "error" ? "alert" : "status"}
          className="rounded-xl px-4 py-3 text-xs"
          style={{
            backgroundColor: feedback.kind === "error" ? "var(--danger-soft)" : "var(--ok-soft)",
            border: `1px solid ${
              feedback.kind === "error" ? "rgba(229, 107, 111, 0.4)" : "rgba(56, 201, 133, 0.35)"
            }`,
            color: feedback.kind === "error" ? "var(--danger)" : "var(--ok)",
          }}
        >
          {feedback.text}
        </div>
      )}

      <div className="grid gap-5 lg:grid-cols-12">
        {/* Limites de desempenho/bateria e acessibilidade */}
        <section className="mica-panel space-y-5 rounded-2xl p-5 lg:col-span-7" aria-label="Preferências locais">
          <div>
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Limites de desempenho e bateria
            </h2>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
              Operação leve em CPU, sem necessidade de GPU dedicada.
            </p>
          </div>

          <div className="space-y-4">
            <label className="block text-xs" style={{ color: "var(--text-2)" }}>
              <div className="flex items-center justify-between gap-2">
                <span>Limite máximo de CPU em sessão ativa</span>
                <span className="inline-flex items-center gap-2">
                  {sliderSaving && (
                    <span
                      data-testid="cpu-slider-saving"
                      className="text-[11px] font-normal"
                      style={{ color: "var(--text-3)" }}
                    >
                      Salvando…
                    </span>
                  )}
                  <span
                    data-testid="cpu-slider-value"
                    className="font-mono-tabular font-semibold"
                    style={{ color: "var(--text-1)" }}
                  >
                    {draftCpuLimit}%
                  </span>
                </span>
              </div>
              <input
                type="range"
                min={1}
                max={20}
                value={draftCpuLimit}
                disabled={!currentSettings}
                onPointerDown={handleCpuSliderPointerDown}
                onChange={(e) => handleCpuSliderChange(Number(e.target.value))}
                onPointerUp={handleCpuSliderCommitInteraction}
                onBlur={handleCpuSliderCommitInteraction}
                className="mt-2 w-full accent-[#6C8CFF]"
              />
            </label>

            {/* Tempo limite para considerar inatividade (idle) */}
            <div
              className="rounded-xl px-3.5 py-3"
              style={{
                backgroundColor: "var(--bg-surface-2)",
                border: "1px solid var(--border)",
              }}
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <label
                    htmlFor="idle-threshold-input"
                    className="block text-xs font-medium"
                    style={{ color: "var(--text-1)" }}
                  >
                    Tempo limite de inatividade (idle)
                  </label>
                  <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                    Intervalo sem interação antes de marcar o período como ocioso (30s a 900s).
                  </p>
                </div>
                <span
                  data-testid="idle-threshold-value"
                  className="font-mono-tabular text-xs font-semibold"
                  style={{ color: "var(--text-1)" }}
                >
                  {currentSettings?.idle_threshold_secs ?? 120}s
                </span>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                {IDLE_THRESHOLD_PRESETS.map((secs) => {
                  const active = (currentSettings?.idle_threshold_secs ?? 120) === secs;
                  return (
                    <button
                      key={secs}
                      type="button"
                      disabled={busy || !currentSettings}
                      aria-pressed={active}
                      onClick={() => handleSelectIdlePreset(secs)}
                      className="font-mono-tabular rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors"
                      style={{
                        backgroundColor: active ? "var(--accent-soft)" : "var(--bg-root)",
                        border: active
                          ? "1px solid var(--accent)"
                          : "1px solid var(--border-control)",
                        color: active ? "var(--text-1)" : "var(--text-2)",
                      }}
                    >
                      {secs}s
                    </button>
                  );
                })}
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                <input
                  id="idle-threshold-input"
                  type="number"
                  min={MIN_IDLE_THRESHOLD_SECS}
                  max={MAX_IDLE_THRESHOLD_SECS}
                  step={10}
                  aria-label="Tempo limite de inatividade em segundos"
                  data-testid="idle-threshold-input"
                  value={draftIdleSecs}
                  disabled={busy || !currentSettings}
                  onChange={(e) => {
                    userEditedIdleRef.current = true;
                    setDraftIdleSecs(e.target.value);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      handleCommitIdleInput();
                    }
                  }}
                  className="font-mono-tabular w-28 rounded-lg px-2.5 py-1.5 text-xs"
                  style={{
                    backgroundColor: "var(--bg-root)",
                    border: "1px solid var(--border-control)",
                    color: "var(--text-1)",
                  }}
                />
                <button
                  type="button"
                  disabled={busy || !currentSettings}
                  onClick={handleCommitIdleInput}
                  data-testid="idle-threshold-save-btn"
                  className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                >
                  Aplicar segundos
                </button>
              </div>

              <p className="mt-2 text-[11px]" style={{ color: "var(--text-3)" }}>
                Alterações no limite de inatividade passam a valer na próxima sessão iniciada.
              </p>
            </div>

            {[
              {
                key: "pause_on_battery_saver" as const,
                label: "Pausar automaticamente em economia de bateria",
                detail: "Evita impacto térmico ou de autonomia em notebook.",
                checked: currentSettings?.pause_on_battery_saver ?? true,
              },
              {
                key: "silent_alerts" as const,
                label: "Alertas silenciosos na bandeja",
                detail: "Sem pop-ups intrusivos ou sons durante foco.",
                checked: currentSettings?.silent_alerts ?? true,
              },
              {
                key: "reduced_motion" as const,
                label: "Movimento reduzido",
                detail: "Minimiza transições e animações da interface.",
                checked: currentSettings?.reduced_motion ?? false,
              },
              {
                key: "high_contrast" as const,
                label: "Alto contraste reforçado",
                detail: "Aumenta destaque de bordas e estados críticos.",
                checked: currentSettings?.high_contrast ?? false,
              },
            ].map((item) => (
              <label
                key={item.key}
                className="flex cursor-pointer items-center justify-between gap-4 rounded-xl px-3.5 py-3"
                style={{
                  backgroundColor: "var(--bg-surface-2)",
                  border: "1px solid var(--border)",
                }}
              >
                <div>
                  <p className="text-xs font-medium" style={{ color: "var(--text-1)" }}>
                    {item.label}
                  </p>
                  <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                    {item.detail}
                  </p>
                </div>
                <input
                  type="checkbox"
                  checked={item.checked}
                  disabled={busy || !currentSettings}
                  onChange={(e) => void handleSavePatch({ [item.key]: e.target.checked })}
                  className="h-4 w-4 accent-[#6C8CFF]"
                />
              </label>
            ))}
          </div>

          <div
            data-testid="settings-persistence-summary"
            className="rounded-xl px-3.5 py-3 text-[11.5px]"
            style={{
              backgroundColor: "var(--bg-root)",
              border: "1px solid var(--border)",
              color: "var(--text-2)",
            }}
          >
            Limites salvos localmente e ativos para
            futuras sessões de coleta local:{" "}
            <span className="font-mono-tabular" style={{ color: "var(--text-1)" }}>
              CPU ≤ {currentSettings?.cpu_limit_pct ?? 5}% · inatividade:{" "}
              {currentSettings?.idle_threshold_secs ?? 120}s · economia de bateria:{" "}
              {currentSettings?.pause_on_battery_saver ?? true ? "pausa ativa" : "desativada"} · alertas
              silenciosos: {currentSettings?.silent_alerts ?? true ? "ligados" : "desligados"}
            </span>
            .
          </div>
        </section>

        {/* Integrações externas travadas como Desativadas (AC19) */}
        <section className="mica-panel rounded-2xl p-5 lg:col-span-5" aria-label="Integrações externas">
          <div className="flex items-start justify-between gap-2">
            <div>
              <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
                Integrações externas
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
                Travadas como desativadas no MVP. Zero tokens, zero rede.
              </p>
            </div>
            <span
              className="font-mono-tabular shrink-0 rounded-md border px-2 py-0.5 text-[10.5px]"
              style={{
                borderColor: "var(--border-strong)",
                color: "var(--text-3)",
                backgroundColor: "var(--bg-root)",
              }}
            >
              Offline
            </span>
          </div>

          <ul className="mt-4 space-y-2.5">
            {LOCKED_INTEGRATIONS.map((item) => (
              <li
                key={item.key}
                data-testid={`integration-card-${item.key}`}
                className="flex items-center justify-between gap-3 rounded-xl px-3.5 py-3"
                style={{
                  backgroundColor: "var(--bg-surface-2)",
                  border: "1px solid var(--border)",
                }}
              >
                <div className="min-w-0">
                  <p className="text-xs font-semibold" style={{ color: "var(--text-1)" }}>
                    {item.name}
                  </p>
                  <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                    {item.description}
                  </p>
                </div>
                <span
                  className="font-mono-tabular shrink-0 rounded-full border px-2.5 py-1 text-[10.5px] font-medium"
                  style={{
                    borderColor: "var(--border-strong)",
                    color: "var(--text-3)",
                    backgroundColor: "rgba(255, 255, 255, 0.04)",
                  }}
                >
                  Desativadas
                </span>
              </li>
            ))}
          </ul>
        </section>
      </div>

      {/* Painel Doctor interativo */}
      <section className="mica-panel rounded-2xl p-5" aria-label="Diagnóstico Doctor">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Doctor (diagnóstico redigido)
            </h2>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
              Valida Windows 11, modo usuário, SQLite WAL, PolicyEngine, rede 0, tray e feature
              flags sem expor caminhos, processos ou apps bloqueados.
            </p>
          </div>
          <button
            type="button"
            disabled={doctorBusy}
            onClick={() => void handleRunDoctor()}
            className="btn-primary rounded-lg px-4 py-2 text-xs"
          >
            {doctorBusy ? "Verificando…" : "Executar diagnóstico"}
          </button>
        </div>

        {!doctor ? (
          <p className="mt-4 text-xs" style={{ color: "var(--text-3)" }}>
            Clique em “Executar diagnóstico” para rodar as verificações locais.
          </p>
        ) : (
          <div className="mt-4 space-y-2.5" data-testid="doctor-results">
            <div className="flex items-center gap-2 text-xs">
              <span style={{ color: "var(--text-3)" }}>Status geral:</span>
              <span
                className="font-mono-tabular font-semibold"
                style={{ color: doctor.all_ok ? "var(--ok)" : "var(--danger)" }}
              >
                {doctor.all_ok ? "PASS" : "ATENÇÃO"}
              </span>
              <span className="font-mono-tabular text-[11px]" style={{ color: "var(--text-3)" }}>
                · policy {doctor.policy_version}
              </span>
            </div>

            <ul className="grid gap-2 md:grid-cols-2">
              {doctor.checks.map((check) => (
                <li
                  key={check.key}
                  className="flex items-start justify-between gap-3 rounded-xl px-3.5 py-3"
                  style={{
                    backgroundColor: "var(--bg-surface-2)",
                    border: "1px solid var(--border)",
                  }}
                >
                  <div className="min-w-0">
                    <p className="font-mono-tabular text-xs font-semibold" style={{ color: "var(--text-1)" }}>
                      {check.key}
                    </p>
                    <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-2)" }}>
                      {check.detail}
                    </p>
                  </div>
                  <span
                    className="font-mono-tabular shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold"
                    style={{
                      backgroundColor: check.ok ? "var(--ok-soft)" : "var(--danger-soft)",
                      color: check.ok ? "var(--ok)" : "var(--danger)",
                    }}
                  >
                    {check.ok ? "PASS" : "FAIL"}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </section>
    </div>
  );
}
