import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { formatOpportunityStatusLabel, formatVerdictLabel } from "./components/format";
import { FIXTURE_DEMO_SESSION_ID } from "./components/SessionSwitcher";
import { coalesceTimelineBlocks, findIntervalAtTimestamp } from "./components/timeline";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";
import { ActivityPage } from "./pages/ActivityPage";
import { AutomationsPage } from "./pages/AutomationsPage";
import { DashboardPage } from "./pages/DashboardPage";
import { NewSessionPage } from "./pages/NewSessionPage";
import { OnboardingPage } from "./pages/OnboardingPage";
import { OpportunitiesPage } from "./pages/OpportunitiesPage";
import { OpportunityDetailPage } from "./pages/OpportunityDetailPage";
import { PrivacyPage } from "./pages/PrivacyPage";
import { ReportsPage } from "./pages/ReportsPage";
import { ShortcutsPage } from "./pages/ShortcutsPage";
import type {
  AutomationPlanDto,
  DashboardSummaryDto,
  IntervalDto,
  OpportunityDto,
  SessionSnapshot,
  TrayStatusDto,
  WeeklyReportKpisDto,
} from "./ipc/types";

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
    fireEvent.click(within(deleteDialog).getByRole("radio", { name: "Por sessão" }));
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

  it("pagina tabela com 1.200+ intervalos em 50 linhas/página, usa busca binária no scrubber, coalesce blocos sem mesclar unobserved e reseta página ao filtrar", () => {
    // Gera 1.200 intervalos alternando blocos ativos, ociosos e lacunas não observadas.
    const denseIntervals: IntervalDto[] = [];
    let cursor = 0;
    for (let i = 0; i < 1200; i += 1) {
      const duration = 5_000;
      const isUnobserved = i >= 500 && i < 520;
      const isIdle = i >= 800 && i < 820;
      const state = isUnobserved ? "unobserved" : isIdle ? "idle" : "active";
      denseIntervals.push({
        id: `int-${i}`,
        session_id: "dense-session",
        app_id: isUnobserved || isIdle ? null : "app-code",
        app_key: isUnobserved || isIdle ? null : "code",
        app_label: isUnobserved ? null : isIdle ? null : "VS Code",
        start_ms: cursor,
        end_ms: cursor + duration,
        duration_ms: duration,
        state,
        quality: isUnobserved ? "gap" : isIdle ? "estimated_idle" : "observed",
      });
      cursor += duration;
    }

    // Verifica helper de coalescência: <= 120 blocos por lane de mesmo estado e nunca mescla unobserved com active/idle.
    const coalesced = coalesceTimelineBlocks(denseIntervals, 0, cursor, 120);
    expect(coalesced.length).toBeLessThanOrEqual(125);
    const unobservedBlocks = coalesced.filter((b) => b.state === "unobserved");
    expect(unobservedBlocks.length).toBeGreaterThan(0);
    for (const blk of unobservedBlocks) {
      expect(blk.start_ms).toBeGreaterThanOrEqual(500 * 5_000);
      expect(blk.end_ms).toBeLessThanOrEqual(520 * 5_000);
    }

    // Verifica busca binária em limites, meio e intervalo de duração zero (start_ms === end_ms).
    expect(findIntervalAtTimestamp([], 100)).toBeNull();
    expect(findIntervalAtTimestamp(denseIntervals, 505 * 5_000)?.state).toBe("unobserved");
    expect(findIntervalAtTimestamp(denseIntervals, cursor)?.id).toBe("int-1199");
    const zeroDur: IntervalDto[] = [
      {
        id: "zero-1",
        session_id: "s0",
        app_id: "app-code",
        app_key: "code",
        app_label: "VS Code",
        start_ms: 1000,
        end_ms: 1000,
        duration_ms: 0,
        state: "active",
        quality: "observed",
      },
    ];
    expect(findIntervalAtTimestamp(zeroDur, 1000)?.id).toBe("zero-1");

    render(
      <ActivityPage
        intervals={denseIntervals}
        dataSource="session"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );

    // Cabeçalho exibe o total completo (1200), mas tabela renderiza apenas 50 linhas por página.
    expect(screen.getByText("Intervalos registrados (1200)")).toBeTruthy();
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 1 de 24");
    const table = screen.getByRole("table");
    expect(within(table).getAllByRole("row").length).toBe(51); // 1 header + 50 rows

    // Swimlane de VS Code é coalescida para <= 120 blocos visuais.
    const appLane = document.querySelector('[data-lane-kind="app"]');
    expect(appLane).not.toBeNull();
    expect(appLane?.querySelectorAll('[data-testid="swimlane-block"]').length).toBeLessThanOrEqual(120);

    // Scrubber via busca binária atualiza o tooltip para o bloco unobserved no meio da sessão.
    const scrubber = screen.getByRole("slider", { name: "Scrubber da linha do tempo" });
    fireEvent.change(scrubber, { target: { value: String(505 * 5_000) } });
    expect(screen.getByTestId("activity-scrubber-tooltip").textContent).toContain(
      "Intervalo não observado",
    );

    // Avança para página 2 e depois troca o filtro -> página reseta para página 1.
    const nextBtn = screen.getByRole("button", { name: "Próxima página" });
    const prevBtn = screen.getByRole("button", { name: "Página anterior" }) as HTMLButtonElement;
    expect(prevBtn.disabled).toBe(true);
    fireEvent.click(nextBtn);
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 2 de 24");
    expect(prevBtn.disabled).toBe(false);

    // Filtra para "Não observado" (20 itens -> 1 página, sem controles de paginação) e volta para "Todos" (Página 1).
    fireEvent.click(screen.getByRole("tab", { name: "Não observado" }));
    expect(screen.getByText("Intervalos registrados (20)")).toBeTruthy();
    expect(within(screen.getByRole("table")).getAllByRole("row").length).toBe(21);
    expect(screen.queryByTestId("activity-pagination-status")).toBeNull();

    fireEvent.click(screen.getByRole("tab", { name: "Todos" }));
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 1 de 24");
  });

  it("localiza rótulos de veredito/status, oculta rule_key@rule_version e exige confirmação acessível com Escape ao descartar oportunidade", async () => {
    expect(formatVerdictLabel("useful")).toBe("Útil");
    expect(formatVerdictLabel("not_applicable")).toBe("Não se aplica");
    expect(formatVerdictLabel("dismiss")).toBe("Descartada");
    expect(formatOpportunityStatusLabel("open")).toBe("Aberta");
    expect(formatOpportunityStatusLabel("reviewed")).toBe("Revisada");
    expect(formatOpportunityStatusLabel("dismissed")).toBe("Descartada");

    const opp: OpportunityDto = {
      id: "opp-1",
      session_id: "sess-1",
      rule_key: "R01_CONTEXT_SWITCH",
      rule_version: 2,
      kind: "shortcut",
      hypothesis: "Alternância frequente entre editor e explorador pode ser reduzida com paleta rápida.",
      confidence: "medium",
      status: "dismissed",
      observation_kind: "metadata",
      evidence_id: "ev-1",
      interval_count: 12,
      count: 6,
      window_ms: 600_000,
      coverage_bps: 8500,
      coverage_pct: 85,
      bounded_range: "00:00–10:00",
      limitation: "Somente metadados locais",
      next_action: "Testar atalho Ctrl+P",
      created_at: "2026-12-26T00:00:00Z",
      review_note: null,
      review_verdict: "dismiss",
    };

    const onReview = vi.fn().mockResolvedValue(true);

    render(
      <OpportunityDetailPage
        opportunity={opp}
        trials={[]}
        trialSummary={null}
        busyAction={false}
        onReview={onReview}
        onRecordTrial={vi.fn().mockResolvedValue(undefined)}
        onLoadTrials={vi.fn().mockResolvedValue(undefined)}
        onNavigate={vi.fn()}
      />,
    );

    // Exibe hipótese limpa sem expor rule_key@rule_version nem enums crus em inglês.
    expect(screen.getByText(opp.hypothesis)).toBeTruthy();
    expect(screen.queryByText(/R01_CONTEXT_SWITCH@2/)).toBeNull();
    const statusText = screen.getByTestId("review-verdict-status").textContent ?? "";
    expect(statusText).toContain("Descartada");
    expect(statusText).not.toContain("dismiss");

    // Preenche nota voluntária e clica em Descartar -> abre modal sem chamar onReview ainda.
    const noteInput = screen.getByLabelText("Nota voluntária") as HTMLTextAreaElement;
    fireEvent.change(noteInput, { target: { value: "Não relevante para minha rotina" } });

    const discardBtn = screen.getByRole("button", { name: "Descartar" });
    discardBtn.focus();
    fireEvent.click(discardBtn);
    expect(onReview).not.toHaveBeenCalled();

    const dialog = await screen.findByRole("dialog", { name: "Confirmar descarte da oportunidade" });
    expect(dialog.contains(document.activeElement)).toBe(true);

    // Escape cancela, fecha o modal, restaura o foco e preserva a nota voluntária.
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Confirmar descarte da oportunidade" })).toBeNull();
    });
    expect(onReview).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(discardBtn);
    expect(noteInput.value).toBe("Não relevante para minha rotina");

    // Reabre e confirma -> chama onReview("opp-1", "dismiss", nota) e limpa safeNote após sucesso.
    fireEvent.click(discardBtn);
    const reopened = await screen.findByRole("dialog", { name: "Confirmar descarte da oportunidade" });
    fireEvent.click(within(reopened).getByRole("button", { name: "Confirmar descarte" }));

    await waitFor(() => {
      expect(onReview).toHaveBeenCalledWith("opp-1", "dismiss", "Não relevante para minha rotina");
      expect(screen.queryByRole("dialog", { name: "Confirmar descarte da oportunidade" })).toBeNull();
    });
    expect(noteInput.value).toBe("");
  });

  it("remove prefixos Tela 01–04 e jargão técnico de Rust/SQLite nas telas de Onboarding, Dashboard, Nova Sessão e Atividade", () => {
    const emptySummary: DashboardSummaryDto = {
      session_state: "OFF",
      session_id: null,
      active_ms: 0,
      idle_ms: 0,
      unobserved_ms: 0,
      total_ms: 0,
      coverage_pct: 0,
      transitions: 0,
      app_breakdown: [],
      rhythm_buckets: [],
      data_source: "empty",
    };
    const idleTray: TrayStatusDto = {
      state: "OFF",
      label: "Second Sight — Desligado",
      remaining_seconds: 0,
      indicator_healthy: true,
    };

    const { unmount: unmountOnboarding } = render(
      <OnboardingPage sessionState="OFF" onNavigate={vi.fn()} />,
    );
    expect(screen.getByText("Consentimento inicial")).toBeTruthy();
    expect(screen.queryByText(/Tela 01/)).toBeNull();
    const diagram = screen.getByRole("img", { name: /Lista de bloqueio.*Apps permitidos.*Armazenamento local/ });
    expect(diagram.textContent).toContain("Lista de bloqueio");
    expect(diagram.textContent).toContain("Apps permitidos");
    expect(diagram.textContent).toContain("Armazenamento local");
    expect(diagram.textContent).not.toContain("HardDenyList");
    expect(diagram.textContent).not.toContain("KnownSafe");
    expect(diagram.textContent).not.toContain("SQLite WAL");
    unmountOnboarding();

    const { unmount: unmountDashboard } = render(
      <DashboardPage
        snapshot={BASE_SNAPSHOT}
        trayStatus={idleTray}
        summary={emptySummary}
        intervals={[]}
        busyAction={false}
        onNavigate={vi.fn()}
        onLoadDemo={vi.fn()}
        onPause={vi.fn()}
        onResume={vi.fn()}
        onStop={vi.fn()}
      />,
    );
    expect(screen.getByText("Visão geral")).toBeTruthy();
    expect(screen.queryByText(/Tela 02/)).toBeNull();
    unmountDashboard();

    const { unmount: unmountSession } = render(
      <NewSessionPage
        snapshot={BASE_SNAPSHOT}
        availableApps={["code", "obsidian"]}
        preview={null}
        busyAction={false}
        onRequestPreview={vi.fn()}
        onConfirmPreview={vi.fn()}
        onCancelPreview={vi.fn()}
        onResetSafeOff={vi.fn()}
        onStopSession={vi.fn()}
      />,
    );
    expect(screen.getByText("Consentimento explícito")).toBeTruthy();
    expect(screen.queryByText(/Tela 03/)).toBeNull();
    expect(screen.getByText("Aplicativos autorizados para coleta de metadados.")).toBeTruthy();
    expect(
      screen.getByText("Bloqueadas por padrão de privacidade. Não podem ser ativadas pela interface."),
    ).toBeTruthy();
    expect(screen.queryByText(/KnownSafe/)).toBeNull();
    expect(screen.queryByText(/núcleo Rust/)).toBeNull();
    unmountSession();

    const { unmount: unmountActivity } = render(
      <ActivityPage
        intervals={[]}
        dataSource="empty"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );
    expect(screen.getByText("Linha do tempo")).toBeTruthy();
    expect(screen.queryByText(/Tela 04/)).toBeNull();
    unmountActivity();
  });

  it("invalida preview de exportação ao alterar opções, suporta Cancelar preview e seleção seletiva de sessões", async () => {
    const realSessionId = "11111111-1111-4000-8000-000000000001";
    const demoSessionId = "00000000-0000-4000-8000-0000000000d0";
    setIpcTransport(
      createMockIpcTransport({
        preloadFixture: true,
        seedSessions: [
          {
            session: {
              id: realSessionId,
              started_at: "2026-12-23T14:00:00Z",
              ended_at: "2026-12-23T14:30:00Z",
              state: "OFF",
            },
            intervals: [
              {
                id: "iv-real-1",
                session_id: realSessionId,
                app_id: "mock-code",
                app_key: "code",
                app_label: "VS Code",
                start_ms: 0,
                end_ms: 300_000,
                duration_ms: 300_000,
                state: "active",
                quality: "observed",
              },
            ],
          },
        ],
      }),
    );

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Relatórios/ }));

    // 1. Gera preview com todas as sessões (2 registros).
    fireEvent.click(await screen.findByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByText(/2 registro\(s\)/)).toBeTruthy();
    });

    // 2. Alterar formato limpa o preview ativo e exibe aviso de invalidação.
    fireEvent.click(screen.getByRole("button", { name: ".json" }));
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();
      expect(screen.getByTestId("export-preview-invalidated-notice")).toBeTruthy();
    });

    // 3. Selecionar sessões + Excluir demo exporta apenas a sessão real (1 registro, sem demoSessionId).
    fireEvent.click(screen.getByRole("radio", { name: "Selecionar sessões" }));
    fireEvent.click(screen.getByRole("button", { name: "Excluir demo" }));
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByText(/1 registro\(s\)/)).toBeTruthy();
    });
    const jsonPreviewEl = screen.getByRole("button", { name: "Confirmar exportação" })
      .closest("div")?.parentElement;
    expect(jsonPreviewEl?.textContent).toContain(realSessionId);
    expect(jsonPreviewEl?.textContent).not.toContain(demoSessionId);

    // 4. Botão Cancelar preview descarta o card de preview sem erro.
    fireEvent.click(screen.getByRole("button", { name: "Cancelar preview" }));
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();
    });

    // 5. Seleção manual permite selecionar apenas a sessão demo e invalida preview ao alterar destino.
    fireEvent.click(screen.getByRole("button", { name: "Selecionar todas" }));
    const checkboxes = screen.getAllByRole("checkbox") as HTMLInputElement[];
    expect(checkboxes.length).toBe(2);
    // Desmarca a sessão real (mais recente, índice 0) mantendo apenas a demo.
    fireEvent.click(checkboxes[0]);
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByText(/1 registro\(s\)/)).toBeTruthy();
    });
    const destInput = screen.getByTestId("export-destination-input");
    fireEvent.change(destInput, { target: { value: "C:\\Users\\Public\\Documents\\custom.json" } });
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();
      expect(screen.getByTestId("export-preview-invalidated-notice")).toBeTruthy();
    });
  });

  it("faz rollback de selectedSessionId ao falhar troca de sessão e exibe SessionSwitcher em Oportunidades", async () => {
    const newerId = "22222222-2222-4000-8000-000000000001";
    const olderId = "22222222-2222-4000-8000-000000000002";
    let failOlderSwitch = true;

    const baseMock = createMockIpcTransport({
      seedSessions: [
        {
          session: {
            id: newerId,
            started_at: "2026-12-23T15:00:00Z",
            ended_at: "2026-12-23T15:30:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "iv-newer",
              session_id: newerId,
              app_id: "mock-code",
              app_key: "code",
              app_label: "VS Code",
              start_ms: 0,
              end_ms: 60_000,
              duration_ms: 60_000,
              state: "active",
              quality: "observed",
            },
          ],
          opportunities: [
            {
              id: "opp-newer",
              session_id: newerId,
              rule_key: "R01",
              rule_version: 1,
              kind: "r01_pair_alternation",
              hypothesis: "Hipótese da sessão mais recente",
              confidence: "low",
              status: "needs_confirmation",
              observation_kind: "authorized_app_transitions",
              evidence_id: "ev-newer",
              interval_count: 4,
              count: 3,
              window_ms: 300_000,
              coverage_bps: 9000,
              coverage_pct: 90,
              bounded_range: "0..60000ms",
              limitation: "O que não sabemos: apenas metadados.",
              next_action: "Confirmar.",
              created_at: "2026-12-23T15:30:00Z",
              review_note: null,
              review_verdict: null,
            },
          ],
        },
        {
          session: {
            id: olderId,
            started_at: "2026-12-22T09:00:00Z",
            ended_at: "2026-12-22T09:30:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "iv-older",
              session_id: olderId,
              app_id: "mock-figma",
              app_key: "figma",
              app_label: "Figma",
              start_ms: 0,
              end_ms: 60_000,
              duration_ms: 60_000,
              state: "active",
              quality: "observed",
            },
          ],
          opportunities: [
            {
              id: "opp-older",
              session_id: olderId,
              rule_key: "R02",
              rule_version: 1,
              kind: "r02_short_returns",
              hypothesis: "Hipótese da sessão histórica",
              confidence: "low",
              status: "needs_confirmation",
              observation_kind: "authorized_short_returns",
              evidence_id: "ev-older",
              interval_count: 5,
              count: 4,
              window_ms: 300_000,
              coverage_bps: 9000,
              coverage_pct: 90,
              bounded_range: "0..60000ms",
              limitation: "O que não sabemos: apenas metadados.",
              next_action: "Confirmar.",
              created_at: "2026-12-22T09:30:00Z",
              review_note: null,
              review_verdict: null,
            },
          ],
        },
      ],
    });

    setIpcTransport({
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (
          failOlderSwitch &&
          command === "activity_get_dashboard_summary" &&
          args?.sessionId === olderId
        ) {
          throw { code: "STORAGE_FULL", message: "Falha simulada ao carregar sessão histórica" };
        }
        return baseMock.invoke<T>(command, args);
      },
    });

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Oportunidades/ }));

    const switcher = (await screen.findByTestId("session-switcher-select")) as HTMLSelectElement;
    expect(switcher.value).toBe(newerId);
    expect(screen.getAllByText("Hipótese da sessão mais recente").length).toBeGreaterThan(0);

    // Tentativa que falha: seletor faz rollback para newerId e exibe alerta.
    fireEvent.change(switcher, { target: { value: olderId } });
    await waitFor(() => {
      expect(screen.getByText(/Falha simulada ao carregar sessão histórica/)).toBeTruthy();
    });
    expect(switcher.value).toBe(newerId);

    // Tentativa bem-sucedida atualiza oportunidades para a sessão histórica.
    failOlderSwitch = false;
    fireEvent.change(switcher, { target: { value: olderId } });
    await waitFor(() => {
      expect(screen.getAllByText("Hipótese da sessão histórica").length).toBeGreaterThan(0);
    });
    expect(switcher.value).toBe(olderId);
  });

  it("filtra ActivityPage por aplicativo permitido e duração mínima de forma sincronizada entre swimlanes e tabela, com reset de estado vazio e troca de sessão", () => {
    const sessionAIntervals: IntervalDto[] = [
      {
        id: "a-code-short",
        session_id: "sess-a",
        app_id: "app-code",
        app_key: "code",
        app_label: "VS Code",
        start_ms: 0,
        end_ms: 3_000,
        duration_ms: 3_000,
        state: "active",
        quality: "observed",
      },
      {
        id: "a-code-long",
        session_id: "sess-a",
        app_id: "app-code",
        app_key: "code",
        app_label: "VS Code",
        start_ms: 3_000,
        end_ms: 75_000,
        duration_ms: 72_000,
        state: "active",
        quality: "observed",
      },
      {
        id: "a-figma-medium",
        session_id: "sess-a",
        app_id: "app-figma",
        app_key: "figma",
        app_label: "Figma",
        start_ms: 75_000,
        end_ms: 95_000,
        duration_ms: 20_000,
        state: "active",
        quality: "observed",
      },
      {
        id: "a-idle",
        session_id: "sess-a",
        app_id: null,
        app_key: null,
        app_label: null,
        start_ms: 95_000,
        end_ms: 105_000,
        duration_ms: 10_000,
        state: "idle",
        quality: "estimated_idle",
      },
      {
        id: "a-unobserved",
        session_id: "sess-a",
        app_id: null,
        app_key: null,
        app_label: null,
        start_ms: 105_000,
        end_ms: 120_000,
        duration_ms: 15_000,
        state: "unobserved",
        quality: "gap",
      },
    ];

    const sessionBIntervals: IntervalDto[] = [
      {
        id: "b-obsidian-1",
        session_id: "sess-b",
        app_id: "app-obsidian",
        app_key: "obsidian",
        app_label: "Obsidian",
        start_ms: 0,
        end_ms: 120_000,
        duration_ms: 120_000,
        state: "active",
        quality: "observed",
      },
    ];

    const { rerender } = render(
      <ActivityPage
        intervals={sessionAIntervals}
        dataSource="session"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );

    const appSelect = screen.getByTestId("activity-app-filter") as HTMLSelectElement;
    const durationSelect = screen.getByTestId("activity-duration-filter") as HTMLSelectElement;

    // Opções derivadas estritamente de app_key/app_label permitidos; idle e unobserved preservados com "all".
    expect(Array.from(appSelect.options).map((o) => o.value)).toEqual(["all", "figma", "code"]);
    expect(document.querySelectorAll("[data-lane-key]")).toHaveLength(4);
    expect(document.querySelector('[data-lane-kind="idle"]')).not.toBeNull();
    expect(document.querySelector('[data-lane-kind="unobserved"]')).not.toBeNull();
    expect(screen.getByText("Intervalos registrados (5)")).toBeTruthy();

    // Filtra por aplicativo permitido ("code") -> swimlanes e tabela mostram apenas VS Code (2 intervalos).
    fireEvent.change(appSelect, { target: { value: "code" } });
    expect(document.querySelectorAll("[data-lane-key]")).toHaveLength(1);
    expect(document.querySelector('[data-lane-key="code"]')).not.toBeNull();
    expect(document.querySelector('[data-lane-kind="idle"]')).toBeNull();
    expect(document.querySelector('[data-lane-kind="unobserved"]')).toBeNull();
    expect(screen.getByText("Intervalos registrados (2)")).toBeTruthy();
    expect(within(screen.getByRole("table")).getAllByRole("row")).toHaveLength(3);

    // Combina com duração mínima >= 60s -> mantém apenas a-code-long (72s) em swimlanes e tabela.
    fireEvent.change(durationSelect, { target: { value: "60000" } });
    expect(document.querySelectorAll('[data-testid="swimlane-block"]')).toHaveLength(1);
    expect(screen.getByText("Intervalos registrados (1)")).toBeTruthy();
    expect(within(screen.getByRole("table")).getAllByRole("row")).toHaveLength(2);

    // Combina com duração mínima >= 5m -> 0 resultados, exibe estado vazio e botão "Limpar filtros".
    fireEvent.change(durationSelect, { target: { value: "300000" } });
    expect(screen.getByTestId("activity-swimlanes-empty")).toBeTruthy();
    expect(screen.getByTestId("activity-table-empty")).toBeTruthy();
    expect(screen.getByText("Intervalos registrados (0)")).toBeTruthy();
    expect(document.querySelectorAll("[data-lane-key]")).toHaveLength(0);

    // Um clique em "Limpar filtros" restaura estado, app, duração, swimlanes e tabela.
    fireEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(appSelect.value).toBe("all");
    expect(durationSelect.value).toBe("0");
    expect(document.querySelectorAll("[data-lane-key]")).toHaveLength(4);
    expect(screen.getByText("Intervalos registrados (5)")).toBeTruthy();

    // Filtro de duração mínima sozinho (>= 15s) filtra corretamente across active/unobserved e oculta idle (10s) e code-short (3s).
    fireEvent.change(durationSelect, { target: { value: "15000" } });
    expect(screen.getByText("Intervalos registrados (3)")).toBeTruthy();
    expect(document.querySelector('[data-lane-kind="idle"]')).toBeNull();
    expect(document.querySelector('[data-lane-kind="unobserved"]')).not.toBeNull();
    expect(document.querySelectorAll('[data-testid="swimlane-block"]')).toHaveLength(3);

    // Seleciona "figma" e troca de sessão para uma sessão sem Figma -> selectedAppKey reseta para "all".
    fireEvent.change(durationSelect, { target: { value: "0" } });
    fireEvent.change(appSelect, { target: { value: "figma" } });
    expect(appSelect.value).toBe("figma");

    rerender(
      <ActivityPage
        intervals={sessionBIntervals}
        dataSource="session"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );
    expect(appSelect.value).toBe("all");
    expect(Array.from(appSelect.options).map((o) => o.value)).toEqual(["all", "obsidian"]);
    expect(screen.getByText("Intervalos registrados (1)")).toBeTruthy();
    expect(document.querySelector('[data-lane-key="obsidian"]')).not.toBeNull();
  });

  it("reseta paginação da tabela de ActivityPage para página 1 ao alterar filtro de aplicativo ou duração mínima", () => {
    const manyIntervals: IntervalDto[] = Array.from({ length: 120 }, (_, i) => {
      const isCode = i % 2 === 0;
      const duration = i < 10 ? 2_000 : 10_000;
      const start = i * 10_000;
      return {
        id: `pag-${i}`,
        session_id: "sess-pag",
        app_id: isCode ? "app-code" : "app-figma",
        app_key: isCode ? "code" : "figma",
        app_label: isCode ? "VS Code" : "Figma",
        start_ms: start,
        end_ms: start + duration,
        duration_ms: duration,
        state: "active",
        quality: "observed",
      };
    });

    render(
      <ActivityPage
        intervals={manyIntervals}
        dataSource="session"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );

    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 1 de 3");
    fireEvent.click(screen.getByRole("button", { name: "Próxima página" }));
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 2 de 3");

    // Alterar duração mínima reseta para Página 1.
    fireEvent.change(screen.getByTestId("activity-duration-filter"), { target: { value: "5000" } });
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 1 de 3");

    // Avança para Página 2 e altera filtro de aplicativo -> reseta para Página 1.
    fireEvent.click(screen.getByRole("button", { name: "Próxima página" }));
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 2 de 3");
    fireEvent.change(screen.getByTestId("activity-app-filter"), { target: { value: "code" } });
    expect(screen.getByTestId("activity-pagination-status").textContent).toContain("Página 1 de 2");
  });

  it("atende aos 5 critérios WCAG 2.2 restantes (SC 2.5.3, SVG contrast, foco em barras de ReportsPage, aria-pressed/aria-current)", async () => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    const { unmount } = render(<App />);

    // SC 2.5.3: AppShell search button tem nome acessível igual ao texto visível e kbd oculto.
    const searchBtn = screen.getByRole("button", { name: "Buscar ou ir para…" });
    expect(searchBtn.getAttribute("aria-keyshortcuts")).toBe("Control+K");
    const kbd = searchBtn.querySelector("kbd");
    expect(kbd?.getAttribute("aria-hidden")).toBe("true");

    // SC 2.5.3: CommandPalette close button inclui 'Esc' no nome acessível.
    fireEvent.click(searchBtn);
    const closeBtn = await screen.findByRole("button", { name: /^Esc/ });
    expect(closeBtn.getAttribute("aria-keyshortcuts")).toBe("Escape");
    fireEvent.click(closeBtn);
    unmount();

    // ReportsPage: barras focáveis por teclado com aria-label, sem #5D6370, e botões de formato com aria-pressed.
    const kpisWithSeries: WeeklyReportKpisDto = {
      ...EMPTY_KPIS,
      sessions_count: 1,
      total_active_ms: 1_800_000,
      average_coverage_pct: 92,
      daily_series: [
        {
          label: "S1",
          active_ms: 1_800_000,
          idle_ms: 120_000,
          unobserved_ms: 0,
          coverage_pct: 92,
        },
      ],
      data_source: "fixture_demo",
    };
    const { container: reportsContainer, unmount: unmountReports } = render(
      <ReportsPage
        kpis={kpisWithSeries}
        exportPreview={null}
        exportReceipt={null}
        busyAction={false}
        onGeneratePreview={vi.fn(async () => undefined)}
        onConfirmExport={vi.fn(async () => undefined)}
        onLoadDemo={vi.fn()}
      />,
    );
    expect(reportsContainer.innerHTML).not.toContain("#5D6370");
    const barGroup = screen.getByRole("img", { name: /S1: 30 min ativo, 92% cobertura/ });
    expect(barGroup.getAttribute("tabindex")).toBe("0");
    fireEvent.focus(barGroup);
    expect(screen.getByText(/S1: 30 min ativo · 92% cobertura/)).toBeTruthy();

    const mdBtn = screen.getByRole("button", { name: ".md" });
    const jsonBtn = screen.getByRole("button", { name: ".json" });
    expect(mdBtn.getAttribute("aria-pressed")).toBe("true");
    expect(jsonBtn.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(jsonBtn);
    expect(jsonBtn.getAttribute("aria-pressed")).toBe("true");
    unmountReports();

    // OpportunitiesPage: aria-pressed nos filtros e aria-current no card selecionado.
    const opps: OpportunityDto[] = [
      {
        id: "o1",
        session_id: "s1",
        rule_key: "R01",
        rule_version: 1,
        kind: "r01_pair_alternation",
        hypothesis: "Hipótese 1",
        confidence: "low",
        status: "needs_confirmation",
        observation_kind: "authorized_app_transitions",
        evidence_id: "e1",
        interval_count: 4,
        count: 3,
        window_ms: 300_000,
        coverage_bps: 9000,
        coverage_pct: 90,
        bounded_range: "0..1000",
        limitation: "Limitado",
        next_action: "Confirmar",
        created_at: "2026-12-22T09:00:00Z",
        review_note: null,
        review_verdict: null,
      },
      {
        id: "o2",
        session_id: "s1",
        rule_key: "R02",
        rule_version: 1,
        kind: "r02_short_returns",
        hypothesis: "Hipótese 2",
        confidence: "low",
        status: "actionable",
        observation_kind: "authorized_short_returns",
        evidence_id: "e2",
        interval_count: 5,
        count: 4,
        window_ms: 300_000,
        coverage_bps: 9000,
        coverage_pct: 90,
        bounded_range: "0..1000",
        limitation: "Limitado",
        next_action: "Confirmar",
        created_at: "2026-12-22T09:00:00Z",
        review_note: null,
        review_verdict: "useful",
      },
    ];
    const { unmount: unmountOpps } = render(
      <OpportunitiesPage
        opportunities={opps}
        selectedOpportunityId="o1"
        busyAction={false}
        onSelectOpportunity={vi.fn()}
        onOpenReview={vi.fn()}
        onLoadDemo={vi.fn()}
        onNavigate={vi.fn()}
      />,
    );
    expect(screen.getByRole("button", { name: /Todas \(2\)/ }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: /Hipótese 1/ }).getAttribute("aria-current")).toBe("true");
    expect(screen.getByRole("button", { name: /Hipótese 2/ }).getAttribute("aria-current")).toBeNull();
    unmountOpps();

    // ShortcutsPage: aria-current no item selecionado.
    const { unmount: unmountShortcuts } = render(
      <ShortcutsPage
        shortcuts={[
          {
            item: {
              id: "sc-1",
              app_id: "mock-editor",
              version_range: "1.90",
              layout: "any",
              action: "abrir_paleta",
              chord: "Ctrl+Shift+P",
              docs_url: "https://code.visualstudio.com",
              verified_at: "2026-12-22T00:00:00Z",
            },
            platform: "windows-11",
            learned: false,
            practice_count: 0,
          },
          {
            item: {
              id: "sc-2",
              app_id: "mock-editor",
              version_range: "1.90",
              layout: "any",
              action: "buscar_arquivo",
              chord: "Ctrl+P",
              docs_url: "https://code.visualstudio.com",
              verified_at: "2026-12-22T00:00:00Z",
            },
            platform: "windows-11",
            learned: false,
            practice_count: 0,
          },
        ]}
        busyAction={false}
        onSearch={vi.fn()}
        onMarkLearned={vi.fn(async () => undefined)}
      />,
    );
    expect(screen.getByRole("button", { name: /abrir paleta/ }).getAttribute("aria-current")).toBe("true");
    expect(screen.getByRole("button", { name: /buscar arquivo/ }).getAttribute("aria-current")).toBeNull();
    unmountShortcuts();
  });

  it("localiza estados de sessão, remove prefixos Tela 10/11 e usa radiogroup com roving focus no escopo de exclusão", async () => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);

    // SessionSwitcher no Dashboard mostra 'Desligado' em vez de 'OFF' cru.
    const switcher = (await screen.findByTestId("session-switcher-select")) as HTMLSelectElement;
    expect(switcher.options[0].text).toContain("Desligado");
    expect(switcher.options[0].text).not.toContain("· OFF");

    // SettingsPage não mostra prefixo 'Tela 11'.
    fireEvent.click(screen.getByRole("button", { name: /Ajustes/ }));
    expect(await screen.findByText("Ajustes e diagnóstico")).toBeTruthy();
    expect(screen.queryByText(/Tela 11/)).toBeNull();

    // PrivacyPage não mostra prefixo 'Tela 10', usa radiogroup no modal de exclusão e rótulo localizado.
    fireEvent.click(screen.getByRole("button", { name: /Privacidade/ }));
    expect(await screen.findByText("Privacidade e ciclo de dados")).toBeTruthy();
    expect(screen.queryByText(/Tela 10/)).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Excluir dados locais…" }));
    const dialog = await screen.findByRole("dialog", { name: "Confirmar exclusão em cascata" });
    const radiogroup = within(dialog).getByRole("radiogroup", { name: "Escolha o escopo:" });
    expect(radiogroup.className).toContain("grid-cols-1");
    expect(radiogroup.className).toContain("sm:grid-cols-3");

    const allDataRadio = within(radiogroup).getByRole("radio", { name: "Apagar tudo" });
    const bySessionRadio = within(radiogroup).getByRole("radio", { name: "Por sessão" });
    expect(allDataRadio.getAttribute("aria-checked")).toBe("true");
    expect(bySessionRadio.getAttribute("aria-checked")).toBe("false");

    // Roving focus via ArrowRight envolve para 'Por sessão'.
    allDataRadio.focus();
    fireEvent.keyDown(allDataRadio, { key: "ArrowRight" });
    expect(bySessionRadio.getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(bySessionRadio);

    const sessionSelect = (await within(dialog).findByRole("combobox", {
      name: "Sessão armazenada para excluir",
    })) as HTMLSelectElement;
    expect(sessionSelect.options[0].text).toContain("Desligado");
    expect(sessionSelect.options[0].text).not.toContain("· OFF");
  });

  it("permite exportar todas as sessões (sessionIds=null), escolher subconjunto, excluir demo e bloqueia seleção vazia na ReportsPage", async () => {
    const sessionA = "00000000-0000-4000-8000-0000000000a1";
    const sessionB = "00000000-0000-4000-8000-0000000000b2";
    const mock = createMockIpcTransport({
      preloadFixture: true,
      seedSessions: [
        {
          session: {
            id: sessionA,
            started_at: "2026-12-21T09:00:00Z",
            ended_at: "2026-12-21T09:30:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-exp-a1",
              session_id: sessionA,
              app_id: "mock-code",
              app_key: "code",
              app_label: "VS Code",
              start_ms: 0,
              end_ms: 120_000,
              duration_ms: 120_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
        {
          session: {
            id: sessionB,
            started_at: "2026-12-22T14:00:00Z",
            ended_at: "2026-12-22T14:45:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-exp-b1",
              session_id: sessionB,
              app_id: "mock-obsidian",
              app_key: "obsidian",
              app_label: "Obsidian",
              start_ms: 0,
              end_ms: 180_000,
              duration_ms: 180_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
      ],
    });

    // mockRuntime deve rejeitar array explícito vazio com INVALID_INPUT
    await expect(
      mock.invoke("export_preview", {
        format: "json",
        destination: "C:\\Users\\Public\\Documents\\vazio.json",
        includePlans: false,
        sessionIds: [],
      }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });

    const exportCalls: Array<Record<string, unknown>> = [];
    setIpcTransport({
      invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "export_preview" && args) {
          exportCalls.push(args);
        }
        return mock.invoke<T>(command, args);
      },
    });

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Relatórios/ }));

    await waitFor(() => {
      expect(screen.getByTestId("export-session-scope-section")).toBeTruthy();
    });

    // 1. Padrão: "Todas as sessões" envia sessionIds: null e inclui todas as 3 sessões
    const allRadio = screen.getByRole("radio", { name: "Todas as sessões" });
    const customRadio = screen.getByRole("radio", { name: "Selecionar sessões" });
    expect(allRadio.getAttribute("aria-checked")).toBe("true");

    fireEvent.click(screen.getByRole("button", { name: ".json" }));
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));

    await waitFor(() => {
      expect(exportCalls).toHaveLength(1);
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });
    expect(exportCalls[0].sessionIds).toBeNull();
    expect(screen.getByText(/3 registro\(s\)/)).toBeTruthy();

    // 2. Selecionar sessões + ação rápida "Excluir demo" envia apenas as sessões reais
    fireEvent.click(customRadio);
    expect(customRadio.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByTestId("export-session-selection-count").textContent).toContain(
      "3 de 3 sessão(ões)",
    );

    fireEvent.click(screen.getByRole("button", { name: "Excluir demo" }));
    expect(screen.getByTestId("export-session-selection-count").textContent).toContain(
      "2 de 3 sessão(ões)",
    );
    expect(
      (screen.getByTestId(`export-session-checkbox-${FIXTURE_DEMO_SESSION_ID}`) as HTMLInputElement)
        .checked,
    ).toBe(false);

    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(exportCalls).toHaveLength(2);
      expect(screen.getByText(/2 registro\(s\)/)).toBeTruthy();
    });
    expect(exportCalls[1].sessionIds).toEqual([sessionB, sessionA]);

    // 3. Desmarcar todas as sessões desabilita o botão e exibe dica clara
    fireEvent.click(screen.getByTestId(`export-session-checkbox-${sessionA}`));
    fireEvent.click(screen.getByTestId(`export-session-checkbox-${sessionB}`));

    const previewBtn = screen.getByRole("button", {
      name: "Gerar preview de exportação",
    }) as HTMLButtonElement;
    expect(previewBtn.disabled).toBe(true);
    expect(screen.getByTestId("export-session-empty-hint").textContent).toContain(
      "Selecione ao menos uma sessão",
    );

    // 4. Alternar para "Planos revisáveis (.md)" oculta o seletor de sessões
    fireEvent.click(screen.getByRole("radio", { name: "Planos revisáveis (.md)" }));
    expect(screen.queryByTestId("export-session-scope-section")).toBeNull();
    expect(previewBtn.disabled).toBe(false);
  });

  it("remove IDs obsoletos da seleção de sessões na ReportsPage quando storedSessions é atualizado", () => {
    const onGeneratePreview = vi.fn(async () => {});
    const session1 = {
      id: "00000000-0000-4000-8000-0000000000c1",
      started_at: "2026-12-22T10:00:00Z",
      ended_at: "2026-12-22T10:30:00Z",
      state: "OFF",
    };
    const session2 = {
      id: "00000000-0000-4000-8000-0000000000c2",
      started_at: "2026-12-21T10:00:00Z",
      ended_at: "2026-12-21T10:30:00Z",
      state: "OFF",
    };

    const { rerender } = render(
      <ReportsPage
        kpis={EMPTY_KPIS}
        storedSessions={[session1, session2]}
        selectedSessionId={session2.id}
        exportPreview={null}
        exportReceipt={null}
        busyAction={false}
        onGeneratePreview={onGeneratePreview}
        onConfirmExport={vi.fn(async () => {})}
        onLoadDemo={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: "Selecionar sessões" }));
    fireEvent.click(screen.getByRole("button", { name: "Apenas sessão exibida" }));
    expect(screen.getByTestId("export-session-selection-count").textContent).toContain(
      "1 de 2 sessão(ões)",
    );

    // Simula exclusão da session2: seleção deve podar ID obsoleto e desabilitar preview
    rerender(
      <ReportsPage
        kpis={EMPTY_KPIS}
        storedSessions={[session1]}
        selectedSessionId={null}
        exportPreview={null}
        exportReceipt={null}
        busyAction={false}
        onGeneratePreview={onGeneratePreview}
        onConfirmExport={vi.fn(async () => {})}
        onLoadDemo={vi.fn()}
      />,
    );

    expect(screen.getByTestId("export-session-selection-count").textContent).toContain(
      "0 de 1 sessão(ões)",
    );
    const previewBtn = screen.getByRole("button", {
      name: "Gerar preview de exportação",
    }) as HTMLButtonElement;
    expect(previewBtn.disabled).toBe(true);
    expect(screen.getByTestId("export-session-empty-hint")).toBeTruthy();
  });

  it("invalida a prévia gerada ao mudar escopo, desmarcar sessões ou alterar parâmetros de exportação na ReportsPage", async () => {
    const sessionA = "00000000-0000-4000-8000-0000000000d1";
    const sessionB = "00000000-0000-4000-8000-0000000000d2";
    const mock = createMockIpcTransport({
      preloadFixture: true,
      seedSessions: [
        {
          session: {
            id: sessionA,
            started_at: "2026-12-21T09:00:00Z",
            ended_at: "2026-12-21T09:30:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-inv-a1",
              session_id: sessionA,
              app_id: "mock-code",
              app_key: "code",
              app_label: "VS Code",
              start_ms: 0,
              end_ms: 120_000,
              duration_ms: 120_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
        {
          session: {
            id: sessionB,
            started_at: "2026-12-22T14:00:00Z",
            ended_at: "2026-12-22T14:45:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-inv-b1",
              session_id: sessionB,
              app_id: "mock-obsidian",
              app_key: "obsidian",
              app_label: "Obsidian",
              start_ms: 0,
              end_ms: 180_000,
              duration_ms: 180_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
      ],
    });
    setIpcTransport(mock);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Relatórios/ }));

    await waitFor(() => {
      expect(screen.getByTestId("export-session-scope-section")).toBeTruthy();
    });

    // 1. Gera prévia com "Todas as sessões" -> mudar escopo para "Selecionar sessões" deve invalidar a prévia
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Confirmar exportação" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("radio", { name: "Selecionar sessões" }));
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();
    expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();

    // 2. Gera prévia com todas marcadas -> desmarcar uma sessão invalida imediatamente a prévia
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });

    fireEvent.click(screen.getByTestId(`export-session-checkbox-${sessionA}`));
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();
    expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();

    // 3. Gera prévia novamente -> ação rápida "Excluir demo" invalida a prévia
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Excluir demo" }));
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();

    // 4. Gera prévia -> alterar formato ou destino invalida a prévia
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: ".csv" }));
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });

    fireEvent.change(screen.getByTestId("export-destination-input"), {
      target: { value: "C:\\Users\\Public\\Documents\\novo-relatorio.csv" },
    });
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();
  });

  it("descarta a resposta de uma prévia em andamento pedida antes da mudança de escopo ou seleção", async () => {
    const sessionA = "00000000-0000-4000-8000-0000000000e1";
    const sessionB = "00000000-0000-4000-8000-0000000000e2";
    const mock = createMockIpcTransport({
      preloadFixture: true,
      seedSessions: [
        {
          session: {
            id: sessionA,
            started_at: "2026-12-21T09:00:00Z",
            ended_at: "2026-12-21T09:30:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-race-a1",
              session_id: sessionA,
              app_id: "mock-code",
              app_key: "code",
              app_label: "VS Code",
              start_ms: 0,
              end_ms: 120_000,
              duration_ms: 120_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
        {
          session: {
            id: sessionB,
            started_at: "2026-12-22T14:00:00Z",
            ended_at: "2026-12-22T14:45:00Z",
            state: "OFF",
          },
          intervals: [
            {
              id: "int-race-b1",
              session_id: sessionB,
              app_id: "mock-obsidian",
              app_key: "obsidian",
              app_label: "Obsidian",
              start_ms: 0,
              end_ms: 180_000,
              duration_ms: 180_000,
              state: "active",
              quality: "observed",
            },
          ],
        },
      ],
    });

    let resolveFirstPreview: (() => void) | null = null;
    let previewCallCount = 0;

    setIpcTransport({
      invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "export_preview") {
          previewCallCount += 1;
          if (previewCallCount === 1) {
            return new Promise<T>((resolve, reject) => {
              resolveFirstPreview = () => {
                void mock.invoke<T>(command, args).then(resolve, reject);
              };
            });
          }
        }
        return mock.invoke<T>(command, args);
      },
    });

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /Relatórios/ }));

    await waitFor(() => {
      expect(screen.getByTestId("export-session-scope-section")).toBeTruthy();
    });

    // Inicia geração de prévia com "Todas as sessões" (em andamento / pendente)
    const previewBtn = screen.getByRole("button", {
      name: "Gerar preview de exportação",
    }) as HTMLButtonElement;
    fireEvent.click(previewBtn);

    await waitFor(() => {
      expect(previewCallCount).toBe(1);
      expect(previewBtn.disabled).toBe(true);
    });

    // Antes de a prévia responder, o usuário muda o escopo e exclui a sessão demo
    fireEvent.click(screen.getByRole("radio", { name: "Selecionar sessões" }));
    fireEvent.click(screen.getByRole("button", { name: "Excluir demo" }));

    // Agora a resposta obsoleta da 1ª chamada chega: deve ser descartada e busyAction deve liberar
    resolveFirstPreview!();
    await waitFor(() => {
      expect(previewBtn.disabled).toBe(false);
    });
    expect(screen.queryByTestId("export-preview-sha256")).toBeNull();
    expect(screen.queryByRole("button", { name: "Confirmar exportação" })).toBeNull();

    // Gerar nova prévia com a seleção atualizada funciona e mostra apenas 2 sessões
    fireEvent.click(previewBtn);
    await waitFor(() => {
      expect(previewCallCount).toBe(2);
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
      expect(screen.getByText(/2 registro\(s\)/)).toBeTruthy();
    });
  });

  it("expõe live region no recibo, grupo de formato, controles legíveis, swimlanes focáveis e scope='col' em Relatórios, Atividade e Privacidade", async () => {
    const displayedSessionId = "33333333-3333-4000-8000-000000000001";

    // 1. ReportsPage: export-receipt live region, format group, quick-select sizing, Exibida/Demo badges
    const { unmount: unmountReports } = render(
      <ReportsPage
        kpis={EMPTY_KPIS}
        exportPreview={null}
        exportReceipt={{
          export_id: "exp-1",
          format: "json",
          destination: "C:\\Users\\Public\\Documents\\relatorio.json",
          payload_hash_sha256: "abc123def456",
          exported_at: "2026-12-30T10:00:00Z",
          status: "completed",
        }}
        storedSessions={[
          {
            id: displayedSessionId,
            started_at: "2026-12-29T09:00:00Z",
            ended_at: "2026-12-29T09:30:00Z",
            state: "OFF",
          },
          {
            id: FIXTURE_DEMO_SESSION_ID,
            started_at: "2026-12-28T09:00:00Z",
            ended_at: "2026-12-28T09:30:00Z",
            state: "OFF",
          },
        ]}
        selectedSessionId={displayedSessionId}
        busyAction={false}
        onGeneratePreview={vi.fn(async () => {})}
        onConfirmExport={vi.fn(async () => {})}
        onLoadDemo={vi.fn()}
      />,
    );

    const receipt = screen.getByTestId("export-receipt");
    expect(receipt.getAttribute("role")).toBe("status");
    expect(receipt.getAttribute("aria-live")).toBe("polite");

    const formatGroup = screen.getByRole("group", { name: "Formato de exportação" });
    expect(within(formatGroup).getByRole("button", { name: ".md" })).toBeTruthy();
    expect(within(formatGroup).getByRole("button", { name: ".json" })).toBeTruthy();
    expect(within(formatGroup).getByRole("button", { name: ".csv" })).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: "Selecionar sessões" }));
    for (const label of ["Selecionar todas", "Excluir demo", "Apenas sessão exibida"]) {
      const btn = screen.getByRole("button", { name: label });
      expect(btn.className).toContain("py-1.5");
      expect(btn.className).toContain("px-3");
      expect(btn.className).toContain("text-xs");
    }
    expect(screen.getByText("Exibida").className).toContain("text-xs");
    expect(screen.getByText("Demo").className).toContain("text-xs");
    unmountReports();

    // 2. ActivityPage: focusable swimlane blocks with role/aria-label/focus-visible, pagination padding, and th scope="col"
    const paginatedIntervals: IntervalDto[] = Array.from({ length: 55 }, (_, idx) => {
      const isUnobs = idx === 53;
      const isIdle = idx === 54;
      return {
        id: `a11y-iv-${idx}`,
        session_id: displayedSessionId,
        app_id: isUnobs || isIdle ? null : "mock-code",
        app_key: isUnobs || isIdle ? null : "code",
        app_label: isUnobs || isIdle ? null : "VS Code",
        start_ms: idx * 10_000,
        end_ms: (idx + 1) * 10_000,
        duration_ms: 10_000,
        state: isUnobs ? "unobserved" : isIdle ? "idle" : "active",
        quality: isUnobs ? "gap" : isIdle ? "estimated_idle" : "observed",
      };
    });

    const { unmount: unmountActivity } = render(
      <ActivityPage
        intervals={paginatedIntervals}
        dataSource="session"
        busyAction={false}
        onLoadDemo={vi.fn()}
      />,
    );

    const blocks = screen.getAllByTestId("swimlane-block");
    expect(blocks.length).toBeGreaterThan(0);
    for (const block of blocks) {
      expect(block.getAttribute("tabindex")).toBe("0");
      expect(block.getAttribute("role")).toBe("img");
      const ariaLabel = block.getAttribute("aria-label") ?? "";
      expect(ariaLabel).toMatch(/(VS Code|Ocioso|Intervalo não observado)/);
      expect(ariaLabel).toMatch(/(Ativo|Ocioso|Intervalo não observado)/);
      expect(ariaLabel).toMatch(/\d+ intervalos?/);
      expect(block.className).toContain("focus-visible:outline");
    }

    for (const label of ["Página anterior", "Próxima página"]) {
      const btn = screen.getByRole("button", { name: label });
      expect(btn.className).toContain("py-1.5");
      expect(btn.className).toContain("px-3");
    }

    const activityHeaders = within(screen.getByRole("table")).getAllByRole("columnheader");
    expect(activityHeaders).toHaveLength(6);
    for (const th of activityHeaders) {
      expect(th.getAttribute("scope")).toBe("col");
    }
    unmountActivity();

    // 3. PrivacyPage: all 4 th elements in the privacy audit table have scope="col"
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(
      <PrivacyPage
        snapshot={BASE_SNAPSHOT}
        busyAction={false}
        onRevokeSession={vi.fn()}
        onDataChanged={vi.fn()}
      />,
    );

    // Garante pelo menos uma entrada na trilha de auditoria caso o estado inicial esteja vazio.
    const retention7d = await screen.findByRole("radio", { name: /^7 dias/ });
    fireEvent.click(retention7d);

    const auditTable = await waitFor(() => screen.getByRole("table"));
    const privacyHeaders = within(auditTable).getAllByRole("columnheader");
    expect(privacyHeaders).toHaveLength(4);
    for (const th of privacyHeaders) {
      expect(th.getAttribute("scope")).toBe("col");
    }
  });
});
