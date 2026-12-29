import type { ReactNode } from "react";
import { formatCountdown, sessionStateMeta } from "./format";
import { StatusBadge } from "./StatusBadge";
import type { ScreenId, SessionSnapshot, TrayStatusDto } from "../ipc/types";

interface NavItem {
  id: ScreenId;
  code: string;
  label: string;
}

const ACTIVE_NAV_ITEMS: NavItem[] = [
  { id: "onboarding", code: "01", label: "Onboarding" },
  { id: "dashboard", code: "02", label: "Visão geral" },
  { id: "session", code: "03", label: "Nova sessão" },
  { id: "activity", code: "04", label: "Atividade" },
  { id: "opportunities", code: "05", label: "Oportunidades" },
  { id: "review", code: "06", label: "Revisão" },
  { id: "shortcuts", code: "07", label: "Atalhos" },
  { id: "automations", code: "08", label: "Automações" },
  { id: "reports", code: "09", label: "Relatórios" },
  { id: "privacy", code: "10", label: "Privacidade" },
  { id: "settings", code: "11", label: "Ajustes" },
];

const UPCOMING_NAV_ITEMS: Array<{ code: string; label: string; milestone: string }> = [];

interface AppShellProps {
  activeScreen: ScreenId;
  snapshot: SessionSnapshot;
  trayStatus: TrayStatusDto;
  hydrating?: boolean;
  backendUnavailable: boolean;
  globalError: string | null;
  isPreviewFallback: boolean;
  busyAction: boolean;
  onNavigate: (screen: ScreenId) => void;
  onOpenPalette: () => void;
  onDismissError: () => void;
  onPause: () => void;
  onResume: () => void;
  onStop: () => void;
  onResetSafeOff: () => void;
  children: ReactNode;
}

