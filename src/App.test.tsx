import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import App from "./App";

describe("Tela inicial S01", () => {
  afterEach(() => {
    cleanup();
  });

  it("mostra o nome do aplicativo", () => {
    render(<App />);
    expect(screen.getByRole("heading", { name: "Second Sight" })).toBeTruthy();
  });

  it("inicia com o estado OFF", () => {
    render(<App />);
    expect(screen.getByTestId("estado-coleta").textContent).toBe("OFF");
  });

  it("avisa que nenhuma coleta está ativa", () => {
    render(<App />);
    expect(screen.getByRole("status").textContent).toContain("Nenhuma coleta está ativa");
  });

  it("não expõe controles de coleta nesta fatia", () => {
    render(<App />);
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });
});
