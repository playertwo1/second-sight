import {
  DEFAULT_KNOWN_SAFE_APPS,
  durationMinutesValue,
  friendlyAppMeta,
  generateUuidV4,
} from "../components/format";
import type {
  AllowedDurationMinutes,
  AppBreakdownDto,
  BackupResultDto,
  AutomationPlanDto,
  CatalogEntryDto,
  ConsentMode,
  ConsentPreview,
  DashboardSummaryDto,
  DeleteReport,
  DeleteResultDto,
  DeleteScopeDto,
  DoctorReport,
  DomainErrorDto,
  ExportFormat,
  ExportPreviewDto,
  ExportReceiptDto,
  FeedbackVerdict,
  IntervalDto,
  IpcTransport,
  PrivacyAuditDto,
  PrivacyOverviewDto,
  RetentionPolicy,
  OpportunityDto,
  RhythmBucketDto,
  SessionSnapshot,
  SessionState,
  SettingsDto,
  SettingsUpdateDto,
  StopReason,
  StoredSessionSummaryDto,
  TrayStatusDto,
  TrialRecordDto,
  TrialSummaryDto,
  WeeklyReportKpisDto,
} from "./types";

function domainError(code: DomainErrorDto["code"], message: string): DomainErrorDto {
  return { code, message };
}

function toDurationVariant(raw: unknown): AllowedDurationMinutes {
  const minutes =
    typeof raw === "number"
      ? raw
      : typeof raw === "string" && (raw === "M15" || raw === "M30" || raw === "M60" || raw === "M90")
        ? durationMinutesValue(raw)
        : Number(raw ?? 30);
  switch (minutes) {
    case 15:
      return "M15";
    case 30:
      return "M30";
    case 60:
      return "M60";
    case 90:
      return "M90";
    default:
      throw domainError("INVALID_INPUT", "Duração não permitida. Escolha 15, 30, 60 ou 90 minutos.");
  }
}

const FIXTURE_SESSION_ID = "00000000-0000-4000-8000-0000000000d0";
const FIXTURE_STARTED_AT = "2026-12-22T09:00:00Z";
const FIXTURE_ENDED_AT = "2026-12-22T10:00:00Z";
const POLICY_VERSION = "policy-v1";
const MOCK_DELETION_NOTICE =
  "A exclusão transacional com secure_delete, wal_checkpoint(TRUNCATE) e VACUUM remove resíduos lógicos do banco SQLite/WAL, mas não garante irrecuperabilidade forense em mídia SSD nem altera backups externos antigos.";

function validateMockBackupPath(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 260) {
    throw domainError("INVALID_INPUT", "Caminho local de backup inválido.");
  }
  if (trimmed.startsWith("\\\\") || trimmed.startsWith("//")) {
    throw domainError("DENIED_SCOPE", "Caminhos de rede (UNC) não são permitidos para backup local.");
  }
  for (let i = 0; i < trimmed.length; i += 1) {
    if (trimmed[i] === ":") {
      const isDrive = i === 1 && /^[a-zA-Z]$/.test(trimmed[0]);
      if (!isDrive) {
        throw domainError("DENIED_SCOPE", "Fluxo alternativo de dados (ADS) não é permitido.");
      }
    }
  }
  if (trimmed.includes("..")) {
    throw domainError("DENIED_SCOPE", "Segmentos '..' não são permitidos no caminho de backup.");
  }
  if (!/\.(db|sqlite|bak)$/i.test(trimmed)) {
    throw domainError("INVALID_INPUT", "O arquivo de backup deve usar extensão .db, .sqlite ou .bak.");
  }
  return trimmed;
}

function deterministicHexHash(input: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x01000193;
  for (let i = 0; i < input.length; i += 1) {
    const ch = input.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ (ch + i), 0x85ebca6b) >>> 0;
  }
  const part = (h1.toString(16).padStart(8, "0") + h2.toString(16).padStart(8, "0")).repeat(4);
  return part.slice(0, 64);
}

function buildFixtureIntervals(): IntervalDto[] {
  const spec: Array<{
    appKey: string | null;
    startMs: number;
    endMs: number;
    state: "active" | "idle" | "unobserved";
    quality: "observed" | "estimated_idle" | "gap";
  }> = [
    { appKey: "code", startMs: 0, endMs: 600_000, state: "active", quality: "observed" },
    { appKey: "obsidian", startMs: 600_000, endMs: 900_000, state: "active", quality: "observed" },
    { appKey: null, startMs: 900_000, endMs: 1_080_000, state: "unobserved", quality: "gap" },
    { appKey: "code", startMs: 1_080_000, endMs: 1_740_000, state: "active", quality: "observed" },
    { appKey: "explorer", startMs: 1_740_000, endMs: 1_860_000, state: "active", quality: "observed" },
    { appKey: "figma", startMs: 1_860_000, endMs: 2_340_000, state: "active", quality: "observed" },
    { appKey: null, startMs: 2_340_000, endMs: 2_520_000, state: "idle", quality: "estimated_idle" },
    { appKey: "code", startMs: 2_520_000, endMs: 3_000_000, state: "active", quality: "observed" },
    { appKey: null, startMs: 3_000_000, endMs: 3_180_000, state: "unobserved", quality: "gap" },
    { appKey: "notepad", startMs: 3_180_000, endMs: 3_360_000, state: "active", quality: "observed" },
    { appKey: "obsidian", startMs: 3_360_000, endMs: 3_600_000, state: "active", quality: "observed" },
  ];

  return spec.map((item, idx) => {
    const meta = item.appKey ? friendlyAppMeta(item.appKey) : null;
    return {
      id: `00000000-0000-4000-8000-${String(0x1000 + idx).padStart(12, "0")}`,
      session_id: FIXTURE_SESSION_ID,
      app_id: item.appKey ? `mock-${item.appKey}` : null,
      app_key: item.appKey,
      app_label: meta ? meta.label : null,
      start_ms: item.startMs,
      end_ms: item.endMs,
      duration_ms: item.endMs - item.startMs,
      state: item.state,
      quality: item.quality,
    };
  });
}

