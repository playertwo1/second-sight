import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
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

    // 07 — Atalhos (AC13)
    fireEvent.click(screen.getByRole("button", { name: /07\s*Atalhos/i }));
    await waitFor(() => {
      expect(screen.getByLabelText("Buscar atalhos")).toBeTruthy();
    });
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

    // 09 — Relatórios e Exportação (AC16)
    fireEvent.click(screen.getByRole("button", { name: /09\s*Relatórios/i }));
    await waitFor(() => {
      expect(screen.getByText("Relatórios e Exportação")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Gerar preview de exportação" }));
    await waitFor(() => {
      const hashEl = screen.getByTestId("export-preview-sha256");
      expect(hashEl.textContent).toMatch(/SHA-256:\s*[a-f0-9]{64}/);
    });
    fireEvent.click(screen.getByRole("button", { name: "Confirmar exportação" }));
    await waitFor(() => {
      expect(screen.getByTestId("export-receipt").textContent).toContain("Exportação concluída");
    });
  });
});
