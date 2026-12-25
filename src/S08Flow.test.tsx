import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { setIpcTransport } from "./ipc/client";
import { createMockIpcTransport } from "./ipc/mockRuntime";

describe("Second Sight S08 — Telas 05-09 e Fluxo Sintético Fim-a-Fim", () => {
  beforeEach(() => {
    setIpcTransport(createMockIpcTransport());
  });

  afterEach(() => {
    cleanup();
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
});
