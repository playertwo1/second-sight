import type {
  ActivityState,
  AllowedDurationMinutes,
  FeedbackVerdict,
  ObservationQuality,
  SessionState,
  StoredSessionSummaryDto,
} from "../ipc/types";

export const KNOWN_SAFE_LABELS: Record<string, { label: string; group: string; monogram: string }> = {
  code: { label: "VS Code", group: "Desenvolvimento", monogram: "VS" },
  editor: { label: "Editor", group: "Desenvolvimento", monogram: "ED" },
  explorer: { label: "Explorador", group: "Sistema", monogram: "EX" },
  terminal_fixture: { label: "Terminal (Fixture)", group: "Fixture", monogram: "TF" },
  fixture_editor: { label: "Editor (Fixture)", group: "Fixture", monogram: "EF" },
  fixture_explorer: { label: "Explorador (Fixture)", group: "Fixture", monogram: "XF" },
  fixture_notes: { label: "Notas (Fixture)", group: "Fixture", monogram: "NF" },
  notepad: { label: "Bloco de Notas", group: "Texto", monogram: "BN" },
  "notepad++": { label: "Notepad++", group: "Texto", monogram: "N+" },
  devenv: { label: "Visual Studio", group: "Desenvolvimento", monogram: "DS" },
  idea64: { label: "IntelliJ IDEA", group: "Desenvolvimento", monogram: "IJ" },
  clion64: { label: "CLion", group: "Desenvolvimento", monogram: "CL" },
  rustrover64: { label: "RustRover", group: "Desenvolvimento", monogram: "RR" },
  rider64: { label: "Rider", group: "Desenvolvimento", monogram: "RD" },
  pycharm64: { label: "PyCharm", group: "Desenvolvimento", monogram: "PC" },
  webstorm64: { label: "WebStorm", group: "Desenvolvimento", monogram: "WS" },
  goland64: { label: "GoLand", group: "Desenvolvimento", monogram: "GL" },
  zed: { label: "Zed", group: "Desenvolvimento", monogram: "ZD" },
  sublime_text: { label: "Sublime Text", group: "Texto", monogram: "ST" },
  obsidian: { label: "Obsidian", group: "Notas", monogram: "OB" },
  figma: { label: "Figma", group: "Design", monogram: "FG" },
  blender: { label: "Blender", group: "Design", monogram: "BL" },
  winword: { label: "Word", group: "Documentos", monogram: "WD" },
  excel: { label: "Excel", group: "Documentos", monogram: "XL" },
  powerpnt: { label: "PowerPoint", group: "Documentos", monogram: "PP" },
  calc: { label: "Calculadora", group: "Utilitários", monogram: "CA" },
  calculatorapp: { label: "Calculadora", group: "Utilitários", monogram: "CA" },
  mspaint: { label: "Paint", group: "Design", monogram: "PT" },
};

export interface HardDenyCategoryInfo {
  id: string;
  title: string;
  description: string;
}

export const HARD_DENY_CATEGORIES: HardDenyCategoryInfo[] = [
  { id: "browser", title: "Navegadores", description: "Sem URLs, abas ou histórico de navegação" },
  { id: "email", title: "E-mail", description: "Caixas de entrada e assuntos bloqueados" },
  { id: "messaging", title: "Mensageiros", description: "Conversas privadas e corporativas excluídas" },
  { id: "password_manager", title: "Gerenciadores de senha", description: "Cofres e credenciais nunca observados" },
  { id: "finance", title: "Bancos e finanças", description: "Apps financeiros com bloqueio rígido" },
  { id: "sensitive_terminal", title: "Terminais sensíveis", description: "Sem leitura de comandos ou saídas" },
  { id: "vpn_corporate", title: "VPN corporativa", description: "Ferramentas de rede privada excluídas" },
  { id: "remote_desktop", title: "Acesso remoto (RDP)", description: "Sessões remotas sempre ignoradas" },
  { id: "admin_tool", title: "Ferramentas administrativas", description: "Consoles de sistema com privilégio elevado" },
];

export const DEFAULT_KNOWN_SAFE_APPS: string[] = [
  "code",
  "obsidian",
  "figma",
  "explorer",
  "notepad",
  "devenv",
  "idea64",
  "rustrover64",
  "zed",
  "winword",
  "excel",
  "calc",
];

export function friendlyAppMeta(appKey: string): { label: string; group: string; monogram: string } {
  const found = KNOWN_SAFE_LABELS[appKey.toLowerCase()];
  if (found) return found;
  const label = appKey
    .replaceAll("_", " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
  return {
    label,
    group: "Permitido",
    monogram: label.slice(0, 2).toUpperCase(),
  };
}

export function durationMinutesValue(duration: AllowedDurationMinutes | number): number {
  if (typeof duration === "number") {
    return Number.isFinite(duration) ? duration : 0;
  }
  switch (duration) {
    case "M15":
      return 15;
    case "M30":
      return 30;
    case "M60":
      return 60;
    case "M90":
      return 90;
  }
}

export function formatDurationMinutes(duration: AllowedDurationMinutes | number): string {
  return `${durationMinutesValue(duration)} min`;
}

export function formatDurationMs(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) {
    return `${hours}h ${String(minutes).padStart(2, "0")}m`;
  }
  if (minutes > 0) {
    return `${minutes}m ${String(seconds).padStart(2, "0")}s`;
  }
  return `${seconds}s`;
}

