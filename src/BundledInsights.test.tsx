import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";
import { AutomationsPage } from "./pages/AutomationsPage";
import { NewSessionPage } from "./pages/NewSessionPage";
import { OnboardingPage } from "./pages/OnboardingPage";
import { ReportsPage } from "./pages/ReportsPage";
import type { AutomationPlanDto, SessionSnapshot, WeeklyReportKpisDto } from "./ipc/types";

const BASE_SNAPSHOT: SessionSnapshot = {
  schema_version: 1,
  session_id: null,
  consent_id: null,
  state: "OFF",
  mode: "OFF",
  policy_version: "policy-v1",
  policy_scope_sha256: "",
  allowed_app_ids: [],
  planned_ms: 0,
  started_at_ms: null,
  expires_at_ms: 0,
  ended_at_ms: null,
  stop_reason: null,
};

const EMPTY_KPIS: WeeklyReportKpisDto = {
  sessions_count: 0,
  total_active_ms: 0,
  total_idle_ms: 0,
  total_unobserved_ms: 0,
  average_coverage_pct: 0,
  transitions_count: 0,
  validated_opportunities: 0,
  measured_trials_count: 0,
  total_measured_gain_ms: 0,
  daily_series: [],
  data_source: "empty",
};

describe("Bundled Active Insights — A11y, Idle Timeout & Session Switcher", () => {
  beforeEach(() => {
    setIpcTransport(createMockIpcTransport());
  });

  afterEach(() => {
    cleanup();
    setIpcTransport(null);
  });

  it("exibe skip link para #main-content, botão da paleta com rótulo alinhado e role='img' nos círculos SVG do Dashboard", async () => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);

    const skipLink = screen.getByRole("link", { name: "Pular para o conteúdo principal" });
    expect(skipLink.getAttribute("href")).toBe("#main-content");

    const main = document.getElementById("main-content");
    expect(main).not.toBeNull();
    expect(main?.getAttribute("tabindex")).toBe("-1");

    const paletteBtn = screen.getByRole("button", { name: /^Buscar ou ir para…/ });
    expect(paletteBtn).toBeTruthy();

    await waitFor(() => {
      expect(screen.getByText("Ritmo de atividade autorizada")).toBeTruthy();
    });

    const chart = screen.getByRole("img", { name: "Gráfico de área de ritmo" });
    const circles = chart.querySelectorAll("circle[tabindex='0']");
    expect(circles.length).toBeGreaterThan(0);
    for (const circle of circles) {
      expect(circle.getAttribute("role")).toBe("img");
      expect(circle.getAttribute("aria-label")).toBeTruthy();
    }
  });

  it("CommandPalette implementa combobox WAI-ARIA, aria-activedescendant e opções sem botão aninhado", async () => {
    render(<App />);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const dialog = await screen.findByRole("dialog", { name: "Busca rápida de navegação e ações" });
    const combobox = within(dialog).getByRole("combobox", { name: "Buscar tela ou ação" });

    expect(combobox.getAttribute("aria-expanded")).toBe("true");
    expect(combobox.getAttribute("aria-controls")).toBe("command-palette-listbox");
    const firstActiveId = combobox.getAttribute("aria-activedescendant");
    expect(firstActiveId).toBeTruthy();

    const options = within(dialog).getAllByRole("option");
    expect(options.length).toBeGreaterThan(1);
    expect(options[0].id).toBe(firstActiveId);
    for (const opt of options) {
      expect(opt.tagName).toBe("LI");
      expect(opt.querySelector("button")).toBeNull();
    }

    fireEvent.keyDown(combobox, { key: "ArrowDown" });
    expect(combobox.getAttribute("aria-activedescendant")).toBe(options[1].id);
  });

  it("prende foco, fecha com Escape/backdrop e restaura foco nos modais da PrivacyPage", async () => {
    render(<App />);

    fireEvent.click(screen.getByRole("button", { name: /Privacidade/ }));
    const deleteTrigger = await screen.findByRole("button", { name: "Excluir dados locais…" });
    deleteTrigger.focus();
    fireEvent.click(deleteTrigger);

    const dialog = await screen.findByRole("dialog", { name: "Confirmar exclusão em cascata" });
    expect(dialog.contains(document.activeElement)).toBe(true);

    // Tab a partir do último elemento focado envolve de volta para o primeiro.
    const focusables = dialog.querySelectorAll<HTMLElement>(
      'button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
    );
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    last.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(document.activeElement).toBe(first);

    // Escape fecha o modal e restaura o foco no botão acionador.
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Confirmar exclusão em cascata" })).toBeNull();
    });
    expect(document.activeElement).toBe(deleteTrigger);

    // Clique no backdrop fecha o modal de restauração.
    const restoreTrigger = screen.getByRole("button", { name: "Restaurar backup local" });
    fireEvent.click(restoreTrigger);
    const restoreDialog = await screen.findByRole("dialog", {
      name: "Confirmar restauração de backup local",
    });
    fireEvent.click(restoreDialog);
    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Confirmar restauração de backup local" }),
      ).toBeNull();
    });
  });

  it("bloqueia fechamento por Escape ou backdrop no modal de descarte da AutomationsPage quando busyAction=true", async () => {
    const plan: AutomationPlanDto = {
      id: "plan-1",
      task_id: "task-1",
      title: "Plano revisável — Teste",
      plan_markdown: "# Teste\n1. Passo 1",
      risk: "low",
      status: "draft",
      created_at: "2026-12-22T09:00:00Z",
    };

    const { rerender } = render(
      <AutomationsPage
        plans={[plan]}
        busyAction={false}
        onDraftPlan={vi.fn(async () => true)}
        onDiscardPlan={vi.fn(async () => true)}
        onExportPlans={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Descartar" }));
    const dialog = await screen.findByRole("dialog", { name: "Confirmar descarte do rascunho" });

    // Simula ação em andamento (busyAction=true): Escape e clique no backdrop não devem fechar.
    rerender(
      <AutomationsPage
        plans={[plan]}
        busyAction={true}
        onDraftPlan={vi.fn(async () => true)}
        onDiscardPlan={vi.fn(async () => true)}
        onExportPlans={vi.fn()}
      />,
    );

    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(dialog);
    expect(screen.getByRole("dialog", { name: "Confirmar descarte do rascunho" })).toBeTruthy();
  });

  it("navega por teclado (roving focus) em tablists de OnboardingPage e ActivityPage e radiogroups de NewSessionPage e ReportsPage", async () => {
    // 1. OnboardingPage tablist
    const { unmount } = render(
      <OnboardingPage sessionState="OFF" onNavigate={vi.fn()} />,
    );
    const observedTab = screen.getByRole("tab", { name: "O que é observado" });
    const neverTab = screen.getByRole("tab", { name: "Nunca coletado" });
    expect(observedTab.getAttribute("tabindex")).toBe("0");
    expect(neverTab.getAttribute("tabindex")).toBe("-1");
    expect(observedTab.getAttribute("aria-controls")).toBe("onboarding-privacy-panel");

    observedTab.focus();
    fireEvent.keyDown(observedTab, { key: "ArrowRight" });
    expect(neverTab.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(neverTab);
    expect(screen.getByRole("tabpanel").getAttribute("aria-labelledby")).toBe("onboarding-tab-never");
    unmount();

    // 2. NewSessionPage radiogroup (normal + locked/disabled)
    const { rerender: rerenderNewSession, unmount: unmountNewSession } = render(
      <NewSessionPage
        snapshot={BASE_SNAPSHOT}
        availableApps={["code"]}
        preview={null}
        busyAction={false}
        onRequestPreview={vi.fn()}
        onConfirmPreview={vi.fn()}
        onCancelPreview={vi.fn()}
        onResetSafeOff={vi.fn()}
        onStopSession={vi.fn()}
      />,
    );
    const radio30 = screen.getByRole("radio", { name: "30 min" });
    const radio60 = screen.getByRole("radio", { name: "60 min" });
    const radio15 = screen.getByRole("radio", { name: "15 min" });
    expect(radio30.getAttribute("aria-checked")).toBe("true");
    radio30.focus();
    fireEvent.keyDown(radio30, { key: "ArrowRight" });
    expect(radio60.getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(radio60);
    fireEvent.keyDown(radio60, { key: "Home" });
    expect(radio15.getAttribute("aria-checked")).toBe("true");

    // Quando travado (ACTIVE_METADATA), opções desabilitadas não mudam seleção.
    rerenderNewSession(
      <NewSessionPage
        snapshot={{ ...BASE_SNAPSHOT, state: "ACTIVE_METADATA" }}
        availableApps={["code"]}
        preview={null}
        busyAction={false}
        onRequestPreview={vi.fn()}
        onConfirmPreview={vi.fn()}
        onCancelPreview={vi.fn()}
        onResetSafeOff={vi.fn()}
        onStopSession={vi.fn()}
      />,
    );
    fireEvent.keyDown(radio15, { key: "ArrowRight" });
    expect(radio15.getAttribute("aria-checked")).toBe("true");
    unmountNewSession();

    // 3. ReportsPage radiogroup
    const { unmount: unmountReports } = render(
      <ReportsPage
        kpis={EMPTY_KPIS}
        exportPreview={null}
        exportReceipt={null}
        busyAction={false}
        onGeneratePreview={vi.fn(async () => {})}
        onConfirmExport={vi.fn(async () => {})}
        onLoadDemo={vi.fn()}
      />,
    );
    const sessionsRadio = screen.getByRole("radio", { name: "Relatório de sessões" });
    const plansRadio = screen.getByRole("radio", { name: "Planos revisáveis (.md)" });
    sessionsRadio.focus();
    fireEvent.keyDown(sessionsRadio, { key: "ArrowRight" });
    expect(plansRadio.getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(plansRadio);
    unmountReports();

    // 4. ActivityPage tablist (roving focus + target size min-h-[28px])
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Atividade/ }));
    const allTab = await screen.findByRole("tab", { name: "Todos" });
    const activeTab = screen.getByRole("tab", { name: "Ativo" });
    expect(allTab.className).toContain("min-h-[28px]");
    allTab.focus();
    fireEvent.keyDown(allTab, { key: "ArrowRight" });
    expect(activeTab.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(activeTab);
  });

  it("persiste tempo limite de inatividade (idle) na SettingsPage e rejeita valores fora de 30..=900s", async () => {
    const mock = createMockIpcTransport();
    setIpcTransport(mock);

    await expect(
      mock.invoke("settings_update", { patch: { idle_threshold_secs: 15 } }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });
    await expect(
      mock.invoke("settings_update", { patch: { idle_threshold_secs: 901 } }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Ajustes/ }));

    expect((await screen.findByTestId("idle-threshold-value")).textContent).toBe("120s");
    expect(
      screen.getByText(
        "Alterações no limite de inatividade passam a valer na próxima sessão iniciada.",
      ),
    ).toBeTruthy();

    // Seleciona preset 300s e verifica persistência.
    fireEvent.click(screen.getByRole("button", { name: "300s" }));
    await waitFor(() => {
      expect(screen.getByTestId("idle-threshold-value").textContent).toBe("300s");
      expect(screen.getByTestId("settings-persistence-summary").textContent).toContain(
        "inatividade: 300s",
      );
    });

    // Tenta valor inválido no campo numérico.
    const input = screen.getByTestId("idle-threshold-input") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "10" } });
    fireEvent.click(screen.getByTestId("idle-threshold-save-btn"));
    expect((await screen.findByRole("alert")).textContent).toContain("30 e 900 segundos");
  });

  it("alterna entre sessões históricas no Dashboard e na Atividade e volta para a mais recente se a sessão selecionada for excluída", async () => {
    const olderSessionId = "00000000-0000-4000-8000-0000000000a1";
    const newerSessionId = "00000000-0000-4000-8000-0000000000b2";

    setIpcTransport(
      createMockIpcTransport({
        seedSessions: [
          {
            session: {
              id: olderSessionId,
              started_at: "2026-12-20T08:00:00Z",
              ended_at: "2026-12-20T08:30:00Z",
              state: "OFF",
            },
            intervals: [
              {
                id: "int-old-1",
                session_id: olderSessionId,
                app_id: "mock-figma",
                app_key: "figma",
                app_label: "Figma",
                start_ms: 0,
                end_ms: 1_200_000,
                duration_ms: 1_200_000,
                state: "active",
                quality: "observed",
              },
            ],
          },
          {
            session: {
              id: newerSessionId,
              started_at: "2026-12-21T10:00:00Z",
              ended_at: "2026-12-21T10:30:00Z",
              state: "OFF",
            },
            intervals: [
              {
                id: "int-new-1",
                session_id: newerSessionId,
                app_id: "mock-code",
                app_key: "code",
                app_label: "VS Code",
                start_ms: 0,
                end_ms: 1_800_000,
                duration_ms: 1_800_000,
                state: "active",
                quality: "observed",
              },
            ],
          },
        ],
      }),
    );

    render(<App />);

    // Carrega inicialmente na sessão mais recente (VS Code).
    await waitFor(() => {
      expect(screen.getByTestId("session-switcher")).toBeTruthy();
      expect(screen.getByText("VS Code")).toBeTruthy();
    });

    const prevBtn = screen.getByRole("button", { name: "Sessão anterior" }) as HTMLButtonElement;
    const nextBtn = screen.getByRole("button", { name: "Próxima sessão" }) as HTMLButtonElement;
    expect(nextBtn.disabled).toBe(true);
    expect(prevBtn.disabled).toBe(false);

    // Navega para a sessão anterior (Figma).
    fireEvent.click(prevBtn);
    await waitFor(() => {
      expect(screen.getByText("Figma")).toBeTruthy();
      expect(screen.getByTestId("session-switcher-historical-badge")).toBeTruthy();
    });
    expect(prevBtn.disabled).toBe(true);
    expect(nextBtn.disabled).toBe(false);

    // A seleção permanece sincronizada ao ir para a tela de Atividade.
    fireEvent.click(screen.getByRole("button", { name: /Atividade/ }));
    await waitFor(() => {
      expect(screen.getByTestId("session-switcher-historical-badge")).toBeTruthy();
      expect(screen.getAllByText("Figma").length).toBeGreaterThan(0);
    });

    // Exclui a sessão histórica selecionada na Tela 10 (Privacidade).
    fireEvent.click(screen.getByRole("button", { name: /Privacidade/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Excluir dados locais…" }));
    const deleteDialog = await screen.findByRole("dialog", { name: "Confirmar exclusão em cascata" });
    fireEvent.click(within(deleteDialog).getByRole("button", { name: "Por sessão" }));
    const sessionSelect = within(deleteDialog).getByRole("combobox", {
      name: "Sessão armazenada para excluir",
    });
    fireEvent.change(sessionSelect, { target: { value: olderSessionId } });
    fireEvent.click(within(deleteDialog).getByRole("button", { name: "Confirmar exclusão" }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Confirmar exclusão em cascata" })).toBeNull();
    });

    // Voltando ao Dashboard, a seleção foi resetada automaticamente para a sessão mais recente (VS Code).
    fireEvent.click(screen.getByRole("button", { name: /Visão geral/ }));
    await waitFor(() => {
      expect(screen.getByText("VS Code")).toBeTruthy();
      expect(screen.queryByTestId("session-switcher-historical-badge")).toBeNull();
    });
  });
});
