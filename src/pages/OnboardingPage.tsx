import { useRef, useState } from "react";
import { handleRovingKeyDown } from "../components/rovingFocus";
import { StatusBadge } from "../components/StatusBadge";
import type { ScreenId, SessionState } from "../ipc/types";

interface OnboardingPageProps {
  sessionState: SessionState;
  backendUnavailable?: boolean;
  onNavigate: (screen: ScreenId) => void;
}

type PrivacyTab = "observed" | "never";

const OBSERVED_ITEMS = [
  {
    title: "Identificador opaco do aplicativo",
    detail: "Somente apps previamente aprovados na sua allowlist (ex.: VS Code, Obsidian, Figma).",
  },
  {
    title: "Intervalos de tempo sem sobreposição",
    detail: "Início, fim, duração e estado (ativo, ocioso ou não observado).",
  },
  {
    title: "Transições adjacentes permitidas",
    detail: "Trocas entre dois aplicativos autorizados consecutivos, sem julgar intenção.",
  },
  {
    title: "Lacunas anônimas",
    detail: "Quando um app bloqueado está em foco, apenas o tempo é marcado como Intervalo não observado.",
  },
];

const NEVER_COLLECTED_ITEMS = [
  {
    title: "Títulos de janela, caminhos ou URLs",
    detail: "Nenhum nome de arquivo, aba, domínio ou endereço web é lido ou gravado.",
  },
  {
    title: "Teclas digitadas ou conteúdo de tela",
    detail: "Zero keylogger, zero hooks de conteúdo, zero histórico de clipboard.",
  },
  {
    title: "Apps sensíveis e bloqueio rígido",
    detail: "Navegadores, bancos, gerenciadores de senha, e-mail, mensageiros e VPN são travados.",
  },
  {
    title: "Execução autônoma ou telemetria externa",
    detail: "Sem servidor HTTP, sem nuvem, sem envio automático e sem execução de scripts.",
  },
];

const PRIVACY_TABS: Array<{ id: PrivacyTab; label: string }> = [
  { id: "observed", label: "O que é observado" },
  { id: "never", label: "Nunca coletado" },
];