export function formatDurationShort(ms: number): string {
  const totalMinutes = Math.max(0, Math.round(ms / 60_000));
  if (totalMinutes >= 60) {
    const h = Math.floor(totalMinutes / 60);
    const m = totalMinutes % 60;
    return m === 0 ? `${h}h` : `${h}h ${m}m`;
  }
  return `${totalMinutes}m`;
}

export function formatCountdown(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function formatOffsetClock(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(totalSeconds / 60);
  const s = totalSeconds % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export interface SessionStateMeta {
  label: string;
  shortLabel: string;
  dotColor: string;
  bgColor: string;
  textColor: string;
  description: string;
}

export function sessionStateMeta(state: SessionState): SessionStateMeta {
  switch (state) {
    case "ACTIVE_METADATA":
      return {
        label: "Ativo · Metadados",
        shortLabel: "Ativo",
        dotColor: "var(--ok)",
        bgColor: "var(--ok-soft)",
        textColor: "var(--ok)",
        description: "Observando somente metadados dos aplicativos autorizados.",
      };
    case "PAUSED":
      return {
        label: "Pausado",
        shortLabel: "Pausado",
        dotColor: "var(--warn)",
        bgColor: "var(--warn-soft)",
        textColor: "var(--warn)",
        description: "Coleta interrompida temporariamente. Nenhum evento é gravado.",
      };
    case "CONSENT_PENDING":
      return {
        label: "Aguardando confirmação",
        shortLabel: "Preview",
        dotColor: "var(--accent)",
        bgColor: "var(--accent-soft)",
        textColor: "var(--accent)",
        description: "Revise o escopo proposto antes de iniciar a sessão.",
      };
    case "STOPPING":
      return {
        label: "Encerrando",
        shortLabel: "Encerrando",
        dotColor: "var(--warn)",
        bgColor: "var(--warn-soft)",
        textColor: "var(--warn)",
        description: "Fechando sessão atual com segurança.",
      };
    case "SAFE_OFF":
      return {
        label: "SAFE_OFF · Proteção acionada",
        shortLabel: "SAFE_OFF",
        dotColor: "var(--danger)",
        bgColor: "var(--danger-soft)",
        textColor: "var(--danger)",
        description: "Falha de política, energia ou indicador encerrou a coleta automaticamente.",
      };
    case "OFF":
    default:
      return {
        label: "Desligado (OFF)",
        shortLabel: "OFF",
        dotColor: "var(--text-3)",
        bgColor: "rgba(255, 255, 255, 0.05)",
        textColor: "var(--text-2)",
        description: "Nenhuma coleta ativa. Nenhum dado é observado ou gravado.",
      };
  }
}

export function formatSessionStateLabel(state: string): string {
  switch (state) {
    case "OFF":
      return "Desligado";
    case "SAFE_OFF":
      return "Proteção acionada";
    case "ACTIVE_METADATA":
    case "PAUSED":
    case "CONSENT_PENDING":
    case "STOPPING":
      return sessionStateMeta(state).shortLabel;
    default:
      return state;
  }
}

export function activityStateLabel(state: ActivityState): string {
  switch (state) {
    case "active":
      return "Ativo";
    case "idle":
      return "Ocioso";
    case "unobserved":
      return "Intervalo não observado";
  }
}

export function qualityLabel(quality: ObservationQuality): string {
  switch (quality) {
    case "observed":
      return "Observado";
    case "estimated_idle":
      return "Ociosidade estimada";
    case "gap":
      return "Lacuna anônima";
    case "recovered":
      return "Recuperado";
  }
}

export function formatVerdictLabel(verdict: FeedbackVerdict): string {
  switch (verdict) {
    case "useful":
      return "Útil";
    case "not_applicable":
      return "Não se aplica";
    case "edit_hypothesis":
      return "Hipótese editada";
    case "dismiss":
      return "Descartada";
  }
}

export function formatOpportunityStatusLabel(status: string): string {
  switch (status) {
    case "open":
      return "Aberta";
    case "reviewed":
      return "Revisada";
    case "dismissed":
      return "Descartada";
    case "candidate":
      return "Candidata";
    case "needs_confirmation":
      return "Aguardando confirmação";
    case "actionable":
      return "Acionável";
    case "trial":
      return "Em ensaio";
    case "measured":
      return "Medida";
    case "archived":
      return "Arquivada";
    default:
      return status;
  }
}

export function generateUuidV4(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = Math.floor(Math.random() * 16);
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

export function parseIpcError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object") {
    if ("message" in err && typeof (err as { message: unknown }).message === "string") {
      return (err as { message: string }).message;
    }
    if ("code" in err && typeof (err as { code: unknown }).code === "string") {
      return `Erro de política (${(err as { code: string }).code})`;
    }
  }
  return "Operação recusada pelo núcleo de política.";
}

export function formatSessionOptionLabel(
  session: StoredSessionSummaryDto,
  isLatest: boolean,
  demoSessionId: string,
): string {
  const parsed = new Date(session.started_at);
  const dateLabel = Number.isNaN(parsed.getTime())
    ? session.started_at
    : parsed.toLocaleString("pt-BR", {
        dateStyle: "short",
        timeStyle: "short",
      });
  const demoTag = session.id === demoSessionId ? " · Demo" : "";
  const latestTag = isLatest ? " (Mais recente)" : "";
  return `${dateLabel} · ${formatSessionStateLabel(session.state)}${demoTag}${latestTag}`;
}