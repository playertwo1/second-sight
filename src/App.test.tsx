import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import App from "./App";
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

    // Categorias bloqueadas rígidas (AC28) visíveis e travadas.
    expect(screen.getByText("Categorias com bloqueio rígido (AC28)")).toBeTruthy();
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

    expect(within(table).getAllByText("Intervalo não observado").length).toBeGreaterThan(0);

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
          throw { code: "HARD_DENIED", message: "Escopo recusado pela política." };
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
      expect(screen.getByRole("alert").textContent).toContain("Escopo recusado pela política.");
    });
  });
});