export function OnboardingPage({
  sessionState,
  backendUnavailable = false,
  onNavigate,
}: OnboardingPageProps) {
  const [tab, setTab] = useState<PrivacyTab>("observed");
  const tabRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const activeList = tab === "observed" ? OBSERVED_ITEMS : NEVER_COLLECTED_ITEMS;

  return (
    <div className="space-y-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="font-mono-tabular text-[11px] uppercase tracking-widest" style={{ color: "var(--text-3)" }}>
            Consentimento inicial
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Second Sight começa sempre desligado
          </h1>
          <p className="mt-1.5 max-w-2xl text-sm" style={{ color: "var(--text-2)" }}>
            O objetivo não é capturar tudo que você faz, mas identificar melhorias reais com o mínimo de
            metadados necessários — sempre sob seu controle explícito e local.
          </p>
        </div>

        <div className="flex flex-col items-end gap-2">
          <StatusBadge state={sessionState} unknown={backendUnavailable} testId="onboarding-state-badge" />
          <span
            className="font-mono-tabular rounded-md border px-2 py-0.5 text-[11px]"
            style={{
              borderColor: "var(--border)",
              color: "var(--text-3)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            Análise visual: DESLIGADA
          </span>
        </div>
      </header>

      <div className="grid gap-5 lg:grid-cols-12">
        <section className="mica-panel rounded-2xl p-5 lg:col-span-7" aria-label="Escopo de dados">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Contrato de privacidade
            </h2>

            <div
              role="tablist"
              aria-label="Alternar entre observado e nunca coletado"
              className="inline-flex rounded-lg p-1"
              style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border-control)" }}
            >
              {PRIVACY_TABS.map((opt, idx) => {
                const selected = tab === opt.id;
                return (
                  <button
                    key={opt.id}
                    ref={(el) => {
                      tabRefs.current[idx] = el;
                    }}
                    id={`onboarding-tab-${opt.id}`}
                    type="button"
                    role="tab"
                    aria-selected={selected}
                    aria-controls="onboarding-privacy-panel"
                    tabIndex={selected ? 0 : -1}
                    onClick={() => setTab(opt.id)}
                    onKeyDown={(e) =>
                      handleRovingKeyDown(e, {
                        items: PRIVACY_TABS,
                        currentIndex: idx,
                        orientation: "horizontal",
                        onSelect: (nextOpt) => setTab(nextOpt.id),
                        itemRefs: tabRefs,
                      })
                    }
                    className="rounded-md px-3 py-1.5 text-xs font-medium transition-colors"
                    style={{
                      backgroundColor: selected ? "var(--bg-surface-2)" : "transparent",
                      color: selected ? "var(--text-1)" : "var(--text-2)",
                      border: selected ? "1px solid var(--border-control)" : "1px solid transparent",
                    }}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div
            id="onboarding-privacy-panel"
            role="tabpanel"
            aria-labelledby={`onboarding-tab-${tab}`}
          >
            <ul className="mt-4 divide-y" style={{ borderColor: "var(--border)" }}>
              {activeList.map((item) => (
                <li
                  key={item.title}
                  className="flex items-start gap-3 py-3.5"
                  style={{ borderColor: "var(--border)" }}
                >
                  <span
                    aria-hidden="true"
                    className="mt-1 flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-bold"
                    style={{
                      backgroundColor: tab === "observed" ? "var(--ok-soft)" : "var(--danger-soft)",
                      color: tab === "observed" ? "var(--ok)" : "var(--danger)",
                    }}
                  >
                    {tab === "observed" ? "✓" : "✕"}
                  </span>
                  <div>
                    <p className="text-sm font-medium" style={{ color: "var(--text-1)" }}>
                      {item.title}
                    </p>
                    <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
                      {item.detail}
                    </p>
                  </div>
                </li>
              ))}
            </ul>
          </div>
        </section>

        <section className="mica-panel flex flex-col justify-between rounded-2xl p-5 lg:col-span-5">
          <div>
            <p className="font-mono-tabular text-[11px] uppercase tracking-widest" style={{ color: "var(--text-3)" }}>
              Garantia fail-closed
            </p>
            <h2 className="font-display mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Você decide quando iniciar e quando parar
            </h2>
            <p className="mt-2 text-xs leading-relaxed" style={{ color: "var(--text-2)" }}>
              Toda sessão tem duração limitada (15, 30, 60 ou 90 minutos) e expira automaticamente.
              Bloqueio de tela, suspensão, troca de usuário ou falha do indicador na bandeja encerram a
              coleta imediatamente para <span className="font-mono-tabular">SAFE_OFF</span> sem retomada
              automática.
            </p>

            <dl
              className="mt-4 space-y-2 rounded-xl p-3.5 text-xs"
              style={{ backgroundColor: "var(--bg-root)", border: "1px solid var(--border)" }}
            >
              <div className="flex items-center justify-between gap-2">
                <dt style={{ color: "var(--text-2)" }}>Estado inicial</dt>
                <dd data-testid="estado-coleta" className="font-mono-tabular font-semibold" style={{ color: backendUnavailable ? "var(--danger)" : "var(--text-1)" }}>
                  {backendUnavailable ? "DESCONHECIDO" : sessionState}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt style={{ color: "var(--text-2)" }}>Autoridade de permissão</dt>
                <dd className="font-mono-tabular" style={{ color: "var(--accent)" }}>
                  PolicyEngine (Rust)
                </dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt style={{ color: "var(--text-2)" }}>Armazenamento</dt>
                <dd className="font-mono-tabular" style={{ color: "var(--text-1)" }}>
                  SQLite WAL local
                </dd>
              </div>
            </dl>
          </div>

          <div className="mt-5 flex flex-col gap-2.5 sm:flex-row">
            <button
              type="button"
              onClick={() => onNavigate("session")}
              className="btn-primary flex-1 rounded-lg px-4 py-2.5 text-sm"
            >
              Configurar primeira sessão
            </button>
            <button
              type="button"
              onClick={() => onNavigate("dashboard")}
              className="btn-secondary rounded-lg px-4 py-2.5 text-sm"
            >
              Continuar em OFF
            </button>
          </div>
        </section>
      </div>

      <section className="mica-panel rounded-2xl p-5" aria-label="Diagrama do fluxo fail-closed">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              Fluxo fail-closed do PolicyEngine
            </h2>
            <p className="text-xs" style={{ color: "var(--text-2)" }}>
              A interface nunca concede permissão: qualquer erro ou app incerto cai em bloqueio anônimo ou SAFE_OFF.
            </p>
          </div>
          <span className="font-mono-tabular text-[11px]" style={{ color: "var(--text-3)" }}>
            default deny
          </span>
        </div>

        <div className="overflow-x-auto">
          <svg
            viewBox="0 0 880 138"
            className="h-auto w-full min-w-[640px]"
            role="img"
            aria-label="Diagrama: Evento do SO passa por Lista de bloqueio, Apps permitidos e Consentimento antes de chegar ao Armazenamento local; falhas desviam para SAFE_OFF"
          >
            <defs>
              <marker id="arrow-muted" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path d="M0,1 L7,4 L0,7 Z" fill="#8E99AD" />
              </marker>
              <marker id="arrow-danger" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path d="M0,1 L7,4 L0,7 Z" fill="#E56B6F" />
              </marker>
            </defs>

            {[
              { x: 12, title: "1. Evento do SO", sub: "Estado / foco" },
              { x: 192, title: "2. Lista de bloqueio", sub: "9 categorias travadas" },
              { x: 372, title: "3. Apps permitidos", sub: "Seleção explícita" },
              { x: 552, title: "4. Consentimento", sub: "Prazo + escopo SHA" },
              { x: 732, title: "5. Armazenamento local", sub: "Metadados no dispositivo" },
            ].map((node, idx) => (
              <g key={node.title}>
                <rect
                  x={node.x}
                  y={16}
                  width="136"
                  height="54"
                  rx="10"
                  fill="#181B21"
                  stroke={idx === 3 ? "#6C8CFF" : "rgba(255,255,255,0.12)"}
                />
                <text x={node.x + 68} y={39} textAnchor="middle" fill="#F2F3F5" fontSize="12" fontWeight="600">
                  {node.title}
                </text>
                <text x={node.x + 68} y={56} textAnchor="middle" fill="#9298A6" fontSize="10.5">
                  {node.sub}
                </text>
                {idx < 4 && (
                  <line
                    x1={node.x + 136}
                    y1={43}
                    x2={node.x + 178}
                    y2={43}
                    stroke="#8E99AD"
                    strokeWidth="1.5"
                    markerEnd="url(#arrow-muted)"
                  />
                )}
              </g>
            ))}

            <line x1="260" y1="70" x2="260" y2="96" stroke="#E56B6F" strokeWidth="1.2" strokeDasharray="3 3" markerEnd="url(#arrow-danger)" />
            <line x1="440" y1="70" x2="440" y2="96" stroke="#E56B6F" strokeWidth="1.2" strokeDasharray="3 3" markerEnd="url(#arrow-danger)" />
            <line x1="620" y1="70" x2="620" y2="96" stroke="#E56B6F" strokeWidth="1.2" strokeDasharray="3 3" markerEnd="url(#arrow-danger)" />

            <rect x="200" y="98" width="480" height="30" rx="8" fill="rgba(229,107,111,0.12)" stroke="rgba(229,107,111,0.4)" />
            <text x="440" y="117" textAnchor="middle" fill="#E56B6F" fontSize="11.5" fontWeight="600">
              Bloqueado / incerto → Intervalo não observado · Erro / lock / sleep → SAFE_OFF (sem retomada automática)
            </text>
          </svg>
        </div>
      </section>
    </div>
  );
}