function summarize(
  intervals: IntervalDto[],
  sessionState: SessionState,
  dataSource: string,
  sessionId: string | null = FIXTURE_SESSION_ID,
): DashboardSummaryDto {
  if (intervals.length === 0) {
    return {
      session_state: sessionState,
      session_id: sessionId,
      active_ms: 0,
      idle_ms: 0,
      unobserved_ms: 0,
      total_ms: 0,
      coverage_pct: 0,
      transitions: 0,
      app_breakdown: [],
      rhythm_buckets: [],
      data_source: "empty",
    };
  }

  let activeMs = 0;
  let idleMs = 0;
  let unobservedMs = 0;
  let transitions = 0;
  const byApp = new Map<string, AppBreakdownDto>();

  for (let i = 0; i < intervals.length; i += 1) {
    const cur = intervals[i];
    if (cur.state === "active") activeMs += cur.duration_ms;
    else if (cur.state === "idle") idleMs += cur.duration_ms;
    else unobservedMs += cur.duration_ms;

    if (cur.app_key && cur.app_id && cur.app_label) {
      const existing = byApp.get(cur.app_key) ?? {
        app_id: cur.app_id,
        app_key: cur.app_key,
        label: cur.app_label,
        active_ms: 0,
        idle_ms: 0,
        share_pct: 0,
        transitions: 0,
      };
      if (cur.state === "active") existing.active_ms += cur.duration_ms;
      if (cur.state === "idle") existing.idle_ms += cur.duration_ms;

      const prev = i > 0 ? intervals[i - 1] : null;
      if (
        prev &&
        prev.end_ms === cur.start_ms &&
        prev.state === "active" &&
        cur.state === "active" &&
        prev.app_key &&
        prev.app_key !== cur.app_key
      ) {
        transitions += 1;
        existing.transitions += 1;
      }
      byApp.set(cur.app_key, existing);
    }
  }

  const totalMs = activeMs + idleMs + unobservedMs;
  const coveragePct = totalMs === 0 ? 0 : Math.min(100, Math.round(((activeMs + idleMs) * 100) / totalMs));
  const appBreakdown = Array.from(byApp.values())
    .map((entry) => ({
      ...entry,
      share_pct: activeMs === 0 ? 0 : Math.min(100, Math.round((entry.active_ms * 100) / activeMs)),
    }))
    .sort((a, b) => b.active_ms - a.active_ms || a.label.localeCompare(b.label));

  const bucketCount = 12;
  const minStart = intervals[0].start_ms;
  const maxEnd = intervals[intervals.length - 1].end_ms;
  const span = Math.max(1, maxEnd - minStart);
  const bucketSpan = Math.max(1, Math.floor(span / bucketCount));
  const rhythmBuckets: RhythmBucketDto[] = Array.from({ length: bucketCount }, (_, idx) => ({
    bucket_index: idx,
    label: `+${Math.floor((idx * bucketSpan) / 60_000)}m`,
    active_ms: 0,
    idle_ms: 0,
    unobserved_ms: 0,
  }));

  for (const interval of intervals) {
    let cursor = interval.start_ms;
    while (cursor < interval.end_ms) {
      const idx = Math.min(bucketCount - 1, Math.floor((cursor - minStart) / bucketSpan));
      const bEnd = idx === bucketCount - 1 ? maxEnd : minStart + (idx + 1) * bucketSpan;
      const sliceEnd = Math.min(interval.end_ms, Math.max(cursor + 1, bEnd));
      const delta = sliceEnd - cursor;
      if (interval.state === "active") rhythmBuckets[idx].active_ms += delta;
      else if (interval.state === "idle") rhythmBuckets[idx].idle_ms += delta;
      else rhythmBuckets[idx].unobserved_ms += delta;
      cursor = sliceEnd;
    }
  }

  return {
    session_state: sessionState,
    session_id: sessionId,
    active_ms: activeMs,
    idle_ms: idleMs,
    unobserved_ms: unobservedMs,
    total_ms: totalMs,
    coverage_pct: coveragePct,
    transitions,
    app_breakdown: appBreakdown,
    rhythm_buckets: rhythmBuckets,
    data_source: dataSource,
  };
}

