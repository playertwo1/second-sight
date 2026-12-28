import { useMemo, useState } from "react";
import type { CatalogEntryDto } from "../ipc/types";

interface ShortcutsPageProps {
  shortcuts: CatalogEntryDto[];
  busyAction: boolean;
  onSearch: (query: string, appFilter: string) => void;
  onMarkLearned: (shortcutId: string, learned: boolean) => Promise<void>;
}

const KEY_ROWS: string[][] = [
  ["ESC", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8"],
  ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
  ["A", "S", "D", "F", "G", "H", "J", "K", "L"],
  ["CTRL", "WIN", "ALT", "SHIFT", "Z", "X", "C", "V", "B", "N", "TAB", "LEFT", "RIGHT"],
];

function extractActiveKeys(chord: string): Set<string> {
  const out = new Set<string>();
  for (const part of chord.split(/[+/]/)) {
    const token = part.trim().toUpperCase();
    if (token) out.add(token);
  }
  return out;
}

export function ShortcutsPage({
  shortcuts,
  busyAction,
  onSearch,
  onMarkLearned,
}: ShortcutsPageProps) {
  const [query, setQuery] = useState("");
  const [appFilter, setAppFilter] = useState("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [copyFeedback, setCopyFeedback] = useState<string | null>(null);

  const selected =
    shortcuts.find((s) => s.item.id === selectedId) ??
    shortcuts[0] ??
    null;

  const activeKeys = useMemo(
    () => (selected ? extractActiveKeys(selected.item.chord) : new Set<string>()),
    [selected],
  );

  const handleCopyUrl = async (url: string) => {
    try {
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        await navigator.clipboard.writeText(url);
      } else {
        const helper = document.createElement("textarea");
        helper.value = url;
        helper.setAttribute("readonly", "true");
        helper.style.position = "fixed";
        helper.style.opacity = "0";
        document.body.appendChild(helper);
        helper.select();
        document.execCommand("copy");
        document.body.removeChild(helper);
      }
      setCopyFeedback("URL copiada");
    } catch {
      setCopyFeedback("Não foi possível copiar automaticamente");
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <p className="font-mono-tabular text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
          Catálogo de atalhos
        </p>
        <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
          Atalhos
        </h1>
        <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
          Catálogo versionado com documentação oficial verificada. O treino é 100% manual — nenhuma
          tecla é capturada, gravada ou injetada.
        </p>
      </div>

      {/* Busca e filtro */}
      <div className="flex flex-wrap items-center gap-3">
        <input
          type="search"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            onSearch(e.target.value, appFilter);
          }}
          placeholder="Buscar por ação ou atalho (ex.: paleta, Ctrl+P)…"
          aria-label="Buscar atalhos"
          className="min-w-[240px] flex-1 rounded-lg px-3 py-2 text-xs"
          style={{
            backgroundColor: "var(--bg-surface)",
            border: "1px solid var(--border-control)",
            color: "var(--text-1)",
          }}
        />
        <select
          value={appFilter}
          aria-label="Filtrar por plataforma ou app"
          onChange={(e) => {
            setAppFilter(e.target.value);
            onSearch(query, e.target.value);
          }}
          className="rounded-lg px-3 py-2 text-xs"
          style={{
            backgroundColor: "var(--bg-surface)",
            border: "1px solid var(--border-control)",
            color: "var(--text-1)",
          }}
        >
          <option value="all">Todos os apps</option>
          <option value="editor">Editor</option>
          <option value="explorer">Explorador</option>
          <option value="windows_11">Windows 11</option>
          <option value="terminal_fixture">Terminal</option>
        </select>
      </div>

      <div className="grid gap-4 lg:grid-cols-12">
        <section className="space-y-2 lg:col-span-5" aria-label="Resultados de atalhos">
          {shortcuts.length === 0 ? (
            <div className="mica-panel rounded-xl p-6 text-center text-xs" style={{ color: "var(--text-2)" }}>
              Nenhum atalho verificado corresponde ao filtro atual.
            </div>
          ) : (
            shortcuts.map((entry) => {
              const isSelected = selected?.item.id === entry.item.id;
              return (
                <button
                  key={entry.item.id}
                  type="button"
                  aria-current={isSelected ? "true" : undefined}
                  onClick={() => {
                    setSelectedId(entry.item.id);
                    setCopyFeedback(null);
                  }}
                  className="mica-panel flex w-full items-center justify-between gap-3 rounded-xl p-3.5 text-left transition-colors"
                  style={{
                    borderColor: isSelected ? "var(--accent)" : "var(--border-control)",
                    backgroundColor: isSelected ? "var(--bg-surface-2)" : "var(--bg-surface)",
                  }}
                >
                  <div className="min-w-0">
                    <p className="truncate text-[13px] font-medium" style={{ color: "var(--text-1)" }}>
                      {entry.item.action.replaceAll("_", " ")}
                    </p>
                    <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                      {entry.platform} · layout {entry.item.layout} · v{entry.item.version_range}
                    </p>
                  </div>
                  <div className="shrink-0 text-right">
                    <kbd
                      className="font-mono-tabular rounded border px-2 py-0.5 text-[11px]"
                      style={{
                        borderColor: "var(--border-strong)",
                        backgroundColor: "var(--bg-root)",
                        color: "var(--text-1)",
                      }}
                    >
                      {entry.item.chord}
                    </kbd>
                    {entry.learned && (
                      <p className="mt-1 text-[10px] font-semibold" style={{ color: "var(--ok)" }}>
                        Aprendido
                      </p>
                    )}
                  </div>
                </button>
              );
            })
          )}
        </section>

        {/* Detalhe + teclado SVG ilustrativo */}
        {selected && (
          <section className="mica-panel rounded-xl p-5 lg:col-span-7" aria-label="Detalhes do atalho">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 className="font-display text-lg font-semibold" style={{ color: "var(--text-1)" }}>
                  {selected.item.action.replaceAll("_", " ")}
                </h2>
                <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
                  Versão {selected.item.version_range} · layout {selected.item.layout} · verificado em{" "}
                  <span className="font-mono-tabular">{selected.item.verified_at.slice(0, 10)}</span>
                </p>
              </div>
              <button
                type="button"
                disabled={busyAction}
                onClick={() => void onMarkLearned(selected.item.id, !selected.learned)}
                className={selected.learned ? "btn-secondary rounded-lg px-4 py-2 text-xs" : "btn-primary rounded-lg px-4 py-2 text-xs"}
              >
                {selected.learned ? "Desmarcar aprendido" : "Marcar como Aprendido"}
              </button>
            </div>

            {/* Teclado mecânico SVG ilustrativo (zero captura de teclas) */}
            <div
              className="mt-4 rounded-xl p-4"
              style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border)" }}
            >
              <svg viewBox="0 0 600 185" className="w-full" role="img" aria-label={`Teclado ilustrativo destacando ${selected.item.chord}`}>
                {KEY_ROWS.map((row, rowIdx) => {
                  const keyWidth = Math.min(48, Math.floor(560 / row.length) - 4);
                  const rowWidth = row.length * (keyWidth + 4);
                  const startX = (600 - rowWidth) / 2;
                  const y = 14 + rowIdx * 42;
                  return row.map((key, kIdx) => {
                    const active = activeKeys.has(key);
                    const x = startX + kIdx * (keyWidth + 4);
                    return (
                      <g key={`${rowIdx}-${key}`}>
                        <rect
                          x={x}
                          y={y}
                          width={keyWidth}
                          height={34}
                          rx={6}
                          fill={active ? "rgba(108,140,255,0.28)" : "#131519"}
                          stroke={active ? "#6C8CFF" : "rgba(255,255,255,0.12)"}
                          strokeWidth={active ? 2 : 1}
                        />
                        <text
                          x={x + keyWidth / 2}
                          y={y + 21}
                          textAnchor="middle"
                          fill={active ? "#F2F3F5" : "#9298A6"}
                          fontSize={key.length > 3 ? "8.5" : "10"}
                          fontFamily="Cascadia Mono, Consolas, monospace"
                          fontWeight={active ? "700" : "400"}
                        >
                          {key}
                        </text>
                      </g>
                    );
                  });
                })}
              </svg>
              <p className="mt-2 text-center text-[11px]" style={{ color: "var(--text-3)" }}>
                Ilustração estática — o Second Sight nunca escuta nem injeta teclas.
              </p>
            </div>

            <div
              className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg p-3 text-xs"
              style={{ backgroundColor: "var(--bg-surface-2)", border: "1px solid var(--border)" }}
            >
              <div className="min-w-0 flex-1">
                <p style={{ color: "var(--text-2)" }}>Fonte oficial verificada:</p>
                <p
                  data-testid="shortcut-docs-url"
                  className="font-mono-tabular mt-0.5 break-all text-[11px]"
                  style={{ color: "var(--accent)" }}
                >
                  {selected.item.docs_url}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-2">
                {copyFeedback && (
                  <span
                    role="status"
                    data-testid="shortcut-copy-feedback"
                    className="text-[11px] font-medium"
                    style={{ color: "var(--ok)" }}
                  >
                    {copyFeedback}
                  </span>
                )}
                <button
                  type="button"
                  onClick={() => void handleCopyUrl(selected.item.docs_url)}
                  className="btn-secondary rounded-lg px-3 py-1.5 text-xs"
                >
                  Copiar URL oficial
                </button>
              </div>
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
