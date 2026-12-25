import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { setIpcTransport } from "./ipc/client";
import { setFileDialogProvider } from "./ipc/fileDialog";
import { createMockIpcTransport } from "./ipc/mockRuntime";
import type { IpcTransport } from "./ipc/types";

describe("Second Sight S09 — Telas 10-11, Privacidade, Ajustes e Doctor", () => {
  beforeEach(() => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
  });

  afterEach(() => {
    cleanup();
    setIpcTransport(null);
    setFileDialogProvider(null);
    vi.useRealTimers();
    delete document.documentElement.dataset.highContrast;
    delete document.documentElement.dataset.reducedMotion;
  });

  it("exibe faixa 0 bytes / 0 frames / 0 rede, altera retencao e confirma exclusao com aviso WAL/SSD na Tela 10", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));

    await waitFor(() => {
      expect(screen.getByTestId("privacy-guarantee-strip").textContent).toContain(
        "0 bytes visuais / 0 frames / 0 rede",
      );
    });

    // Valida rótulo e padrão recomendado de retenção (P2 / Obs 8: 30 dias)
    const days30Radio = screen.getByRole("radio", { name: /30 dias/i });
    expect(days30Radio.textContent).toContain(
      "Padrão recomendado — ADR-002; intervalos brutos expiram em 7 dias",
    );
    expect(days30Radio.getAttribute("aria-checked")).toBe("true");

    // Troca de retenção para 1 dia
    const days1Radio = screen.getByRole("radio", { name: /1 dia/i });
    fireEvent.click(days1Radio);
    await waitFor(() => {
      expect(days1Radio.getAttribute("aria-checked")).toBe("true");
    });

    // Restauração exige confirmação explícita com checkbox (P2)
    fireEvent.click(screen.getByRole("button", { name: "Restaurar backup local" }));
    await waitFor(() => {
      expect(
        screen.getByRole("dialog", { name: "Confirmar restauração de backup local" }),
      ).toBeTruthy();
    });
    const confirmRestoreBtn = screen.getByRole("button", {
      name: "Confirmar restauração",
    }) as HTMLButtonElement;
    expect(confirmRestoreBtn.disabled).toBe(true);
    fireEvent.click(
      screen.getByLabelText(
        /Confirmo que desejo substituir os dados locais atuais/i,
      ),
    );
    expect(confirmRestoreBtn.disabled).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Confirmar restauração de backup local" }),
      ).toBeNull();
    });

    // Abre diálogo modal de exclusão e valida aviso obrigatório sobre WAL/SSD
    fireEvent.click(screen.getByRole("button", { name: /Excluir dados locais/i }));
    await waitFor(() => {
      const notice = screen.getByTestId("deletion-limitations-notice").textContent ?? "";
      expect(notice).toContain("WAL");
      expect(notice).toContain("SSD");
      expect(notice).toContain("backups");
    });

    fireEvent.click(screen.getByRole("button", { name: "Confirmar exclusão" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Confirmar exclusão/i })).toBeNull();
      expect(screen.getByText(/Exclusão concluída/i)).toBeTruthy();
    });
  });

  it("exibe integracoes travadas como Desativadas e executa Doctor redigido na Tela 11", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /11\s*Ajustes/i }));

    await waitFor(() => {
      expect(screen.getByTestId("integration-card-lumen").textContent).toContain("Desativadas");
      expect(screen.getByTestId("integration-card-segundamente").textContent).toContain(
        "Desativadas",
      );
      expect(screen.getByTestId("integration-card-command").textContent).toContain("Desativadas");
    });

    // Não deve existir botão de ligar/conectar integrações
    expect(screen.queryByRole("button", { name: /Ativar Lúmen/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /Ativar Segundamente/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /Ativar Command/i })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Executar diagnóstico" }));
    await waitFor(() => {
      const results = screen.getByTestId("doctor-results").textContent ?? "";
      expect(results).toContain("PASS");
      expect(results).toContain("windows_11");
      expect(results).toContain("sqlite_wal_acl");
      expect(results).toContain("network_zero");
      expect(results).toContain("visual_spike_disabled");
      expect(results.toLowerCase()).not.toContain("c:\\users");
      expect(results.toLowerCase()).not.toContain("chrome");
    });
  });

  it("B1-UI: apagar tudo na Tela 10 limpa oportunidades, preview e resumo nas Telas 05 e 09 e invalida export_confirm", async () => {
    const mock = createMockIpcTransport({ preloadFixture: false });
    setIpcTransport(mock);
    render(<App />);

    // Carrega demonstração na Tela 05 e confirma oportunidade presente
    fireEvent.click(screen.getByRole("button", { name: /05\s*Oportunidades/i }));
    fireEvent.click(screen.getByRole("button", { name: "Carregar demonstração sintética" }));
    await waitFor(() => {
      expect(screen.getByText("O que não sabemos")).toBeTruthy();
    });

    // Confirma Tela 09 com resumo e gera preview de exportação
    fireEvent.click(screen.getByRole("button", { name: /09\s*Relatórios/i }));
    await waitFor(() => {
      expect(screen.getByText(/1 sessão\(ões\)/i)).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-preview-sha256")).toBeTruthy();
    });

    // Guarda um preview adicional no mock para checar invalidação pós-exclusão
    const stalePreview = await mock.invoke<{ preview_id: string }>("export_preview", {
      format: "markdown",
      destination: "C:\\Users\\Public\\Documents\\stale.md",
      includePlans: false,
    });

    // Vai à Tela 10 e executa "Apagar tudo" confirmado
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));
    fireEvent.click(screen.getByRole("button", { name: /Excluir dados locais/i }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Apagar tudo" })).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Apagar tudo" }));
    fireEvent.click(screen.getByRole("button", { name: "Confirmar exclusão" }));
    await waitFor(() => {
      expect(screen.getByText(/Exclusão concluída/i)).toBeTruthy();
    });

    // export_confirm do preview antigo deve falhar após exclusão
    await expect(
      mock.invoke("export_confirm", {
        previewId: stalePreview.preview_id,
        requestId: "00000000-0000-4000-8000-000000000099",
      }),
    ).rejects.toMatchObject({ code: "CONSENT_REQUIRED" });

    // Volta à Tela 05 — oportunidades zeradas
    fireEvent.click(screen.getByRole("button", { name: /05\s*Oportunidades/i }));
    await waitFor(() => {
      expect(screen.getByText("Nenhuma oportunidade disponível ainda")).toBeTruthy();
    });

    // Volta à Tela 09 — resumo e preview zerados
    fireEvent.click(screen.getByRole("button", { name: /09\s*Relatórios/i }));
    await waitFor(() => {
      expect(screen.getByText(/0 sessão\(ões\)/i)).toBeTruthy();
      expect(screen.queryByTestId("export-preview-sha256")).toBeNull();
    });
  });

  it("B8: ativar movimento reduzido e alto contraste na Tela 11 atualiza document.documentElement.dataset", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /11\s*Ajustes/i }));

    await waitFor(() => {
      expect(screen.getByTestId("settings-persistence-summary").textContent).toContain(
        "futuras sessões de coleta local",
      );
    });

    const reducedMotionToggle = screen.getByRole("checkbox", {
      name: /Movimento reduzido/i,
    });
    const highContrastToggle = screen.getByRole("checkbox", {
      name: /Alto contraste reforçado/i,
    });

    fireEvent.click(reducedMotionToggle);
    await waitFor(() => {
      expect(document.documentElement.dataset.reducedMotion).toBe("true");
    });

    fireEvent.click(highContrastToggle);
    await waitFor(() => {
      expect(document.documentElement.dataset.highContrast).toBe("true");
    });
  });

  it("Bloq 4-UI: exige selecao de sessao armazenada para exclusao por sessao na Tela 10", async () => {
    const mock = createMockIpcTransport({ preloadFixture: false });
    setIpcTransport(mock);
    render(<App />);

    // Sem sessões armazenadas: modo "Por sessão" avisa e desabilita exclusão
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));
    fireEvent.click(screen.getByRole("button", { name: /Excluir dados locais/i }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Por sessão" })).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Por sessão" }));
    await waitFor(() => {
      expect(screen.getByText("Nenhuma sessão armazenada no banco local.")).toBeTruthy();
    });
    expect(
      screen.queryByRole("combobox", { name: "Sessão armazenada para excluir" }),
    ).toBeNull();
    const disabledConfirmBtn = screen.getByRole("button", {
      name: "Confirmar exclusão",
    }) as HTMLButtonElement;
    expect(disabledConfirmBtn.disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    // Garante que o mock também rejeita exclusão de sessão inexistente
    await expect(
      mock.invoke("privacy_delete_data", {
        scope: { kind: "session", session_id: "00000000-0000-4000-8000-0000000000d0" },
        confirmed: true,
      }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });

    // Carrega demonstração sintética na Tela 05
    fireEvent.click(screen.getByRole("button", { name: /05\s*Oportunidades/i }));
    fireEvent.click(screen.getByRole("button", { name: "Carregar demonstração sintética" }));
    await waitFor(() => {
      expect(screen.getByText("O que não sabemos")).toBeTruthy();
    });

    // Volta à Tela 10, seleciona a sessão armazenada real e exclui
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));
    fireEvent.click(screen.getByRole("button", { name: /Excluir dados locais/i }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Por sessão" })).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Por sessão" }));
    const sessionSelect = (await screen.findByRole("combobox", {
      name: "Sessão armazenada para excluir",
    })) as HTMLSelectElement;
    expect(sessionSelect.options.length).toBe(1);
    expect(sessionSelect.value).toBe("00000000-0000-4000-8000-0000000000d0");
    fireEvent.change(sessionSelect, { target: { value: sessionSelect.value } });

    const enabledConfirmBtn = screen.getByRole("button", {
      name: "Confirmar exclusão",
    }) as HTMLButtonElement;
    expect(enabledConfirmBtn.disabled).toBe(false);
    fireEvent.click(enabledConfirmBtn);

    await waitFor(() => {
      expect(screen.getByText(/Exclusão concluída \(1 sessões/i)).toBeTruthy();
    });

    // Após excluir, a sessão desaparece da lista e o botão volta a ficar desabilitado
    fireEvent.click(screen.getByRole("button", { name: /Excluir dados locais/i }));
    await waitFor(() => {
      expect(screen.getByText("Nenhuma sessão armazenada no banco local.")).toBeTruthy();
    });
    expect(
      screen.queryByRole("combobox", { name: "Sessão armazenada para excluir" }),
    ).toBeNull();
    expect(
      (screen.getByRole("button", { name: "Confirmar exclusão" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("coalesce rapid CPU slider drag and keyboard changes into single settingsUpdate calls without disabling mid-drag", async () => {
    const base = createMockIpcTransport({ preloadFixture: true });
    const updateCalls: Array<Record<string, unknown>> = [];
    const deferred: { resolve: (() => void) | null } = { resolve: null };
    let holdNextSave = false;

    const trackedTransport: IpcTransport = {
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "settings_update") {
          updateCalls.push((args?.patch as Record<string, unknown>) ?? {});
          if (holdNextSave) {
            holdNextSave = false;
            await new Promise<void>((resolve) => {
              deferred.resolve = resolve;
            });
          }
        }
        return base.invoke<T>(command, args);
      },
    };
    setIpcTransport(trackedTransport);

    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /11\s*Ajustes/i }));

    const slider = (await screen.findByRole("slider")) as HTMLInputElement;
    await waitFor(() => {
      expect(slider.disabled).toBe(false);
    });

    // Continuous pointer drag: multiple onChange events must not trigger IPC or disable slider.
    holdNextSave = true;
    fireEvent.pointerDown(slider);
    fireEvent.change(slider, { target: { value: "7" } });
    fireEvent.change(slider, { target: { value: "10" } });
    fireEvent.change(slider, { target: { value: "14" } });

    expect(screen.getByTestId("cpu-slider-value").textContent).toBe("14%");
    expect(slider.disabled).toBe(false);
    expect(updateCalls).toHaveLength(0);

    // Releasing pointer commits once, shows subtle inline indicator, and keeps slider enabled while saving.
    fireEvent.pointerUp(slider);
    await waitFor(() => {
      expect(updateCalls).toHaveLength(1);
      expect(updateCalls[0]).toEqual({ cpu_limit_pct: 14 });
      expect(screen.getByTestId("cpu-slider-saving").textContent).toContain("Salvando");
    });
    expect(slider.disabled).toBe(false);

    // Finish in-flight save and confirm persistence summary updates.
    deferred.resolve?.();
    await waitFor(() => {
      expect(screen.queryByTestId("cpu-slider-saving")).toBeNull();
      expect(screen.getByTestId("settings-persistence-summary").textContent).toContain("CPU ≤ 14%");
    });

    // Rapid keyboard adjustments coalesce via 300ms debounce into a single settingsUpdate call.
    vi.useFakeTimers();
    fireEvent.change(slider, { target: { value: "15" } });
    fireEvent.change(slider, { target: { value: "16" } });
    fireEvent.change(slider, { target: { value: "18" } });
    expect(slider.disabled).toBe(false);
    expect(updateCalls).toHaveLength(1);

    await act(async () => {
      vi.advanceTimersByTime(300);
      await Promise.resolve();
    });
    vi.useRealTimers();

    await waitFor(() => {
      expect(updateCalls).toHaveLength(2);
      expect(updateCalls[1]).toEqual({ cpu_limit_pct: 18 });
      expect(screen.getByTestId("settings-persistence-summary").textContent).toContain("CPU ≤ 18%");
    });
  });

  it("populates backup, restore, and export paths from native file picker buttons and defaults away from C:\\Temp", async () => {
    const saveMock = vi
      .fn()
      .mockResolvedValueOnce("C:\\Users\\Demo\\Documents\\meu_backup.sqlite")
      .mockResolvedValueOnce("C:\\Users\\Demo\\Documents\\relatorio-mensal.json");
    const openMock = vi.fn().mockResolvedValueOnce("C:\\Users\\Demo\\Documents\\backup_anterior.bak");

    setFileDialogProvider({
      save: saveMock,
      open: openMock,
      resolveDefaultDocumentsFile: async (filename) => `C:\\Users\\Demo\\Documents\\${filename}`,
    });

    render(<App />);

    // Tela 10 — Privacidade: caminho padrão em Documentos (nunca C:\Temp) e seletores save/open.
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));
    const backupInput = (await screen.findByTestId("backup-path-input")) as HTMLInputElement;
    await waitFor(() => {
      expect(backupInput.value).toBe("C:\\Users\\Demo\\Documents\\second_sight_backup.db");
    });
    expect(backupInput.value).not.toContain("C:\\Temp");

    fireEvent.click(screen.getByTestId("backup-pick-file-btn"));
    await waitFor(() => {
      expect(backupInput.value).toBe("C:\\Users\\Demo\\Documents\\meu_backup.sqlite");
    });
    expect(saveMock).toHaveBeenCalledWith(
      expect.objectContaining({
        filters: [{ name: "Backup SQLite", extensions: ["db", "sqlite", "bak"] }],
      }),
    );

    // Modal de restauração usa open dialog filtrado para .db/.sqlite/.bak.
    fireEvent.click(screen.getByRole("button", { name: "Restaurar backup local" }));
    const restoreDialog = await screen.findByRole("dialog", {
      name: "Confirmar restauração de backup local",
    });
    fireEvent.click(within(restoreDialog).getByTestId("restore-pick-file-btn"));
    await waitFor(() => {
      expect(screen.getByTestId("restore-selected-path").textContent).toBe(
        "C:\\Users\\Demo\\Documents\\backup_anterior.bak",
      );
    });
    expect(openMock).toHaveBeenCalledWith(
      expect.objectContaining({
        filters: [{ name: "Backup SQLite", extensions: ["db", "sqlite", "bak"] }],
      }),
    );
    fireEvent.click(within(restoreDialog).getByRole("button", { name: "Cancelar" }));

    // Tela 09 — Relatórios: botão Escolher destino… popula input e sincroniza formato.
    fireEvent.click(screen.getByRole("button", { name: /09\s*Relatórios/i }));
    const exportInput = (await screen.findByTestId("export-destination-input")) as HTMLInputElement;
    await waitFor(() => {
      expect(exportInput.value).toBe("C:\\Users\\Demo\\Documents\\second-sight-relatorio.md");
    });

    fireEvent.click(screen.getByTestId("export-pick-destination-btn"));
    await waitFor(() => {
      expect(exportInput.value).toBe("C:\\Users\\Demo\\Documents\\relatorio-mensal.json");
    });
    expect(saveMock).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filters: expect.arrayContaining([
          { name: "Markdown", extensions: ["md"] },
          { name: "JSON", extensions: ["json"] },
          { name: "CSV", extensions: ["csv"] },
        ]),
      }),
    );
  });

  it("shows non-alarming startup hydrating indicator until initial IPC Promise.all settles", async () => {
    const base = createMockIpcTransport({ preloadFixture: false });
    const hydrationGate: { release: (() => void) | null } = { release: null };
    const gate = new Promise<void>((resolve) => {
      hydrationGate.release = resolve;
    });

    const slowStartupTransport: IpcTransport = {
      async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "session_get_state") {
          await gate;
        }
        return base.invoke<T>(command, args);
      },
    };
    setIpcTransport(slowStartupTransport);

    render(<App />);

    // While initial hydration is pending, show Carregando estado local… instead of flashing OFF.
    expect(screen.getByTestId("startup-hydrating-banner").textContent).toContain(
      "Carregando estado local…",
    );
    expect(screen.getByTestId("topbar-state-badge").textContent).toContain("Carregando…");
    expect(screen.getByTestId("sidebar-state-badge").textContent).toContain(
      "Carregando estado local…",
    );

    hydrationGate.release?.();

    await waitFor(() => {
      expect(screen.queryByTestId("startup-hydrating-banner")).toBeNull();
      expect(screen.getByTestId("topbar-state-badge").textContent).toContain("OFF");
      expect(screen.getByTestId("sidebar-state-badge").textContent).toContain("Desligado (OFF)");
    });
  });
});