function buildSeedShortcuts(): CatalogEntryDto[] {
  const verifiedAt = "2026-12-22T00:00:00Z";
  const winDocs =
    "https://support.microsoft.com/en-us/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec";
  const vscodeDocs = "https://code.visualstudio.com/docs/reference/default-keybindings";
  const wtDocs = "https://learn.microsoft.com/en-us/windows/terminal/customize-settings/actions";
  return [
    {
      item: {
        id: "06000000-0000-4000-8000-000000000001",
        app_id: "mock-windows_11",
        version_range: "22H2-25H2",
        layout: "any",
        action: "alternar_janelas",
        chord: "Alt+Tab",
        docs_url: winDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
    {
      item: {
        id: "06000000-0000-4000-8000-000000000002",
        app_id: "mock-windows_11",
        version_range: "22H2-25H2",
        layout: "any",
        action: "ajustar_janela_lado_a_lado",
        chord: "Win+Left / Win+Right",
        docs_url: winDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
    {
      item: {
        id: "06000000-0000-4000-8000-000000000011",
        app_id: "mock-editor",
        version_range: "1.80-1.99",
        layout: "any",
        action: "abrir_paleta_comandos",
        chord: "Ctrl+Shift+P",
        docs_url: vscodeDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
    {
      item: {
        id: "06000000-0000-4000-8000-000000000012",
        app_id: "mock-editor",
        version_range: "1.80-1.99",
        layout: "any",
        action: "buscar_arquivo_rapido",
        chord: "Ctrl+P",
        docs_url: vscodeDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
    {
      item: {
        id: "06000000-0000-4000-8000-000000000021",
        app_id: "mock-explorer",
        version_range: "10.0-11.99",
        layout: "any",
        action: "focar_barra_endereco",
        chord: "Ctrl+L",
        docs_url: winDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
    {
      item: {
        id: "06000000-0000-4000-8000-000000000031",
        app_id: "mock-terminal_fixture",
        version_range: "1.18-1.99",
        layout: "any",
        action: "abrir_nova_aba",
        chord: "Ctrl+Shift+T",
        docs_url: wtDocs,
        verified_at: verifiedAt,
      },
      platform: "windows-11",
      learned: false,
      practice_count: 0,
    },
  ];
}

function buildFixtureOpportunities(): OpportunityDto[] {
  const now = new Date().toISOString();
  return [
    {
      id: "05000000-0000-4000-8000-000000000001",
      session_id: FIXTURE_SESSION_ID,
      rule_key: "R01",
      rule_version: 1,
      kind: "r01_pair_alternation",
      hypothesis: "Talvez exista um fluxo de ida e volta entre dois aplicativos permitidos.",
      confidence: "low",
      status: "needs_confirmation",
      observation_kind: "authorized_app_transitions",
      evidence_id: "05100000-0000-4000-8000-000000000001",
      interval_count: 6,
      count: 5,
      window_ms: 600_000,
      coverage_bps: 9000,
      coverage_pct: 90,
      bounded_range: "0..340000ms",
      limitation:
        "O que não sabemos: observamos apenas metadados de tempo entre aplicativos permitidos; não lemos conteúdo, títulos de janela, URLs nem intenção. Trocas de aplicativo podem ser parte necessária do trabalho.",
      next_action:
        "Confirmar se ambos os aplicativos são necessários para essa etapa e se a alternância faz sentido no seu fluxo.",
      created_at: now,
      review_note: null,
      review_verdict: null,
    },
    {
      id: "05000000-0000-4000-8000-000000000002",
      session_id: FIXTURE_SESSION_ID,
      rule_key: "R02",
      rule_version: 1,
      kind: "r02_short_returns",
      hypothesis:
        "Foram observados retornos curtos ao mesmo aplicativo permitido; talvez valha revisar a navegação.",
      confidence: "low",
      status: "needs_confirmation",
      observation_kind: "authorized_short_returns",
      evidence_id: "05100000-0000-4000-8000-000000000002",
      interval_count: 7,
      count: 3,
      window_ms: 600_000,
      coverage_bps: 9000,
      coverage_pct: 90,
      bounded_range: "340000..537000ms",
      limitation:
        "O que não sabemos: observamos apenas metadados temporais; não lemos conteúdo nem sabemos se esses retornos curtos envolvem o mesmo passo interno ou atividades distintas. Trocas rápidas podem ser necessárias.",
      next_action:
        "Confirmar se esses retornos curtos fazem parte do seu fluxo normal ou se um ajuste de organização ajudaria.",
      created_at: now,
      review_note: null,
      review_verdict: null,
    },
  ];
}

function summarizeMockTrials(
  taskId: string,
  records: TrialRecordDto[],
  declaredWeeklyFrequency: number | null,
): TrialSummaryDto {
  const seen = new Set<string>();
  const deltas: number[] = [];
  let totalGain = 0;

  for (const rec of records) {
    if (rec.task_id !== taskId || !rec.comparable || seen.has(rec.id)) continue;
    seen.add(rec.id);
    const delta = rec.baseline_ms - rec.alternative_ms;
    deltas.push(delta);
    totalGain += delta;
  }

  let medianDiffMs: number | null = null;
  if (deltas.length >= 3) {
    const sorted = [...deltas].sort((a, b) => a - b);
    const mid = Math.floor(sorted.length / 2);
    medianDiffMs =
      sorted.length % 2 === 1
        ? sorted[mid]
        : Math.trunc((sorted[mid - 1] + sorted[mid]) / 2);
  }

  const potentialGainMs =
    medianDiffMs !== null &&
    medianDiffMs > 0 &&
    declaredWeeklyFrequency !== null &&
    declaredWeeklyFrequency > 0
      ? medianDiffMs * declaredWeeklyFrequency
      : null;

  return {
    task_id: taskId,
    sample_count: deltas.length,
    median_diff_ms: medianDiffMs,
    total_measured_gain_ms: totalGain,
    potential_gain_ms: potentialGainMs,
    comparable_only: true,
  };
}

function renderPlanMarkdown(templateId: string, description: string): { title: string; markdown: string } {
  const titleMap: Record<string, string> = {
    organize_synthetic_copies: "Plano revisável — Organizar cópias sintéticas",
    shortcut_practice_plan: "Plano revisável — Treino manual de atalhos",
    diagnostic_review: "Plano revisável — Revisão diagnóstica",
    manual_checklist: "Plano revisável — Checklist manual",
  };
  const title = titleMap[templateId] ?? titleMap.manual_checklist;
  const markdown = [
    `# ${title}`,
    "",
    "> **Aviso:** O Second Sight **não executa** este plano automaticamente. Este documento é apenas um rascunho revisável para execução manual pelo usuário.",
    "",
    "## Objetivo",
    `- Tarefa declarada: ${description}`,
    "",
    "## Passos manuais",
    "1. Revisar as entradas e saídas esperadas da tarefa declarada.",
    "2. Executar cada etapa manualmente, conferindo o resultado intermediário.",
    "3. Registrar o tempo gasto apenas se desejar comparar antes/depois.",
    "",
    "## Rollback",
    "- Interromper imediatamente se o resultado divergir do esperado.",
    "- Reverter manualmente apenas os itens alterados utilizando backup prévio.",
  ].join("\n");
  return { title, markdown };
}

export interface MockSeedSession {
  session: StoredSessionSummaryDto;
  intervals: IntervalDto[];
  opportunities?: OpportunityDto[];
}

export interface MockRuntimeOptions {
  initialState?: SessionState;
  preloadFixture?: boolean;
  seedSessions?: MockSeedSession[];
}

export function createMockIpcTransport(options: MockRuntimeOptions = {}): IpcTransport {
  let snapshot: SessionSnapshot = {
    schema_version: 1,
    session_id: null,
    consent_id: null,
    state: options.initialState ?? "OFF",
    mode: "OFF",
    policy_version: POLICY_VERSION,
    policy_scope_sha256: "",
    allowed_app_ids: [],
    planned_ms: 0,
    started_at_ms: null,
    expires_at_ms: 0,
    ended_at_ms: null,
    stop_reason: options.initialState === "SAFE_OFF" ? "indicator_failure" : null,
  };
  let pendingPreview: ConsentPreview | null = null;
  let intervals: IntervalDto[] = options.preloadFixture ? buildFixtureIntervals() : [];
  const storedSessions = new Map<string, StoredSessionSummaryDto>();
  if (options.preloadFixture) {
    storedSessions.set(FIXTURE_SESSION_ID, {
      id: FIXTURE_SESSION_ID,
      started_at: FIXTURE_STARTED_AT,
      ended_at: FIXTURE_ENDED_AT,
      state: "OFF",
    });
  }
  let opportunities: OpportunityDto[] = options.preloadFixture ? buildFixtureOpportunities() : [];
  if (options.seedSessions) {
    for (const seed of options.seedSessions) {
      storedSessions.set(seed.session.id, { ...seed.session });
      intervals = [...intervals, ...seed.intervals.map((i) => ({ ...i }))];
      if (seed.opportunities) {
        opportunities = [...opportunities, ...seed.opportunities.map((o) => ({ ...o }))];
      }
    }
  }
  let retentionPolicy: RetentionPolicy = "days30";
  let settings: SettingsDto = {
    cpu_limit_pct: 5,
    idle_threshold_secs: 120,
    pause_on_battery_saver: true,
    silent_alerts: true,
    reduced_motion: false,
    high_contrast: false,
    retention_policy: retentionPolicy,
    integrations: {
      lumen: false,
      segundamente: false,
      command: false,
    },
  };
  const privacyAudit: PrivacyAuditDto[] = [];

  const pushAudit = (action: string, result = "ok") => {
    privacyAudit.unshift({
      id: generateUuidV4(),
      action,
      result,
      timestamp: new Date().toISOString(),
      policy_version: POLICY_VERSION,
    });
  };
  let trialRecords: TrialRecordDto[] = [];
  const shortcuts: CatalogEntryDto[] = buildSeedShortcuts();
  let plans: AutomationPlanDto[] = [];
  const pendingExports = new Map<string, ExportPreviewDto>();

  const listSortedSessions = (): StoredSessionSummaryDto[] =>
    Array.from(storedSessions.values())
      .map((s) => ({ ...s }))
      .sort((a, b) => b.started_at.localeCompare(a.started_at));

  const resolveTargetSessionId = (rawSessionId: unknown): string | null => {
    if (typeof rawSessionId === "string" && rawSessionId.trim().length > 0) {
      return rawSessionId.trim();
    }
    const sorted = listSortedSessions();
    const withIntervals = sorted.find((s) => intervals.some((i) => i.session_id === s.id));
    if (withIntervals) {
      return withIntervals.id;
    }
    if (sorted.length > 0) {
      return sorted[0].id;
    }
    return intervals[0]?.session_id ?? null;
  };

  const getTrayStatus = (): TrayStatusDto => {
    const now = Date.now();
    const remainingSeconds =
      snapshot.state === "ACTIVE_METADATA" || snapshot.state === "PAUSED"
        ? Math.max(0, Math.floor((snapshot.expires_at_ms - now) / 1000))
        : 0;
    const label =
      snapshot.state === "ACTIVE_METADATA"
        ? `Second Sight — Ativo (${Math.floor(remainingSeconds / 60)}m)`
        : snapshot.state === "PAUSED"
          ? "Second Sight — Pausado"
          : snapshot.state === "SAFE_OFF"
            ? "Second Sight — SAFE_OFF"
            : "Second Sight — Desligado";
    return {
      state: snapshot.state,
      label,
      remaining_seconds: remainingSeconds,
      indicator_healthy: snapshot.state !== "SAFE_OFF",
    };
  };

  return {
    async invoke<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
      switch (command) {
        case "session_get_state":
          return { ...snapshot } as T;

        case "session_list_known_safe_apps":
          return [...DEFAULT_KNOWN_SAFE_APPS] as T;

        case "tray_get_status":
          return getTrayStatus() as T;

        case "session_request": {
          const mode = (args.mode as ConsentMode) ?? "METADATA";
          const appKeys = (args.appKeys as string[]) ?? [];
          const duration = toDurationVariant(args.durationMinutes);
          const durationMinutes = durationMinutesValue(duration);
          if (mode !== "METADATA") {
            throw domainError("DENIED_SCOPE", "Apenas o modo METADATA está habilitado no MVP.");
          }
          if (appKeys.length === 0) {
            throw domainError("INVALID_INPUT", "Selecione ao menos um aplicativo permitido.");
          }
          const allowedSet = new Set(DEFAULT_KNOWN_SAFE_APPS);
          const invalid = appKeys.find((k) => !allowedSet.has(k));
          if (invalid) {
            throw domainError("DENIED_SCOPE", `Aplicativo bloqueado ou fora do catálogo seguro: ${invalid}`);
          }
          const sorted = [...new Set(appKeys)].sort();
          const now = Date.now();
          pendingPreview = {
            preview_id: generateUuidV4(),
            schema_version: 1,
            policy_version: POLICY_VERSION,
            policy_scope_sha256: deterministicHexHash(`${mode}:${duration}:${sorted.join(",")}`),
            mode,
            allowed_app_ids: sorted.map((k) => `mock-${k}`),
            duration,
            requested_at_ms: now,
            expires_at_ms: now + 60_000,
          };
          snapshot = {
            ...snapshot,
            state: "CONSENT_PENDING",
            mode,
            policy_scope_sha256: pendingPreview.policy_scope_sha256,
            allowed_app_ids: pendingPreview.allowed_app_ids,
            planned_ms: durationMinutes * 60_000,
          };
          return { ...pendingPreview } as T;
        }

        case "session_confirm": {
          const previewId = String(args.previewId ?? "");
          if (!pendingPreview) {
            throw domainError("CONSENT_REQUIRED", "Nenhum preview de consentimento pendente.");
          }
          if (Date.now() > pendingPreview.expires_at_ms) {
            pendingPreview = null;
            throw domainError("SESSION_EXPIRED", "Preview expirado. Solicite um novo consentimento.");
          }
          if (pendingPreview.preview_id !== previewId) {
            throw domainError("INVALID_INPUT", "Preview inválido para confirmação.");
          }
          const now = Date.now();
          const durationMs = durationMinutesValue(pendingPreview.duration) * 60_000;
          snapshot = {
            schema_version: 1,
            session_id: generateUuidV4(),
            consent_id: generateUuidV4(),
            state: "ACTIVE_METADATA",
            mode: "METADATA",
            policy_version: POLICY_VERSION,
            policy_scope_sha256: pendingPreview.policy_scope_sha256,
            allowed_app_ids: [...pendingPreview.allowed_app_ids],
            planned_ms: durationMs,
            started_at_ms: now,
            expires_at_ms: now + durationMs,
            ended_at_ms: null,
            stop_reason: null,
          };
          if (snapshot.session_id) {
            storedSessions.set(snapshot.session_id, {
              id: snapshot.session_id,
              started_at: new Date(now).toISOString(),
              ended_at: null,
              state: snapshot.state,
            });
          }
          pendingPreview = null;
          return { ...snapshot } as T;
        }

        case "session_pause": {
          if (snapshot.state !== "ACTIVE_METADATA") {
            throw domainError("INVALID_INPUT", "Apenas uma sessão ativa pode ser pausada.");
          }
          snapshot = { ...snapshot, state: "PAUSED" };
          if (snapshot.session_id && storedSessions.has(snapshot.session_id)) {
            const existing = storedSessions.get(snapshot.session_id)!;
            storedSessions.set(snapshot.session_id, { ...existing, state: snapshot.state });
          }
          return { ...snapshot } as T;
        }

        case "session_resume": {
          if (snapshot.state !== "PAUSED") {
            throw domainError("INVALID_INPUT", "Apenas uma sessão pausada pode ser retomada.");
          }
          snapshot = { ...snapshot, state: "ACTIVE_METADATA" };
          if (snapshot.session_id && storedSessions.has(snapshot.session_id)) {
            const existing = storedSessions.get(snapshot.session_id)!;
            storedSessions.set(snapshot.session_id, { ...existing, state: snapshot.state });
          }
          return { ...snapshot } as T;
        }

        case "session_stop": {
          const reason = (args.reason as StopReason | undefined) ?? "user_stopped";
          const endedAtMs = Date.now();
          pendingPreview = null;
          snapshot = {
            ...snapshot,
            state: "OFF",
            mode: "OFF",
            ended_at_ms: endedAtMs,
            stop_reason: reason,
          };
          if (snapshot.session_id && storedSessions.has(snapshot.session_id)) {
            const existing = storedSessions.get(snapshot.session_id)!;
            storedSessions.set(snapshot.session_id, {
              ...existing,
              ended_at: new Date(endedAtMs).toISOString(),
              state: snapshot.state,
            });
          }
          return { ...snapshot } as T;
        }

        case "session_reset_safe_off": {
          if (snapshot.state !== "SAFE_OFF") {
            throw domainError("INVALID_INPUT", "Reset disponível apenas em SAFE_OFF.");
          }
          snapshot = {
            ...snapshot,
            state: "OFF",
            mode: "OFF",
            stop_reason: null,
          };
          return { ...snapshot } as T;
        }

        case "activity_get_dashboard_summary": {
          const targetSessionId = resolveTargetSessionId(args.sessionId);
          const scopedIntervals = targetSessionId
            ? intervals.filter((i) => i.session_id === targetSessionId)
            : [];
          const source =
            scopedIntervals.length === 0
              ? "empty"
              : targetSessionId === FIXTURE_SESSION_ID
                ? "fixture_demo"
                : "session";
          return summarize(scopedIntervals, snapshot.state, source, targetSessionId) as T;
        }

        case "activity_list_intervals": {
          const targetSessionId = resolveTargetSessionId(args.sessionId);
          if (!targetSessionId) return [] as T;
          return intervals.filter((i) => i.session_id === targetSessionId) as T;
        }

        case "activity_load_fixture_demo": {
          const fixtureIntervals = buildFixtureIntervals();
          intervals = [
            ...intervals.filter((i) => i.session_id !== FIXTURE_SESSION_ID),
            ...fixtureIntervals,
          ];
          storedSessions.set(FIXTURE_SESSION_ID, {
            id: FIXTURE_SESSION_ID,
            started_at: FIXTURE_STARTED_AT,
            ended_at: FIXTURE_ENDED_AT,
            state: "OFF",
          });
          if (!opportunities.some((o) => o.session_id === FIXTURE_SESSION_ID)) {
            opportunities = [...opportunities, ...buildFixtureOpportunities()];
          }
          return summarize(fixtureIntervals, snapshot.state, "fixture_demo", FIXTURE_SESSION_ID) as T;
        }

        case "privacy_get_overview": {
          const overview: PrivacyOverviewDto = {
            visual_bytes: 0,
            captured_frames: 0,
            network_requests: 0,
            retention_policy: retentionPolicy,
            sessions_count: storedSessions.size,
            intervals_count: intervals.length,
            aggregates_count: intervals.length > 0 ? 5 : 0,
            opportunities_count: opportunities.length,
            stored_sessions: listSortedSessions(),
            privacy_audit: [...privacyAudit],
            deletion_limitations_notice: MOCK_DELETION_NOTICE,
          };
          return overview as T;
        }

        case "privacy_set_retention": {
          const next = (args.retention as RetentionPolicy) ?? "days30";
          retentionPolicy = next;
          settings = { ...settings, retention_policy: next };
          pushAudit("retention_updated");
          const report: DeleteReport = {
            scope: { older_than_days: { days: next === "days1" ? 1 : next === "days7" ? 7 : next === "days30" ? 30 : 0 } },
            deleted_sessions: 0,
            deleted_intervals: 0,
            deleted_aggregates: 0,
            deleted_opportunities: 0,
            wal_checkpointed: true,
            completed_at: new Date().toISOString(),
          };
          return report as T;
        }

        case "privacy_delete_data": {
          const confirmed = Boolean(args.confirmed);
          if (!confirmed) {
            throw domainError("CANCELED", "Exclusão cancelada: confirmação explícita obrigatória.");
          }
          const scope = (args.scope as DeleteScopeDto) ?? { kind: "all_data" };
          let deletedSessions: number;
          let deletedIntervals: number;
          let deletedAggregates: number;
          let deletedOpportunities: number;

          if (scope.kind === "session") {
            const targetSessionId = scope.session_id;
            if (!storedSessions.has(targetSessionId)) {
              throw domainError(
                "INVALID_INPUT",
                "Sessão selecionada não encontrada no armazenamento local.",
              );
            }
            storedSessions.delete(targetSessionId);
            const beforeIntervals = intervals.length;
            const removedOppIds = new Set(
              opportunities
                .filter((o) => o.session_id === targetSessionId)
                .map((o) => o.id),
            );
            intervals = intervals.filter((i) => i.session_id !== targetSessionId);
            deletedIntervals = beforeIntervals - intervals.length;
            deletedSessions = 1;
            deletedAggregates = deletedIntervals > 0 ? 5 : 0;
            const beforeOpps = opportunities.length;
            opportunities = opportunities.filter((o) => o.session_id !== targetSessionId);
            deletedOpportunities = beforeOpps - opportunities.length;
            trialRecords = trialRecords.filter(
              (r) => !r.opportunity_id || !removedOppIds.has(r.opportunity_id),
            );
            if (intervals.length === 0) {
              trialRecords = [];
              plans = [];
            }
            pendingExports.clear();
          } else {
            deletedIntervals = intervals.length;
            deletedAggregates = intervals.length > 0 ? 5 : 0;
            deletedSessions = storedSessions.size;
            deletedOpportunities = opportunities.length;
            storedSessions.clear();
            intervals = [];
            opportunities = [];
            trialRecords = [];
            plans = [];
            pendingExports.clear();
          }

          pushAudit("privacy_delete");
          const result: DeleteResultDto = {
            report: {
              scope,
              deleted_sessions: deletedSessions,
              deleted_intervals: deletedIntervals,
              deleted_aggregates: deletedAggregates,
              deleted_opportunities: deletedOpportunities,
              wal_checkpointed: true,
              completed_at: new Date().toISOString(),
            },
            notice: MOCK_DELETION_NOTICE,
          };
          return result as T;
        }

        case "privacy_backup_local": {
          validateMockBackupPath(String(args.path ?? ""));
          pushAudit("backup_created");
          const res: BackupResultDto = {
            ok: true,
            message: "Backup local criado e verificado com integridade.",
          };
          return res as T;
        }

        case "privacy_restore_local": {
          validateMockBackupPath(String(args.path ?? ""));
          pushAudit("backup_restored");
          const res: BackupResultDto = {
            ok: true,
            message: "Backup local validado e restaurado com sucesso.",
          };
          return res as T;
        }

        case "health_doctor": {
          const healthy = snapshot.state !== "SAFE_OFF";
          const report: DoctorReport = {
            schema_version: 1,
            policy_version: POLICY_VERSION,
            all_ok: healthy,
            checks: [
              {
                key: "windows_11",
                ok: true,
                detail: "Plataforma Windows compatível detectada (sem exposição de hostname ou usuário).",
              },
              {
                key: "user_mode_non_admin",
                ok: true,
                detail: "Execução em modo usuário sem elevação nem serviço administrativo.",
              },
              {
                key: "sqlite_wal_acl",
                ok: true,
                detail: "SQLite WAL, ACL local e integrity_check aprovados.",
              },
              {
                key: "policy_engine",
                ok: healthy,
                detail: healthy
                  ? `PolicyEngine íntegro na versão ${POLICY_VERSION} (default-deny ativo).`
                  : "PolicyEngine em SAFE_OFF: verifique o indicador e o listener antes de reiniciar.",
              },
              {
                key: "network_zero",
                ok: true,
                detail: "0 sockets abertos, 0 portas HTTP locais e 0 conexões externas.",
              },
              {
                key: "tray_and_listener",
                ok: healthy,
                detail: healthy
                  ? "Indicador da bandeja e listener de sessão/energia saudáveis."
                  : "Indicador ou listener de eventos do sistema indisponível (fail-closed ativo).",
              },
              {
                key: "visual_spike_disabled",
                ok: true,
                detail: "Feature second-sight-visual-spike desligada por padrão (ADR-004).",
              },
            ],
          };
          return report as T;
        }

        case "settings_get":
          return {
            ...settings,
            retention_policy: retentionPolicy,
            integrations: { lumen: false, segundamente: false, command: false },
          } as T;

        case "settings_update": {
          const patch = (args.patch as SettingsUpdateDto) ?? {};
          if (patch.enable_lumen || patch.enable_segundamente || patch.enable_command) {
            throw domainError("DENIED_SCOPE", "Integrações externas permanecem desativadas no MVP.");
          }
          if (patch.cpu_limit_pct !== undefined) {
            if (patch.cpu_limit_pct < 1 || patch.cpu_limit_pct > 20) {
              throw domainError("INVALID_INPUT", "Limite de CPU deve estar entre 1% e 20%.");
            }
            settings = { ...settings, cpu_limit_pct: patch.cpu_limit_pct };
          }
          if (patch.idle_threshold_secs !== undefined) {
            if (
              !Number.isInteger(patch.idle_threshold_secs) ||
              patch.idle_threshold_secs < 30 ||
              patch.idle_threshold_secs > 900
            ) {
              throw domainError(
                "INVALID_INPUT",
                "Tempo de inatividade deve estar entre 30 e 900 segundos.",
              );
            }
            settings = { ...settings, idle_threshold_secs: patch.idle_threshold_secs };
          }
          if (patch.pause_on_battery_saver !== undefined) {
            settings = { ...settings, pause_on_battery_saver: patch.pause_on_battery_saver };
          }
          if (patch.silent_alerts !== undefined) {
            settings = { ...settings, silent_alerts: patch.silent_alerts };
          }
          if (patch.reduced_motion !== undefined) {
            settings = { ...settings, reduced_motion: patch.reduced_motion };
          }
          if (patch.high_contrast !== undefined) {
            settings = { ...settings, high_contrast: patch.high_contrast };
          }
          pushAudit("settings_updated");
          return {
            ...settings,
            retention_policy: retentionPolicy,
            integrations: { lumen: false, segundamente: false, command: false },
          } as T;
        }

        case "opportunities_list": {
          const targetSessionId = resolveTargetSessionId(args.sessionId);
          if (
            targetSessionId === FIXTURE_SESSION_ID &&
            intervals.some((i) => i.session_id === FIXTURE_SESSION_ID) &&
            !opportunities.some((o) => o.session_id === FIXTURE_SESSION_ID)
          ) {
            opportunities = [...opportunities, ...buildFixtureOpportunities()];
          }
          const scoped = targetSessionId
            ? opportunities.filter((o) => o.session_id === targetSessionId)
            : opportunities;
          return scoped.slice(0, 3).map((o) => ({ ...o })) as T;
        }

        case "opportunity_review": {
          const oppId = String(args.opportunityId ?? "");
          const verdict = args.verdict as FeedbackVerdict;
          const safeNote = typeof args.safeNote === "string" ? args.safeNote.trim() || null : null;
          const target = opportunities.find((o) => o.id === oppId);
          if (!target) {
            throw domainError("INVALID_INPUT", "Oportunidade não encontrada.");
          }
          if (verdict === "useful") {
            target.status = "actionable";
            target.confidence = "confirmed";
          } else if (verdict === "dismiss" || verdict === "not_applicable") {
            target.status = "dismissed";
          } else if (verdict === "edit_hypothesis") {
            if (!safeNote) {
              throw domainError("INVALID_INPUT", "edit_hypothesis exige texto revisado em safeNote.");
            }
            target.hypothesis = safeNote;
          }
          target.review_verdict = verdict;
          target.review_note = safeNote;
          return { ...target } as T;
        }

        case "trials_record": {
          const taskId = String(args.taskId ?? "");
          const opportunityId = typeof args.opportunityId === "string" ? args.opportunityId : null;
          const baselineMs = Number(args.baselineMs ?? 0);
          const alternativeMs = Number(args.alternativeMs ?? 0);
          const comparable = Boolean(args.comparable);
          const freqRaw = args.declaredWeeklyFrequency;
          const freq =
            typeof freqRaw === "number" && freqRaw > 0 ? Math.floor(freqRaw) : null;
          const delta = baselineMs - alternativeMs;
          const result = !comparable
            ? "not_comparable"
            : delta > 0
              ? "improvement"
              : delta < 0
                ? "regression"
                : "neutral";
          const record: TrialRecordDto = {
            id: generateUuidV4(),
            task_id: taskId,
            opportunity_id: opportunityId,
            baseline_ms: baselineMs,
            alternative_ms: alternativeMs,
            comparable,
            result,
            created_at: new Date().toISOString(),
          };
          trialRecords.push(record);
          const summary = summarizeMockTrials(taskId, trialRecords, freq);
          return { record, summary } as T;
        }

        case "trials_summary": {
          const taskId = String(args.taskId ?? "");
          const freqRaw = args.declaredWeeklyFrequency;
          const freq =
            typeof freqRaw === "number" && freqRaw > 0 ? Math.floor(freqRaw) : null;
          const recs = trialRecords.filter((r) => r.task_id === taskId);
          const summary = summarizeMockTrials(taskId, trialRecords, freq);
          return [recs, summary] as T;
        }

        case "shortcuts_search": {
          const query = String(args.query ?? "").trim().toLowerCase();
          const appFilter = String(args.appFilter ?? "").trim().toLowerCase();
          return shortcuts
            .filter((entry) => {
              const appOk =
                !appFilter ||
                appFilter === "all" ||
                entry.item.app_id.toLowerCase().includes(appFilter) ||
                entry.platform.toLowerCase().includes(appFilter);
              if (!appOk) return false;
              if (!query) return true;
              return (
                entry.item.action.toLowerCase().includes(query) ||
                entry.item.chord.toLowerCase().includes(query) ||
                entry.item.layout.toLowerCase().includes(query) ||
                entry.platform.toLowerCase().includes(query)
              );
            })
            .map((e) => ({ ...e, item: { ...e.item } })) as T;
        }

        case "shortcuts_mark_learned": {
          const shortcutId = String(args.shortcutId ?? "");
          const learned = Boolean(args.learned);
          const entry = shortcuts.find((e) => e.item.id === shortcutId);
          if (!entry) {
            throw domainError("INVALID_INPUT", "Atalho não encontrado.");
          }
          entry.learned = learned;
          return { ...entry, item: { ...entry.item } } as T;
        }

        case "plans_list":
          return plans.map((p) => ({ ...p })) as T;

        case "plans_draft": {
          const taskId = String(args.taskId ?? "");
          const desc = String(args.voluntaryDescription ?? "").trim();
          const templateId = String(args.safeTemplateId ?? "manual_checklist").trim();
          if (!desc) {
            throw domainError("INVALID_INPUT", "Descrição voluntária vazia.");
          }
          const lower = desc.toLowerCase();
          if (lower.includes("rm -rf") || lower.includes("remove-item") || lower.includes("format ")) {
            throw domainError("DENIED_SCOPE", "Descrição contém padrão destrutivo não permitido.");
          }
          const { title, markdown } = renderPlanMarkdown(templateId, desc);
          const plan: AutomationPlanDto = {
            id: generateUuidV4(),
            task_id: taskId,
            title,
            plan_markdown: markdown,
            risk: "low",
            status: "draft",
            created_at: new Date().toISOString(),
          };
          plans = [plan, ...plans];
          return { ...plan } as T;
        }

        case "plans_discard": {
          const planId = String(args.planId ?? "");
          const before = plans.length;
          plans = plans.filter((p) => p.id !== planId);
          return (plans.length < before) as T;
        }

        case "reports_get_weekly_kpis": {
          const sum = summarize(intervals, snapshot.state, intervals.length > 0 ? "fixture_demo" : "empty");
          const validated = opportunities.filter(
            (o) => o.status === "actionable" || o.status === "trial" || o.status === "measured",
          ).length;
          const seenTrials = new Set<string>();
          let totalGain = 0;
          for (const rec of trialRecords) {
            if (!rec.comparable || seenTrials.has(rec.id)) continue;
            seenTrials.add(rec.id);
            totalGain += rec.baseline_ms - rec.alternative_ms;
          }
          const kpis: WeeklyReportKpisDto = {
            sessions_count: intervals.length > 0 ? 1 : 0,
            total_active_ms: sum.active_ms,
            total_idle_ms: sum.idle_ms,
            total_unobserved_ms: sum.unobserved_ms,
            average_coverage_pct: sum.coverage_pct,
            transitions_count: sum.transitions,
            validated_opportunities: validated,
            measured_trials_count: seenTrials.size,
            total_measured_gain_ms: totalGain,
            daily_series:
              intervals.length > 0
                ? [
                    {
                      label: "S1",
                      active_ms: sum.active_ms,
                      idle_ms: sum.idle_ms,
                      unobserved_ms: sum.unobserved_ms,
                      coverage_pct: sum.coverage_pct,
                    },
                  ]
                : [],
            data_source: sum.data_source,
          };
          return kpis as T;
        }

        case "export_preview": {
          const format = (args.format as ExportFormat) ?? "markdown";
          const includePlans = Boolean(args.includePlans);
          const rawDestination = typeof args.destination === "string" ? args.destination.trim() : "";
          if (!rawDestination) {
            throw domainError(
              "INVALID_INPUT",
              "Informe um destino local explícito para gerar a prévia de exportação.",
            );
          }
          if (includePlans && plans.length === 0) {
            throw domainError(
              "INVALID_INPUT",
              "Não há rascunhos de planos disponíveis para exportação.",
            );
          }

          let selectedSessions: StoredSessionSummaryDto[] = [];
          if (!includePlans) {
            const allSessions: StoredSessionSummaryDto[] =
              storedSessions.size > 0
                ? listSortedSessions()
                : Array.from(new Set(intervals.map((i) => i.session_id))).map((id) => ({
                    id,
                    started_at: new Date().toISOString(),
                    ended_at: null,
                    state: snapshot.state,
                  }));

            if (args.sessionIds !== undefined && args.sessionIds !== null) {
              if (!Array.isArray(args.sessionIds) || args.sessionIds.length === 0) {
                throw domainError(
                  "INVALID_INPUT",
                  "seleção de sessões para exportação está vazia",
                );
              }
              const requestedIds = Array.from(
                new Set(
                  args.sessionIds
                    .map((id) => (typeof id === "string" ? id.trim() : ""))
                    .filter((id) => id.length > 0),
                ),
              );
              if (requestedIds.length === 0) {
                throw domainError(
                  "INVALID_INPUT",
                  "seleção de sessões para exportação está vazia",
                );
              }
              const byId = new Map(allSessions.map((s) => [s.id, s]));
              selectedSessions = requestedIds
                .map((id) => byId.get(id))
                .filter((s): s is StoredSessionSummaryDto => s !== undefined);
              if (selectedSessions.length === 0) {
                throw domainError(
                  "INVALID_INPUT",
                  "Nenhuma das sessões selecionadas foi encontrada para exportação.",
                );
              }
            } else {
              selectedSessions = allSessions;
              if (selectedSessions.length === 0) {
                throw domainError(
                  "INVALID_INPUT",
                  "Não há sessões disponíveis para exportação.",
                );
              }
            }
          }

          const sessionSummaries = selectedSessions.map((session) => {
            const sessionIntervals = intervals.filter((i) => i.session_id === session.id);
            const sum = summarize(
              sessionIntervals,
              snapshot.state,
              session.id === FIXTURE_SESSION_ID ? "fixture_demo" : "session",
              session.id,
            );
            return { session, sum };
          });

          const totalActiveMs = sessionSummaries.reduce((acc, item) => acc + item.sum.active_ms, 0);
          const totalIdleMs = sessionSummaries.reduce((acc, item) => acc + item.sum.idle_ms, 0);
          const totalUnobservedMs = sessionSummaries.reduce(
            (acc, item) => acc + item.sum.unobserved_ms,
            0,
          );
          const totalMs = totalActiveMs + totalIdleMs + totalUnobservedMs;
          const totalCoveragePct =
            totalMs === 0 ? 0 : Math.min(100, Math.round(((totalActiveMs + totalIdleMs) * 100) / totalMs));

          let payload: string;
          if (format === "markdown") {
            payload = includePlans
              ? plans.map((p) => p.plan_markdown).join("\n\n---\n\n")
              : `# Exportação Second Sight\n\n- Sessões: ${sessionSummaries.length}\n- Ativo observado (ms): ${totalActiveMs}\n- Ocioso estimado (ms): ${totalIdleMs}\n- Não observado (ms): ${totalUnobservedMs}\n- Cobertura (%): ${totalCoveragePct}\n${sessionSummaries.map(({ session, sum }) => `- Sessão ${session.id}: ${sum.active_ms} ms ativo`).join("\n")}\n`;
          } else if (format === "json") {
            payload = JSON.stringify(
              {
                schema_version: 1,
                format: "json",
                destination: rawDestination,
                record_count: includePlans ? plans.length : sessionSummaries.length,
                records: includePlans
                  ? plans.map((p) => ({ kind: "plan", plan_id: p.id, title: p.title, risk: p.risk, status: p.status }))
                  : sessionSummaries.map(({ session, sum }) => ({
                      kind: "session",
                      session_id: session.id,
                      active_ms: sum.active_ms,
                      idle_ms: sum.idle_ms,
                      unobserved_ms: sum.unobserved_ms,
                      transitions: sum.transitions,
                    })),
              },
              null,
              2,
            );
          } else {
            payload = includePlans
              ? `kind,id,timestamp,summary,active_ms,idle_ms,unobserved_ms,transitions,status\n${plans.map((p) => `plan,${p.id},${p.created_at},"${p.title.replaceAll('"', '""')}",0,0,0,0,${p.status}`).join("\n")}\n`
              : `kind,id,timestamp,summary,active_ms,idle_ms,unobserved_ms,transitions,status\n${sessionSummaries.map(({ session, sum }) => `session,${session.id},${session.started_at},,${sum.active_ms},${sum.idle_ms},${sum.unobserved_ms},${sum.transitions},observed`).join("\n")}\n`;
          }
          const preview: ExportPreviewDto = {
            preview_id: generateUuidV4(),
            format,
            destination: rawDestination,
            payload_minimal: payload,
            payload_hash_sha256: deterministicHexHash(payload),
            record_count: includePlans ? plans.length : sessionSummaries.length,
          };
          pendingExports.set(preview.preview_id, preview);
          return { ...preview } as T;
        }

        case "export_confirm": {
          const previewId = String(args.previewId ?? "");
          const preview = pendingExports.get(previewId);
          if (!preview) {
            throw domainError("CONSENT_REQUIRED", "Preview de exportação ausente ou já expirado.");
          }
          pendingExports.delete(previewId);
          const receipt: ExportReceiptDto = {
            export_id: generateUuidV4(),
            format: preview.format,
            destination: preview.destination,
            payload_hash_sha256: preview.payload_hash_sha256,
            exported_at: new Date().toISOString(),
            status: "exported",
          };
          return receipt as T;
        }

        default:
          throw domainError("UNSUPPORTED", `Comando IPC não suportado: ${command}`);
      }
    },
  };
}
