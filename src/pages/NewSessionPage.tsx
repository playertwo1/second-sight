import { useEffect, useMemo, useRef, useState } from "react";
import {
  durationMinutesValue,
  formatDurationMinutes,
  friendlyAppMeta,
  HARD_DENY_CATEGORIES,
} from "../components/format";
import { handleRovingKeyDown } from "../components/rovingFocus";
import { StatusBadge } from "../components/StatusBadge";
import type {
  AllowedDurationMinutes,
  ConsentPreview,
  SessionSnapshot,
} from "../ipc/types";

interface NewSessionPageProps {
  snapshot: SessionSnapshot;
  backendUnavailable?: boolean;
  availableApps: string[];
  preview: ConsentPreview | null;
  busyAction: boolean;
  onRequestPreview: (appKeys: string[], durationMinutes: AllowedDurationMinutes) => void;
  onConfirmPreview: (previewId: string) => void;
  onCancelPreview: () => void;
  onResetSafeOff: () => void;
  onStopSession: () => void;
}

const DURATION_OPTIONS: AllowedDurationMinutes[] = ["M15", "M30", "M60", "M90"];

export function NewSessionPage({
  snapshot,
  backendUnavailable = false,
  availableApps,
  preview,
  busyAction,
  onRequestPreview,
  onConfirmPreview,
  onCancelPreview,
  onResetSafeOff,
  onStopSession,
}: NewSessionPageProps) {
  const [selectedApps, setSelectedApps] = useState<string[]>(() =>
    availableApps.filter((k) => ["code", "obsidian", "figma", "explorer"].includes(k)),
  );
  const initializedRef = useRef(selectedApps.length > 0);
  const durationRadioRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const [duration, setDuration] = useState<AllowedDurationMinutes>("M30");
  const [search, setSearch] = useState("");

  useEffect(() => {
    if (!initializedRef.current && availableApps.length > 0) {
      const defaults = availableApps.filter((k) =>
        ["code", "obsidian", "figma", "explorer"].includes(k),
      );
      setSelectedApps(defaults.length > 0 ? defaults : availableApps.slice(0, 3));
      initializedRef.current = true;
    }
  }, [availableApps]);

  const filteredApps = useMemo(() => {
    const q = search.trim().toLowerCase();
    return availableApps.filter((key) => {
      if (!q) return true;
      const meta = friendlyAppMeta(key);
      return (
        key.toLowerCase().includes(q) ||
        meta.label.toLowerCase().includes(q) ||
        meta.group.toLowerCase().includes(q)
      );
    });
  }, [availableApps, search]);

  const toggleApp = (key: string) => {
    setSelectedApps((prev) =>
      prev.includes(key) ? prev.filter((item) => item !== key) : [...prev, key],
    );
  };

  const isLockedState =
    snapshot.state === "ACTIVE_METADATA" ||
    snapshot.state === "PAUSED" ||
    snapshot.state === "SAFE_OFF";

  const dialRatio = durationMinutesValue(duration) / 90;
  const dialR = 38;
  const dialCirc = 2 * Math.PI * dialR;
  const dialOffset = dialCirc * (1 - dialRatio);

  return (
    <div className="space-y-5">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-widest" style={{ color: "var(--text-3)" }}>
            Tela 03 · Consentimento explícito
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Nova sessão de metadados
          </h1>
          <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
            Fluxo em 2 passos: gere um preview verificável com hash do escopo e confirme explicitamente.
          </p>
        </div>
        <StatusBadge state={snapshot.state} unknown={backendUnavailable} testId="session-state-badge" />
      </header>

      {snapshot.state === "SAFE_OFF" && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl p-4 text-xs"
          style={{
            backgroundColor: "var(--danger-soft)",
            border: "1px solid rgba(229,107,111,0.4)",
            color: "var(--danger)",
          }}
        >
          <div>
            <p className="font-semibold">Sessão interrompida por proteção (SAFE_OFF)</p>
            <p className="mt-0.5 opacity-90">
              Reset manual leva exclusivamente para OFF antes de qualquer nova sessão.
            </p>
          </div>
          <button type="button" disabled={busyAction} onClick={onResetSafeOff} className="btn-primary rounded-lg px-3.5 py-2 text-xs">
            Resetar para OFF
          </button>
        </div>
      )}

      <div className="grid gap-5 lg:grid-cols-12">
        {/* Allowlist interativa */}
        <section className="mica-panel rounded-2xl p-5 lg:col-span-7" aria-label="Allowlist de aplicativos permitidos">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                Aplicativos permitidos ({selectedApps.length})
              </h2>
              <p className="text-xs" style={{ color: "var(--text-2)" }}>
                Carregados do catálogo positivo <span className="font-mono-tabular">KnownSafe</span> em Rust.
              </p>
            </div>
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Filtrar apps…"
              aria-label="Filtrar aplicativos permitidos"
              className="rounded-lg px-3 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--bg-root)",
                border: "1px solid var(--border-control)",
                color: "var(--text-1)",
              }}
            />
          </div>

          <div className="mt-4 grid gap-2 sm:grid-cols-2">
            {filteredApps.map((appKey) => {
              const meta = friendlyAppMeta(appKey);
              const checked = selectedApps.includes(appKey);
              return (
                <label
                  key={appKey}
                  className="flex cursor-pointer items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 transition-colors"
                  style={{
                    backgroundColor: checked ? "var(--accent-soft)" : "var(--bg-root)",
                    border: checked ? "1px solid rgba(108,140,255,0.45)" : "1px solid var(--border)",
                    opacity: isLockedState ? 0.55 : 1,
                  }}
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={isLockedState || Boolean(preview)}
                      onChange={() => toggleApp(appKey)}
                      className="h-4 w-4 accent-[#6C8CFF]"
                    />
                    <div className="min-w-0">
                      <p className="truncate text-xs font-medium" style={{ color: "var(--text-1)" }}>
                        {meta.label}
                      </p>
                      <p className="truncate text-[10.5px]" style={{ color: "var(--text-3)" }}>
                        {meta.group} · <span className="font-mono-tabular">{appKey}</span>
                      </p>
                    </div>
                  </div>
                </label>
              );
            })}
          </div>
        </section>

        {/* Duração + Preview / Confirmação */}
        <section className="mica-panel flex flex-col justify-between rounded-2xl p-5 lg:col-span-5" aria-label="Duração e confirmação">
          <div>
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Duração limitada
            </h2>
            <p className="text-xs" style={{ color: "var(--text-2)" }}>
              Ao término, a sessão encerra automaticamente sem retomada.
            </p>

            <div className="mt-4 flex items-center gap-4">
              <div className="relative flex h-24 w-24 shrink-0 items-center justify-center">
                <svg viewBox="0 0 96 96" className="h-full w-full -rotate-90" aria-hidden="true">
                  <circle cx="48" cy="48" r={dialR} fill="none" stroke="rgba(255,255,255,0.07)" strokeWidth="7" />
                  <circle
                    cx="48"
                    cy="48"
                    r={dialR}
                    fill="none"
                    stroke="#6C8CFF"
                    strokeWidth="7"
                    strokeLinecap="round"
                    strokeDasharray={dialCirc}
                    strokeDashoffset={dialOffset}
                  />
                </svg>
                <span className="font-mono-tabular absolute text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                  {durationMinutesValue(duration)}m
                </span>
              </div>

              <div
                role="radiogroup"
                aria-label="Selecionar duração da sessão"
                className="grid flex-1 grid-cols-2 gap-1.5 rounded-xl p-1"
                style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border-control)" }}
              >
                {DURATION_OPTIONS.map((opt, idx) => {
                  const selected = duration === opt;
                  const disabled = isLockedState || Boolean(preview);
                  return (
                    <button
                      key={opt}
                      ref={(el) => {
                        durationRadioRefs.current[idx] = el;
                      }}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={selected ? 0 : -1}
                      disabled={disabled}
                      onClick={() => setDuration(opt)}
                      onKeyDown={(e) =>
                        handleRovingKeyDown(e, {
                          items: DURATION_OPTIONS,
                          currentIndex: idx,
                          orientation: "both",
                          isDisabled: () => isLockedState || Boolean(preview),
                          onSelect: (nextOpt) => setDuration(nextOpt),
                          itemRefs: durationRadioRefs,
                        })
                      }
                      className="font-mono-tabular rounded-lg py-2 text-xs font-medium transition-colors"
                      style={{
                        backgroundColor: selected ? "var(--bg-surface-2)" : "transparent",
                        color: selected ? "var(--text-1)" : "var(--text-2)",
                        border: selected ? "1px solid var(--border-control)" : "1px solid transparent",
                      }}
                    >
                      {formatDurationMinutes(opt)}
                    </button>
                  );
                })}
              </div>
            </div>

            {preview && (
              <div
                data-testid="consent-preview-card"
                className="mt-5 rounded-xl p-4 text-xs"
                style={{
                  backgroundColor: "var(--accent-soft)",
                  border: "1px solid rgba(108,140,255,0.4)",
                }}
              >
                <p className="font-semibold" style={{ color: "var(--text-1)" }}>
                  Passo 2 de 2 · Revisão de escopo
                </p>
                <dl className="mt-2.5 space-y-1.5">
                  <div className="flex justify-between gap-2">
                    <dt style={{ color: "var(--text-2)" }}>Modo</dt>
                    <dd className="font-mono-tabular font-medium" style={{ color: "var(--text-1)" }}>
                      {preview.mode}
                    </dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt style={{ color: "var(--text-2)" }}>Apps autorizados</dt>
                    <dd className="font-mono-tabular" style={{ color: "var(--text-1)" }}>
                      {preview.allowed_app_ids.length}
                    </dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt style={{ color: "var(--text-2)" }}>Duração</dt>
                    <dd className="font-mono-tabular" style={{ color: "var(--text-1)" }}>
                      {formatDurationMinutes(preview.duration)}
                    </dd>
                  </div>
                  <div className="pt-1">
                    <dt className="text-[11px]" style={{ color: "var(--text-2)" }}>
                      Assinatura do escopo (SHA-256)
                    </dt>
                    <dd
                      data-testid="preview-scope-sha"
                      className="font-mono-tabular mt-0.5 break-all rounded px-2 py-1 text-[10.5px]"
                      style={{ backgroundColor: "var(--bg-root)", color: "var(--accent)" }}
                    >
                      {preview.policy_scope_sha256}
                    </dd>
                  </div>
                </dl>
              </div>
            )}
          </div>

          <div className="mt-5 flex flex-col gap-2">
            {preview ? (
              <>
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => onConfirmPreview(preview.preview_id)}
                  className="btn-primary w-full rounded-lg px-4 py-2.5 text-xs"
                >
                  Confirmar e iniciar sessão
                </button>
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={onCancelPreview}
                  className="btn-secondary w-full rounded-lg px-4 py-2 text-xs"
                >
                  Cancelar preview
                </button>
              </>
            ) : snapshot.state === "ACTIVE_METADATA" || snapshot.state === "PAUSED" ? (
              <button type="button" disabled={busyAction} onClick={onStopSession} className="btn-danger-outline w-full rounded-lg px-4 py-2.5 text-xs">
                Encerrar sessão atual
              </button>
            ) : (
              <button
                type="button"
                disabled={busyAction || isLockedState || selectedApps.length === 0}
                onClick={() => onRequestPreview(selectedApps, duration)}
                className="btn-primary w-full rounded-lg px-4 py-2.5 text-xs"
              >
                Solicitar preview de consentimento
              </button>
            )}
          </div>
        </section>
      </div>

      {/* Categorias com bloqueio rígido (AC28) */}
      <section className="mica-panel rounded-2xl p-5" aria-label="Categorias bloqueadas rígidas">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Categorias com bloqueio rígido
            </h2>
            <p className="text-xs" style={{ color: "var(--text-2)" }}>
              Travadas no núcleo Rust. Não podem ser habilitadas pela interface.
            </p>
          </div>
          <span
            className="font-mono-tabular rounded-full border px-2.5 py-0.5 text-[11px] font-medium"
            style={{
              backgroundColor: "var(--danger-soft)",
              color: "var(--danger)",
              borderColor: "rgba(229,107,111,0.35)",
            }}
          >
            BLOQUEADO
          </span>
        </div>

        <ul className="mt-4 grid gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
          {HARD_DENY_CATEGORIES.map((cat) => (
            <li
              key={cat.id}
              className="flex items-start justify-between gap-2 rounded-xl px-3 py-2.5"
              style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border)" }}
            >
              <div>
                <p className="text-xs font-medium" style={{ color: "var(--text-1)" }}>
                  {cat.title}
                </p>
                <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                  {cat.description}
                </p>
              </div>
              <span
                aria-label="Bloqueado"
                className="font-mono-tabular shrink-0 rounded border px-1.5 py-0.5 text-[10px]"
                style={{
                  borderColor: "rgba(229,107,111,0.3)",
                  color: "var(--danger)",
                }}
              >
                BLOQ
              </span>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}