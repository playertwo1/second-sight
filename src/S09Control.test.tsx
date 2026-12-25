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
  });

  it("exibe faixa 0 bytes / 0 frames / 0 rede, altera retencao e confirma exclusao com aviso WAL/SSD na Tela 10", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /10\s*Privacidade/i }));

    await waitFor(() => {
      expect(screen.getByTestId("privacy-guarantee-strip").textContent).toContain(
        "0 bytes visuais / 0 frames / 0 rede",
      );
    });

    // Troca de retenção para 1 dia
    const days1Radio = screen.getByRole("radio", { name: /1 dia/i });
    fireEvent.click(days1Radio);
    await waitFor(() => {
      expect(days1Radio.getAttribute("aria-checked")).toBe("true");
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
      expect(results).toContain("sqlite_wal_integrity");
      expect(results).toContain("network_zero");
      expect(results).toContain("visual_spike_disabled");
      expect(results.toLowerCase()).not.toContain("c:\\users");
      expect(results.toLowerCase()).not.toContain("chrome");
    });
  });
});