export function AppShell({
  activeScreen,
  snapshot,
  trayStatus,
  hydrating = false,
  backendUnavailable,
  globalError,
  isPreviewFallback,
  busyAction,
  onNavigate,
  onOpenPalette,
  onDismissError,
  onPause,
  onResume,
  onStop,
  onResetSafeOff,
  children,
}: AppShellProps) {
  const showHydrating = hydrating && !backendUnavailable;
  const meta = sessionStateMeta(snapshot.state);
  const indicatorHealthy = !backendUnavailable && trayStatus.indicator_healthy;
  const canPause = snapshot.state === "ACTIVE_METADATA";
  const canResume = snapshot.state === "PAUSED";
  const canStop =
    snapshot.state === "ACTIVE_METADATA" ||
    snapshot.state === "PAUSED" ||
    snapshot.state === "CONSENT_PENDING";
  const isSafeOff = snapshot.state === "SAFE_OFF";

  return (
    <div className="flex min-h-screen w-full flex-col" style={{ backgroundColor: "var(--bg-root)" }}>
      <a href="#main-content" className="skip-link">
        Pular para o conteúdo principal
      </a>
      {/* Barra superior estilo Windows 11 Obsidian Mica */}
      <header
        className="flex h-12 shrink-0 items-center justify-between gap-4 px-4"
        style={{
          backgroundColor: "var(--bg-sidebar)",
          borderBottom: "1px solid var(--border)",
        }}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div
            aria-hidden="true"
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-xs font-bold"
            style={{
              backgroundColor: "var(--bg-surface-2)",
              border: "1px solid var(--border-strong)",
              color: "var(--accent)",
            }}
          >
            SS
          </div>
          <div className="min-w-0">
            <p className="font-display truncate text-sm font-semibold leading-none" style={{ color: "var(--text-1)" }}>
              Second Sight
            </p>
            <p className="mt-0.5 truncate text-[11px]" style={{ color: "var(--text-3)" }}>
              Local-first · Somente metadados
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={onOpenPalette}
            className="btn-secondary flex items-center gap-2.5 rounded-lg px-3 py-1.5 text-xs"
            aria-keyshortcuts="Control+K"
          >
            <span style={{ color: "var(--text-2)" }}>Buscar ou ir para…</span>
            <kbd
              aria-hidden="true"
              className="font-mono-tabular rounded border px-1.5 py-0.5 text-[10px]"
              style={{ borderColor: "var(--border-strong)", color: "var(--text-3)" }}
            >
              Ctrl K
            </kbd>
          </button>

          <StatusBadge
            state={snapshot.state}
            unknown={backendUnavailable}
            loading={showHydrating}
            compact
            testId="topbar-state-badge"
          />
        </div>
      </header>

      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        {/* Sidebar fixa (228px em desktop) */}
        <aside
          aria-label="Navegação principal"
          className="mica-sidebar flex w-full shrink-0 flex-col justify-between p-3 md:w-[228px]"
        >
          <div className="space-y-5">
            <nav aria-label="Telas disponíveis">
              <p
                className="mb-1.5 px-2 text-[11px] font-medium uppercase tracking-wider"
                style={{ color: "var(--text-3)" }}
              >
                Navegação
              </p>
              <ul className="space-y-0.5">
                {ACTIVE_NAV_ITEMS.map((item) => {
                  const isActive = activeScreen === item.id;
                  return (
                    <li key={item.id}>
                      <button
                        type="button"
                        onClick={() => onNavigate(item.id)}
                        aria-current={isActive ? "page" : undefined}
                        className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors"
                        style={{
                          backgroundColor: isActive ? "var(--bg-surface-2)" : "transparent",
                          color: isActive ? "var(--text-1)" : "var(--text-2)",
                          border: isActive ? "1px solid var(--border-strong)" : "1px solid transparent",
                          fontWeight: isActive ? 600 : 400,
                        }}
                      >
                        <span
                          className="font-mono-tabular text-[11px]"
                          style={{ color: isActive ? "var(--accent)" : "var(--text-3)" }}
                        >
                          {item.code}
                        </span>
                        <span className="truncate">{item.label}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </nav>

            {UPCOMING_NAV_ITEMS.length > 0 && (
              <div className="hidden md:block" style={{ borderTop: "1px solid var(--border)", paddingTop: "12px" }}>
                <p
                  className="mb-1.5 px-2 text-[11px] font-medium uppercase tracking-wider"
                  style={{ color: "var(--text-3)" }}
                >
                  Próximas fatias
                </p>
                <ul className="space-y-0.5" aria-label="Telas planejadas">
                  {UPCOMING_NAV_ITEMS.map((item) => (
                    <li
                      key={item.code}
                      className="flex items-center justify-between px-2.5 py-1.5 text-xs"
                      style={{ color: "var(--text-3)" }}
                    >
                      <span className="flex items-center gap-2">
                        <span className="font-mono-tabular text-[10px]">{item.code}</span>
                        <span>{item.label}</span>
                      </span>
                      <span className="font-mono-tabular text-[10px]">{item.milestone}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>

          {/* Cartão persistente de estado real do ConsentManager / Tray */}
          <section
            aria-label="Estado do ConsentManager e bandeja"
            className="mica-panel mt-4 rounded-xl p-3"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
                Sessão / Tray
              </span>
              <span
                className="font-mono-tabular text-xs font-semibold"
                style={{
                  color: backendUnavailable
                    ? "var(--danger)"
                    : showHydrating
                      ? "var(--text-3)"
                      : meta.textColor,
                }}
                data-testid="sidebar-countdown"
              >
                {backendUnavailable
                  ? "Indisponível"
                  : showHydrating
                    ? "…"
                    : canPause || canResume
                      ? formatCountdown(trayStatus.remaining_seconds)
                      : meta.shortLabel}
              </span>
            </div>

            <div className="mt-2">
              <StatusBadge
                state={snapshot.state}
                unknown={backendUnavailable}
                loading={showHydrating}
                testId="sidebar-state-badge"
              />
            </div>

            <p className="mt-2 text-[11.5px] leading-snug" style={{ color: backendUnavailable ? "var(--danger)" : "var(--text-2)" }}>
              {backendUnavailable
                ? "Estado desconhecido — Backend indisponível. Não é possível confirmar se há coleta ativa."
                : showHydrating
                  ? "Carregando estado local…"
                  : meta.description}
            </p>

            <div className="mt-2 flex items-center justify-between text-[11px]" style={{ color: "var(--text-3)" }}>
              <span>Indicador</span>
              <span
                data-testid="sidebar-indicator-status"
                style={{
                  color: showHydrating
                    ? "var(--text-3)"
                    : indicatorHealthy
                      ? "var(--ok)"
                      : "var(--danger)",
                }}
              >
                {backendUnavailable
                  ? "Indisponível"
                  : showHydrating
                    ? "Verificando…"
                    : indicatorHealthy
                      ? "Saudável"
                      : "Falha"}
              </span>
            </div>

            {isPreviewFallback && (
              <p
                className="mt-2 rounded-md px-2 py-1 text-[10.5px]"
                style={{
                  backgroundColor: "rgba(108, 140, 255, 0.08)",
                  color: "var(--text-2)",
                  border: "1px solid var(--border)",
                }}
              >
                Modo preview local (sem runtime Tauri)
              </p>
            )}

            <div className="mt-3 flex flex-col gap-1.5">
              {canPause && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={onPause}
                  className="btn-secondary w-full rounded-lg px-2.5 py-1.5 text-xs"
                >
                  Pausar agora
                </button>
              )}
              {canResume && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={onResume}
                  className="btn-primary w-full rounded-lg px-2.5 py-1.5 text-xs"
                >
                  Retomar sessão
                </button>
              )}
              {canStop && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={onStop}
                  className="btn-danger-outline w-full rounded-lg px-2.5 py-1.5 text-xs"
                >
                  Encerrar sessão
                </button>
              )}
              {isSafeOff && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={onResetSafeOff}
                  className="btn-primary w-full rounded-lg px-2.5 py-1.5 text-xs"
                >
                  Resetar para OFF
                </button>
              )}
              {!canPause && !canResume && !canStop && !isSafeOff && (
                <button
                  type="button"
                  onClick={() => onNavigate("session")}
                  className="btn-primary w-full rounded-lg px-2.5 py-1.5 text-xs"
                >
                  Configurar sessão
                </button>
              )}
            </div>
          </section>
        </aside>

        {/* Área principal */}
        <main id="main-content" tabIndex={-1} className="min-w-0 flex-1 overflow-y-auto px-5 py-6 md:px-8">
          <div className="mx-auto max-w-6xl">
            {(backendUnavailable || globalError) && (
              <div
                role="alert"
                data-testid="global-error-banner"
                className="mb-5 flex flex-wrap items-start justify-between gap-3 rounded-xl px-4 py-3 text-xs"
                style={{
                  backgroundColor: "var(--danger-soft)",
                  border: "1px solid rgba(229, 107, 111, 0.4)",
                  color: "var(--danger)",
                }}
              >
                <div className="min-w-0 flex-1">
                  {backendUnavailable && (
                    <p className="font-semibold">
                      Estado desconhecido — Backend indisponível
                    </p>
                  )}
                  {globalError && (
                    <p className={backendUnavailable ? "mt-0.5 opacity-95" : "font-medium"}>
                      {globalError}
                    </p>
                  )}
                </div>
                {globalError && (
                  <button
                    type="button"
                    onClick={onDismissError}
                    aria-label="Dispensar erro"
                    className="btn-secondary shrink-0 rounded-lg px-2.5 py-1 text-[11px]"
                    style={{ color: "var(--text-1)" }}
                  >
                    Dispensar
                  </button>
                )}
              </div>
            )}
            {showHydrating && (
              <div
                role="status"
                aria-live="polite"
                data-testid="startup-hydrating-banner"
                className="mb-5 flex items-center gap-2.5 rounded-xl px-4 py-2.5 text-xs"
                style={{
                  backgroundColor: "var(--accent-soft)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-2)",
                }}
              >
                <span
                  aria-hidden="true"
                  className="h-2 w-2 animate-pulse rounded-full"
                  style={{ backgroundColor: "var(--accent)" }}
                />
                <span>Carregando estado local…</span>
              </div>
            )}
            <div
              aria-busy={showHydrating || undefined}
              className={showHydrating ? "opacity-65 transition-opacity" : "transition-opacity"}
            >
              {children}
            </div>
          </div>
        </main>
      </div>
    </div>
  );
}