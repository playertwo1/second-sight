import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";

describe("Second Sight S08 — Telas 05-09 e Fluxo Sintético Fim-a-Fim", () => {
  beforeEach(() => {
    window.localStorage.clear();
    setIpcTransport(createMockIpcTransport());
  });

  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    setIpcTransport(null);
  });

  it("percorre fixture -> 05 Oportunidades -> 06 Revisão -> 07 Atalhos -> 08 Automações -> 09 Relatórios", async () => {
    render(<App />);

    // 05 — Oportunidades (AC11)
    fireEvent.click(screen.getByRole("button", { name: /05\s*Oportunidades/i }));
    expect(screen.getByText("Nenhuma oportunidade disponível ainda")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Carregar demonstração sintética" }));
    await waitFor(() => {
      expect(screen.getByText("O que não sabemos")).toBeTruthy();
    });
    expect(screen.getByText(/Regra R01@1/i)).toBeTruthy();

    // 06 — Revisão de oportunidade (AC12, AC14)
    fireEvent.click(screen.getByRole("button", { name: "Revisar e medir ensaio" }));
    await waitFor(() => {
      expect(screen.getByText("Revisão de oportunidade")).toBeTruthy();
    });

    const baselineInput = screen.getByLabelText("Antes em segundos");
    const alternativeInput = screen.getByLabelText("Depois em segundos");
    const submitTrialBtn = screen.getByRole("button", { name: "Registrar ensaio" });

    for (const [b, a] of [
      ["11", "4"],
      ["12", "5"],
      ["13", "6"],
    ]) {
      fireEvent.change(baselineInput, { target: { value: b } });
      fireEvent.change(alternativeInput, { target: { value: a } });
      fireEvent.click(submitTrialBtn);
      await waitFor(() => {
        expect(Number(screen.getByTestId("trial-sample-count").textContent)).toBeGreaterThan(0);
      });
    }

    await waitFor(() => {
      expect(screen.getByTestId("trial-sample-count").textContent).toBe("3");
      expect(screen.getByTestId("trial-median").textContent).toBe("7 s");
      expect(screen.getByTestId("trial-total-gain").textContent).toBe("21 s");
      expect(screen.getByTestId("trial-potential-gain").textContent).toBe("Não extrapolado");
    });

    fireEvent.change(screen.getByLabelText("Nota voluntária"), {
      target: { value: "Confirmado em teste sintético" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Útil · salvar" }));
    await waitFor(() => {
      expect(screen.getByTestId("review-verdict-status").textContent).toContain("useful");
    });

    // 07 — Atalhos (AC13, B8: sem target="_blank", copiar URL oficial)
    fireEvent.click(screen.getByRole("button", { name: /07\s*Atalhos/i }));
    await waitFor(() => {
      expect(screen.getByLabelText("Buscar atalhos")).toBeTruthy();
    });
    expect(document.querySelector('a[target="_blank"]')).toBeNull();
    fireEvent.change(screen.getByLabelText("Buscar atalhos"), {
      target: { value: "paleta" },
    });
    await waitFor(() => {
      expect(screen.getByText("Ctrl+Shift+P")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Marcar como Aprendido" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Desmarcar aprendido" })).toBeTruthy();
    });
    const writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });
    fireEvent.click(screen.getByRole("button", { name: "Copiar URL oficial" }));
    await waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("shortcut-copy-feedback").textContent).toBe("URL copiada");
    });

    // 08 — Automações (AC15 — zero botão Executar)
    fireEvent.click(screen.getByRole("button", { name: /08\s*Automações/i }));
    await waitFor(() => {
      expect(screen.getByText("Automações (Rascunhos MD)")).toBeTruthy();
    });
    fireEvent.change(screen.getByLabelText("Descrição voluntária da tarefa"), {
      target: { value: "Organizar cópias sintéticas do projeto" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Gerar rascunho .md" }));
    await waitFor(() => {
      expect(screen.getAllByText(/Nenhum script foi executado/i).length).toBeGreaterThan(0);
    });
    expect(screen.queryByRole("button", { name: /executar/i })).toBeNull();
    expect(screen.getByRole("button", { name: "Pré-visualizar .md" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Exportar" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Descartar" })).toBeTruthy();

    // 08 -> 09: Exportar planos pré-seleciona "Planos revisáveis (.md)" (B6-UI)
    fireEvent.click(screen.getByRole("button", { name: "Exportar" }));
    await waitFor(() => {
      expect(screen.getByText("Relatórios e Exportação")).toBeTruthy();
    });
    expect(
      screen.getByRole("radio", { name: "Planos revisáveis (.md)" }).getAttribute("aria-checked"),
    ).toBe("true");
    const destinationInput = screen.getByTestId("export-destination-input") as HTMLInputElement;
    expect(destinationInput.value).toMatch(/\.md$/);
    fireEvent.change(destinationInput, {
      target: { value: "C:\\Users\\Public\\Documents\\plano-revisavel.md" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      const hashEl = screen.getByTestId("export-preview-sha256");
      expect(hashEl.textContent).toMatch(/SHA-256:\s*[a-f0-9]{64}/);
      expect(screen.getByTestId("export-preview-destination").textContent).toContain(
        "C:\\Users\\Public\\Documents\\plano-revisavel.md",
      );
    });
    fireEvent.click(screen.getByRole("button", { name: "Confirmar exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-receipt").textContent).toContain("Exportação concluída");
      expect(screen.getByTestId("export-receipt-destination").textContent).toContain(
        "C:\\Users\\Public\\Documents\\plano-revisavel.md",
      );
    });
  });

  it("B6-UI: mockRuntime exige destination não vazio, valida planos vazios e troca extensão ao alternar formato", async () => {
    const mock = createMockIpcTransport({ preloadFixture: true });
    await expect(
      mock.invoke("export_preview", {
        format: "markdown",
        destination: "   ",
        includePlans: false,
      }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });

    await expect(
      mock.invoke("export_preview", {
        format: "markdown",
        destination: "C:\\Users\\Public\\Documents\\planos.md",
        includePlans: true,
      }),
    ).rejects.toMatchObject({ code: "INVALID_INPUT" });

    setIpcTransport(mock);
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /09\s*Relatórios/i }));
    await waitFor(() => {
      expect(screen.getByTestId("export-destination-input")).toBeTruthy();
    });
    const dest = screen.getByTestId("export-destination-input") as HTMLInputElement;
    expect(dest.value).toMatch(/\.md$/);
    fireEvent.click(screen.getByRole("button", { name: ".json" }));
    expect(dest.value).toMatch(/\.json$/);
    fireEvent.click(screen.getByRole("button", { name: ".csv" }));
    expect(dest.value).toMatch(/\.csv$/);
  });

  it("Tela 08: preserva texto digitado quando plans_draft falha e exibe orientação inline para tentar novamente", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /08\s*Automações/i }));
    await waitFor(() => {
      expect(screen.getByText("Automações (Rascunhos MD)")).toBeTruthy();
    });

    const input = screen.getByLabelText("Descrição voluntária da tarefa") as HTMLInputElement;
    // Padrão recusado por DENIED_SCOPE no mockRuntime
    fireEvent.change(input, { target: { value: "Executar rm -rf na pasta temporária" } });
    fireEvent.click(screen.getByRole("button", { name: "Gerar rascunho .md" }));

    await waitFor(() => {
      expect(
        screen.getByText(/Seu texto foi preservado — revise a descrição e tente novamente/i),
      ).toBeTruthy();
    });
    expect(input.value).toBe("Executar rm -rf na pasta temporária");
    expect(screen.getByText("Nenhum rascunho gerado")).toBeTruthy();
  });

  it("Tela 08: exige confirmação acessível ao descartar, suporta Escape, persiste checklist no localStorage e vincula oportunidade real", async () => {
    const mock = createMockIpcTransport({ preloadFixture: true });
    const draftCalls: Array<Record<string, unknown>> = [];
    setIpcTransport({
      invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
        if (command === "plans_draft" && args) {
          draftCalls.push(args);
        }
        return mock.invoke<T>(command, args);
      },
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /08\s*Automações/i })).toBeTruthy();
    });

    // Abre Tela 05 para garantir que oportunidades da fixture foram carregadas
    fireEvent.click(screen.getByRole("button", { name: /05\s*Oportunidades/i }));
    await waitFor(() => {
      expect(screen.getByText(/Regra R01@1/i)).toBeTruthy();
    });

    // Navega para Tela 08 — oportunidade selecionada deve estar vinculada automaticamente
    fireEvent.click(screen.getByRole("button", { name: /08\s*Automações/i }));
    await waitFor(() => {
      expect(screen.getByLabelText("Oportunidade vinculada (opcional)")).toBeTruthy();
    });

    const oppSelect = screen.getByLabelText("Oportunidade vinculada (opcional)") as HTMLSelectElement;
    expect(oppSelect.value).not.toBe("");
    const linkedOppId = oppSelect.value;

    const descInput = screen.getByLabelText("Descrição voluntária da tarefa") as HTMLInputElement;
    fireEvent.change(descInput, { target: { value: "Revisar alternância de janelas no projeto" } });
    fireEvent.click(screen.getByRole("button", { name: "Gerar rascunho .md" }));

    await waitFor(() => {
      expect(screen.getByTestId("plan-linked-opportunity").textContent).toContain("R01@1");
    });
    expect(descInput.value).toBe("");
    expect(draftCalls).toHaveLength(1);
    expect(draftCalls[0].taskId).toBe(linkedOppId);
    expect(draftCalls[0].taskId).not.toBe("00000000-0000-4000-8000-0000000000e1");

    // Marca um passo do checklist manual e verifica persistência ao trocar de aba
    const checkboxes = screen.getAllByRole("checkbox") as HTMLInputElement[];
    expect(checkboxes.length).toBeGreaterThan(0);
    fireEvent.click(checkboxes[0]);
    expect(checkboxes[0].checked).toBe(true);

    const savedBeforeSwitch = JSON.parse(
      window.localStorage.getItem("second-sight:plan-checklist:v1") ?? "{}",
    ) as Record<string, boolean>;
    expect(Object.values(savedBeforeSwitch)).toContain(true);

    // Troca para Tela 07 e volta para Tela 08
    fireEvent.click(screen.getByRole("button", { name: /07\s*Atalhos/i }));
    await waitFor(() => {
      expect(screen.getByLabelText("Buscar atalhos")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: /08\s*Automações/i }));
    await waitFor(() => {
      const reloadedCheckboxes = screen.getAllByRole("checkbox") as HTMLInputElement[];
      expect(reloadedCheckboxes[0].checked).toBe(true);
    });

    // Clicar em Descartar abre modal sem excluir imediatamente
    fireEvent.click(screen.getByRole("button", { name: "Descartar" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(screen.getByText("Confirmar descarte do rascunho")).toBeTruthy();

    // Pressionar Escape cancela e preserva o plano
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
    expect(screen.queryByText("Nenhum rascunho gerado")).toBeNull();

    // Reabre modal e confirma o descarte
    fireEvent.click(screen.getByRole("button", { name: "Descartar" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Confirmar descarte" }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByText("Nenhum rascunho gerado")).toBeTruthy();
    });

    // Entradas do checklist do plano descartado foram removidas do localStorage
    const savedAfterDiscard = JSON.parse(
      window.localStorage.getItem("second-sight:plan-checklist:v1") ?? "{}",
    ) as Record<string, boolean>;
    expect(Object.keys(savedAfterDiscard)).toHaveLength(0);
  });
});
