import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import App from "./App";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";

describe("Second Sight S09 — Telas 10-11, Privacidade, Ajustes e Doctor", () => {
  beforeEach(() => {
    setIpcTransport(createMockIpcTransport({ preloadFixture: true }));
  });

  afterEach(() => {
    cleanup();
    setIpcTransport(null);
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
});
