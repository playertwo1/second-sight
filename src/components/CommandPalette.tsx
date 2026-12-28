import { useMemo, useRef, useState } from "react";
import type { ScreenId, SessionState } from "../ipc/types";
import { useModalFocusTrap } from "./useModalFocusTrap";

interface CommandItem {
  id: string;
  label: string;
  description: string;
  shortcut?: string;
  group: "Navegação" | "Ações";
  onSelect: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  sessionState: SessionState;
  onClose: () => void;
  onNavigate: (screen: ScreenId) => void;
  onLoadDemo: () => void;
  onPause?: () => void;
  onResume?: () => void;
  onStop?: () => void;
}

export function CommandPalette(props: CommandPaletteProps) {
  if (!props.open) return null;
  return <CommandPaletteDialog {...props} />;
}

function CommandPaletteDialog({
  sessionState,
  onClose,
  onNavigate,
  onLoadDemo,
  onPause,
  onResume,
  onStop,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const dialogRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useModalFocusTrap({
    open: true,
    containerRef: dialogRef,
    initialFocusRef: inputRef,
    onClose,
  });

  const items = useMemo<CommandItem[]>(() => {
    const base: CommandItem[] = [
      {
        id: "nav-onboarding",
        label: "01 · Onboarding e privacidade",
        description: "O que é observado, nunca coletado e fluxo PolicyEngine",
        shortcut: "1",
        group: "Navegação",
        onSelect: () => onNavigate("onboarding"),
      },
      {
        id: "nav-dashboard",
        label: "02 · Visão geral (Dashboard)",
        description: "Métricas de ritmo, distribuição por app e estado da sessão",
        shortcut: "2",
        group: "Navegação",
        onSelect: () => onNavigate("dashboard"),
      },
      {
        id: "nav-session",
        label: "03 · Nova sessão",
        description: "Allowlist de apps permitidos, duração e consentimento em 2 passos",
        shortcut: "3",
        group: "Navegação",
        onSelect: () => onNavigate("session"),
      },
      {
        id: "nav-activity",
        label: "04 · Atividade",
        description: "Swimlanes por aplicativo, lacunas anônimas e tabela limpa",
        shortcut: "4",
        group: "Navegação",
        onSelect: () => onNavigate("activity"),
      },
      {
        id: "nav-opportunities",
        label: "05 · Oportunidades",
        description: "Hipóteses R01–R02 com evidência e bloco O que não sabemos",
        shortcut: "5",
        group: "Navegação",
        onSelect: () => onNavigate("opportunities"),
      },
      {
        id: "nav-review",
        label: "06 · Revisão de oportunidade",
        description: "Ensaios pareados antes/depois, mediana e vereditos humanos",
        shortcut: "6",
        group: "Navegação",
        onSelect: () => onNavigate("review"),
      },
      {
        id: "nav-shortcuts",
        label: "07 · Atalhos",
        description: "Catálogo versionado com documentação verificada e treino manual",
        shortcut: "7",
        group: "Navegação",
        onSelect: () => onNavigate("shortcuts"),
      },
      {
        id: "nav-automations",
        label: "08 · Automações (Rascunhos MD)",
        description: "Checklist e prévia Markdown somente leitura (sem execução)",
        shortcut: "8",
        group: "Navegação",
        onSelect: () => onNavigate("automations"),
      },
      {
        id: "nav-reports",
        label: "09 · Relatórios e Exportação",
        description: "KPIs semanais, cobertura (%) e exportação com preview SHA-256",
        shortcut: "9",
        group: "Navegação",
        onSelect: () => onNavigate("reports"),
      },
      {
        id: "nav-privacy",
        label: "10 · Privacidade",
        description: "Retenção, backup local, revogação e exclusão em cascata",
        group: "Navegação",
        onSelect: () => onNavigate("privacy"),
      },
      {
        id: "nav-settings",
        label: "11 · Ajustes e Doctor",
        description: "Limites de CPU/bateria, integrações desativadas e diagnóstico",
        group: "Navegação",
        onSelect: () => onNavigate("settings"),
      },
      {
        id: "act-demo",
        label: "Carregar demonstração sintética",
        description: "Semeia fixture local segura para inspecionar telas 02 e 04",
        group: "Ações",
        onSelect: onLoadDemo,
      },
    ];

    if (sessionState === "ACTIVE_METADATA" && onPause) {
      base.push({
        id: "act-pause",
        label: "Pausar sessão ativa",
        description: "Interrompe a coleta imediatamente",
        group: "Ações",
        onSelect: onPause,
      });
    }
    if (sessionState === "PAUSED" && onResume) {
      base.push({
        id: "act-resume",
        label: "Retomar sessão pausada",
        description: "Volta a observar metadados dentro do escopo aprovado",
        group: "Ações",
        onSelect: onResume,
      });
    }
    if ((sessionState === "ACTIVE_METADATA" || sessionState === "PAUSED") && onStop) {
      base.push({
        id: "act-stop",
        label: "Encerrar sessão agora",
        description: "Fecha a sessão e retorna ao estado OFF",
        group: "Ações",
        onSelect: onStop,
      });
    }

    const q = query.trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        item.description.toLowerCase().includes(q) ||
        item.group.toLowerCase().includes(q),
    );
  }, [onLoadDemo, onNavigate, onPause, onResume, onStop, query, sessionState]);

  const safeIndex = items.length === 0 ? 0 : Math.min(activeIndex, items.length - 1);
  const activeOptionId =
    items.length > 0 ? `command-palette-option-${items[safeIndex].id}` : undefined;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 px-4 pt-20"
      role="dialog"
      aria-modal="true"
      aria-label="Busca rápida de navegação e ações"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div ref={dialogRef} className="mica-elevated w-full max-w-lg overflow-hidden rounded-xl">
        <div
          className="flex items-center gap-3 px-4 py-3"
          style={{ borderBottom: "1px solid var(--border)" }}
        >
          <span aria-hidden="true" style={{ color: "var(--text-3)" }}>
            ⌘
          </span>
          <input
            ref={inputRef}
            type="text"
            role="combobox"
            aria-label="Buscar tela ou ação"
            aria-expanded="true"
            aria-autocomplete="list"
            aria-controls="command-palette-listbox"
            aria-activedescendant={activeOptionId}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setActiveIndex((prev) => (items.length === 0 ? 0 : (prev + 1) % items.length));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActiveIndex((prev) =>
                  items.length === 0 ? 0 : (prev - 1 + items.length) % items.length,
                );
              } else if (e.key === "Enter" && items[safeIndex]) {
                e.preventDefault();
                items[safeIndex].onSelect();
                onClose();
              }
            }}
            placeholder="Ir para tela ou executar ação..."
            className="w-full rounded bg-transparent text-sm"
            style={{ color: "var(--text-1)" }}
          />
          <button
            type="button"
            onClick={onClose}
            aria-label="Esc — Fechar busca rápida"
            aria-keyshortcuts="Escape"
            className="font-mono-tabular rounded border px-1.5 py-0.5 text-[11px]"
            style={{ borderColor: "var(--border-control)", color: "var(--text-2)" }}
          >
            <kbd>Esc</kbd>
          </button>
        </div>

        <ul
          id="command-palette-listbox"
          className="max-h-72 overflow-y-auto p-2"
          role="listbox"
          aria-label="Resultados"
        >
          {items.length === 0 ? (
            <li className="px-3 py-6 text-center text-sm" style={{ color: "var(--text-2)" }}>
              Nenhum comando encontrado para “{query}”.
            </li>
          ) : (
            items.map((item, idx) => {
              const selected = idx === safeIndex;
              const optionId = `command-palette-option-${item.id}`;
              return (
                <li
                  key={item.id}
                  id={optionId}
                  role="option"
                  aria-selected={selected}
                  onClick={() => {
                    item.onSelect();
                    onClose();
                  }}
                  onMouseEnter={() => setActiveIndex(idx)}
                  className="flex w-full cursor-pointer items-center justify-between gap-3 rounded-lg px-3 py-2.5 text-left transition-colors"
                  style={{
                    backgroundColor: selected ? "var(--accent-soft)" : "transparent",
                    color: "var(--text-1)",
                  }}
                >
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium">{item.label}</p>
                    <p className="truncate text-xs" style={{ color: "var(--text-2)" }}>
                      {item.description}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <span className="text-[11px]" style={{ color: "var(--text-3)" }}>
                      {item.group}
                    </span>
                    {item.shortcut && (
                      <kbd
                        className="font-mono-tabular rounded border px-1.5 py-0.5 text-[11px]"
                        style={{ borderColor: "var(--border-control)", color: "var(--text-2)" }}
                      >
                        {item.shortcut}
                      </kbd>
                    )}
                  </div>
                </li>
              );
            })
          )}
        </ul>
      </div>
    </div>
  );
}