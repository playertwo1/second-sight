import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import App from "./App";
import { durationMinutesValue, formatDurationMinutes } from "./components/format";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";
import type { IpcTransport } from "./ipc/types";

describe("Second Sight S07 — Telas 01-04 e Fluxo IPC", () => {
  beforeEach(() => {
    setIpcTransport(createMockIpcTransport());
  });

  afterEach(() => {
    cleanup();
    setIpcTransport(null);
  });

  it("inicia na Tela 01 (Onboarding) em estado OFF com análise visual DESLIGADA", async () => {
    render(<App />);
    expect(screen.getByText("Second Sight começa sempre desligado")).toBeTruthy();
    expect(screen.getByTestId("estado-coleta").textContent).toBe("OFF");
    expect(screen.getByText("Análise visual: DESLIGADA")).toBeTruthy();

    fireEvent.click(screen.getByRole("tab", { name: "Nunca coletado" }));
    expect(screen.getByText("Títulos de janela, caminhos ou URLs")).toBeTruthy();
  });

  it("carrega demonstração na Tela 02 (Dashboard) sem score de produtividade nem nomes bloqueados", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /02\s*Visão geral/i }));
    expect(screen.getByText("Nenhum dado de sessão registrado ainda")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Carregar demonstração sintética" }));
    await waitFor(() => {
      expect(screen.getByText("Ritmo de atividade autorizada")).toBeTruthy();
    });

    const text = document.body.textContent?.toLowerCase() ?? "";
    expect(text).not.toContain("score");
    expect(text).not.toContain("produtividade");
    expect(text).not.toContain("chrome");
    expect(text).not.toContain("bitwarden");
    expect(text).not.toContain("outlook");
    expect(screen.getByText("Não são perda por si só")).toBeTruthy();
  });

  it("executa fluxo completo de consentimento OFF -> Preview -> Active -> Paused -> Off", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Configurar primeira sessão" }));

    await waitFor(() => {
      expect(screen.getByText("Nova sessão de metadados")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Solicitar preview de consentimento" })).toBeTruthy();
    });

    // Categorias bloqueadas rígidas visíveis e travadas.
    expect(screen.getByText("Categorias com bloqueio rígido")).toBeTruthy();
    expect(screen.getByText("Navegadores")).toBeTruthy();
    expect(screen.getByText("Gerenciadores de senha")).toBeTruthy();
    expect(screen.getByText("Bancos e finanças")).toBeTruthy();

    // Seleciona 60 min e solicita preview.
    fireEvent.click(screen.getByRole("radio", { name: "60 min" }));
    fireEvent.click(screen.getByRole("button", { name: "Solicitar preview de consentimento" }));

    await waitFor(() => {
      expect(screen.getByTestId("consent-preview-card")).toBeTruthy();
      expect(screen.getByTestId("preview-scope-sha").textContent?.length).toBe(64);
      expect(screen.getByTestId("session-state-badge").textContent).toContain("Aguardando confirmação");
    });

    // Confirma preview -> ACTIVE_METADATA.
    fireEvent.click(screen.getByRole("button", { name: "Confirmar e iniciar sessão" }));
    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("Ativo");
    });

    // Pausa -> PAUSED.
    fireEvent.click(screen.getByRole("button", { name: "Pausar agora" }));
    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("Pausado");
    });

    // Encerra -> OFF.
    fireEvent.click(screen.getByRole("button", { name: "Encerrar sessão" }));
    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("OFF");
    });
  });

  it("exibe swimlanes, lacunas anônimas e tabela limpa na Tela 04 (Atividade)", async () => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /04\s*Atividade/i }));

    await waitFor(() => {
      expect(screen.getByText("Swimlanes por aplicativo")).toBeTruthy();
      expect(screen.getByTestId("activity-scrubber-tooltip")).toBeTruthy();
    });

    const table = screen.getByRole("table");
    const headers = within(table).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(["Início", "Fim", "Duração", "Aplicativo", "Estado", "Qualidade"]);

    expect(screen.getByTestId("activity-demo-banner").textContent).toContain(
      "Dados sintéticos de demonstração — nenhuma coleta real ativa",
    );
    expect(document.querySelector('[data-lane-kind="idle"]')?.textContent).toContain("Ocioso");
    expect(document.querySelector('[data-lane-kind="unobserved"]')?.textContent).toContain(
      "Intervalo não observado",
    );
    expect(within(table).getAllByText("Intervalo não observado").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Ocioso").length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("tab", { name: "Não observado" }));
    expect(within(table).getAllByRole("row")).toHaveLength(3); // 1 header + 2 gaps
  });

  it("permite navegação por teclado via Ctrl+K e Escape", async () => {
    render(<App />);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const dialog = await screen.findByRole("dialog", { name: "Busca rápida de navegação e ações" });
    expect(dialog).toBeTruthy();

    const input = within(dialog).getByPlaceholderText("Ir para tela ou executar ação...");
    fireEvent.change(input, { target: { value: "Atividade" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(screen.getByText("Atividade observada")).toBeTruthy();
    });
  });

  it("permite recuperação explícita de SAFE_OFF para OFF", async () => {
    setIpcTransport(createMockIpcTransport({ initialState: "SAFE_OFF" }));
    render(<App />);

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("SAFE_OFF");
    });

    fireEvent.click(screen.getByRole("button", { name: "Resetar para OFF" }));
    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("OFF");
    });
  });

  it("exibe erro discriminado quando session_request falha no núcleo Rust", async () => {
    const base = createMockIpcTransport();
    const failing: IpcTransport = {
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "session_request") {
          throw { code: "DENIED_SCOPE", message: "Escopo recusado pela política." };
        }
        return base.invoke<T>(command, args);
      },
    };
    setIpcTransport(failing);
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Configurar primeira sessão" }));

    await screen.findByText("VS Code");
    const submitBtn = screen.getByRole("button", { name: "Solicitar preview de consentimento" }) as HTMLButtonElement;
    await waitFor(() => {
      expect(submitBtn.disabled).toBe(false);
    });
    fireEvent.click(submitBtn);

    await waitFor(() => {
      expect(screen.getByTestId("global-error-banner").textContent).toContain(
        "Escopo recusado pela política.",
      );
    });
  });

  it("Bloq 7: polling falhando após ativação remove 'Ativo' e 'Saudável' e mostra banner global", async () => {
    const base = createMockIpcTransport({ preloadFixture: true });
    let failTrayPoll = false;
    const flaky: IpcTransport = {
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (failTrayPoll && command === "tray_get_status") {
          throw { code: "POLICY_UNAVAILABLE", message: "Bandeja do sistema indisponível." };
        }
        return base.invoke<T>(command, args);
      },
    };
    setIpcTransport(flaky);
    render(<App />);

    // Ativa uma sessão real pelo fluxo de 2 passos.
    fireEvent.click(screen.getByRole("button", { name: "Configurar primeira sessão" }));
    await screen.findByText("VS Code");
    const requestBtn = screen.getByRole("button", { name: "Solicitar preview de consentimento" }) as HTMLButtonElement;
    await waitFor(() => {
      expect(requestBtn.disabled).toBe(false);
    });
    fireEvent.click(requestBtn);
    await screen.findByTestId("consent-preview-card");
    fireEvent.click(screen.getByRole("button", { name: "Confirmar e iniciar sessão" }));

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("Ativo");
      expect(screen.getByTestId("sidebar-indicator-status").textContent).toBe("Saudável");
    });

    // Injeta falha no polling de tray_get_status.
    failTrayPoll = true;

    await waitFor(
      () => {
        expect(screen.getByTestId("sidebar-state-badge").textContent).toContain(
          "Estado desconhecido — Backend indisponível",
        );
        expect(screen.getByTestId("sidebar-state-badge").textContent).not.toContain("Ativo");
        expect(screen.getByTestId("dashboard-state-badge").textContent).not.toContain("Ativo");
        expect(screen.getByTestId("sidebar-indicator-status").textContent).not.toBe("Saudável");
        expect(screen.getByTestId("sidebar-countdown").textContent).toBe("Indisponível");
        expect(screen.getByTestId("dashboard-clock-value").textContent).toBe("Indisponível");
        expect(screen.getByTestId("global-error-banner").textContent).toContain(
          "Bandeja do sistema indisponível.",
        );
      },
      { timeout: 2500 },
    );

    // Quando o polling volta a responder, limpa o estado desconhecido e resincroniza.
    failTrayPoll = false;

    await waitFor(
      () => {
        expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("Ativo");
        expect(screen.getByTestId("sidebar-indicator-status").textContent).toBe("Saudável");
        expect(screen.queryByTestId("global-error-banner")).toBeNull();
      },
      { timeout: 2500 },
    );
  });

  it("Bloq 7: falhas em session_pause e session_stop aparecem no banner global no Dashboard", async () => {
    const base = createMockIpcTransport();
    const failingActions: IpcTransport = {
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "session_pause") {
          throw { code: "LOCKED", message: "Falha ao pausar: sessão bloqueada." };
        }
        if (command === "session_stop") {
          throw { code: "POLICY_UNAVAILABLE", message: "Falha ao encerrar: política indisponível." };
        }
        return base.invoke<T>(command, args);
      },
    };
    setIpcTransport(failingActions);
    render(<App />);

    fireEvent.click(screen.getByRole("button", { name: "Configurar primeira sessão" }));
    await screen.findByText("VS Code");
    const requestBtn = screen.getByRole("button", { name: "Solicitar preview de consentimento" }) as HTMLButtonElement;
    await waitFor(() => {
      expect(requestBtn.disabled).toBe(false);
    });
    fireEvent.click(requestBtn);
    await screen.findByTestId("consent-preview-card");
    fireEvent.click(screen.getByRole("button", { name: "Confirmar e iniciar sessão" }));

    await waitFor(() => {
      expect(screen.getByTestId("dashboard-state-badge").textContent).toContain("Ativo");
    });

    // Erro de session_pause visível no Dashboard.
    fireEvent.click(screen.getByRole("button", { name: "Pausar agora" }));
    await waitFor(() => {
      expect(screen.getByTestId("global-error-banner").textContent).toContain(
        "Falha ao pausar: sessão bloqueada.",
      );
    });

    // Dispensar erro via botão acessível.
    fireEvent.click(screen.getByRole("button", { name: "Dispensar erro" }));
    await waitFor(() => {
      expect(screen.queryByTestId("global-error-banner")).toBeNull();
    });

    // Erro de session_stop visível no Dashboard.
    fireEvent.click(screen.getByRole("button", { name: "Encerrar sessão" }));
    await waitFor(() => {
      expect(screen.getByTestId("global-error-banner").textContent).toContain(
        "Falha ao encerrar: política indisponível.",
      );
    });
  });

  it("Bloq 7: backend indisponível na abertura nunca exibe 'Saudável' e mostra alerta global", async () => {
    const unavailable: IpcTransport = {
      async invoke<T>(): Promise<T> {
        throw { code: "POLICY_UNAVAILABLE", message: "Núcleo Rust inacessível." };
      },
    };
    setIpcTransport(unavailable);
    render(<App />);

    await waitFor(() => {
      expect(screen.getByTestId("global-error-banner").textContent).toContain(
        "Estado desconhecido — Backend indisponível",
      );
      expect(screen.getByTestId("global-error-banner").textContent).toContain(
        "Núcleo Rust inacessível.",
      );
      expect(screen.getByTestId("sidebar-indicator-status").textContent).not.toBe("Saudável");
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain(
        "Estado desconhecido — Backend indisponível",
      );
    });
  });

  it("fecha CommandPalette com Escape mesmo fora do input e formata M30 como '30 min'", async () => {
    expect(durationMinutesValue("M30")).toBe(30);
    expect(durationMinutesValue(30)).toBe(30);
    expect(formatDurationMinutes("M30")).toBe("30 min");
    expect(formatDurationMinutes("M60")).toBe("60 min");
    expect(formatDurationMinutes(15)).toBe("15 min");

    // Verifica que mockRuntime serializa duration como "M30" e retorna códigos ErrorCode válidos.
    const mock = createMockIpcTransport();
    const preview = await mock.invoke<{ duration: string }>("session_request", {
      requestId: "00000000-0000-4000-8000-000000000001",
      mode: "METADATA",
      appKeys: ["code"],
      durationMinutes: 30,
    });
    expect(preview.duration).toBe("M30");
    await expect(
      mock.invoke("session_request", {
        requestId: "00000000-0000-4000-8000-000000000002",
        mode: "METADATA",
        appKeys: ["chrome"],
        durationMinutes: 30,
      }),
    ).rejects.toMatchObject({ code: "DENIED_SCOPE" });

    // Verifica fechamento da CommandPalette com Escape disparado fora do input.
    render(<App />);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const dialog = await screen.findByRole("dialog", { name: "Busca rápida de navegação e ações" });
    const optionButton = within(dialog).getAllByRole("button")[0];
    optionButton.focus();
    expect(document.activeElement).toBe(optionButton);

    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Busca rápida de navegação e ações" })).toBeNull();
    });
  });

  it("exibe cabeçalho Navegação na sidebar e omite a seção vazia Próximas fatias", () => {
    render(<App />);
    const sidebar = screen.getByRole("complementary", { name: "Navegação principal" });
    expect(within(sidebar).getByText("Navegação")).toBeTruthy();
    expect(within(sidebar).queryByText(/Onda 2/i)).toBeNull();
    expect(within(sidebar).queryByText("Próximas fatias")).toBeNull();
    expect(within(sidebar).queryByRole("list", { name: "Telas planejadas" })).toBeNull();
  });

  it("roteia automaticamente usuário recorrente com dados salvos para Visão geral (dashboard)", async () => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);

    await waitFor(() => {
      expect(screen.getByText("Ritmo da sessão")).toBeTruthy();
      expect(screen.getByText("Ritmo de atividade autorizada")).toBeTruthy();
    });
  });

  it("roteia automaticamente sessão em estado não-OFF para Visão geral sem sobrescrever navegação manual", async () => {
    setIpcTransport(createMockIpcTransport({ initialState: "SAFE_OFF" }));
    render(<App />);

    await waitFor(() => {
      expect(screen.getByText("Ritmo da sessão")).toBeTruthy();
    });

    cleanup();

    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /07\s*Atalhos/i }));

    await waitFor(() => {
      expect(screen.getByLabelText("Buscar atalhos")).toBeTruthy();
    });
    expect(screen.queryByText("Ritmo da sessão")).toBeNull();
  });
});