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
  ConsentMode,
  ConsentPreview,
  DashboardSummaryDto,
  DeleteReport,
  DeleteResultDto,
  DeleteScopeDto,
  DoctorReport,
  DomainErrorDto,
  IntervalDto,
  IpcTransport,
  PrivacyAuditDto,
  PrivacyOverviewDto,
  RetentionPolicy,
  RhythmBucketDto,
  SessionSnapshot,
  SessionState,
  SettingsDto,
  SettingsUpdateDto,
  StopReason,
  TrayStatusDto,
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

function summarize(intervals: IntervalDto[], sessionState: SessionState, dataSource: string): DashboardSummaryDto {
  if (intervals.length === 0) {
    return {
      session_state: sessionState,
      session_id: null,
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
    session_id: FIXTURE_SESSION_ID,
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

export interface MockRuntimeOptions {
  initialState?: SessionState;
  preloadFixture?: boolean;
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
  let retentionPolicy: RetentionPolicy = "days7";
  let settings: SettingsDto = {
    cpu_limit_pct: 5,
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
          pendingPreview = null;
          return { ...snapshot } as T;
        }

        case "session_pause": {
          if (snapshot.state !== "ACTIVE_METADATA") {
            throw domainError("INVALID_INPUT", "Apenas uma sessão ativa pode ser pausada.");
          }
          snapshot = { ...snapshot, state: "PAUSED" };
          return { ...snapshot } as T;
        }

        case "session_resume": {
          if (snapshot.state !== "PAUSED") {
            throw domainError("INVALID_INPUT", "Apenas uma sessão pausada pode ser retomada.");
          }
          snapshot = { ...snapshot, state: "ACTIVE_METADATA" };
          return { ...snapshot } as T;
        }

        case "session_stop": {
          const reason = (args.reason as StopReason | undefined) ?? "user_stopped";
          pendingPreview = null;
          snapshot = {
            ...snapshot,
            state: "OFF",
            mode: "OFF",
            ended_at_ms: Date.now(),
            stop_reason: reason,
          };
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

        case "activity_get_dashboard_summary":
          return summarize(intervals, snapshot.state, intervals.length > 0 ? "fixture_demo" : "empty") as T;

        case "activity_list_intervals":
          return [...intervals] as T;

        case "activity_load_fixture_demo":
          intervals = buildFixtureIntervals();
          return summarize(intervals, snapshot.state, "fixture_demo") as T;

        case "privacy_get_overview": {
          const overview: PrivacyOverviewDto = {
            visual_bytes: 0,
            captured_frames: 0,
            network_requests: 0,
            retention_policy: retentionPolicy,
            sessions_count: intervals.length > 0 ? 1 : 0,
            intervals_count: intervals.length,
            aggregates_count: intervals.length > 0 ? 5 : 0,
            opportunities_count: 0,
            privacy_audit: [...privacyAudit],
            deletion_limitations_notice: MOCK_DELETION_NOTICE,
          };
          return overview as T;
        }

        case "privacy_set_retention": {
          const next = (args.retention as RetentionPolicy) ?? "days7";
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
          const deletedIntervals = intervals.length;
          const deletedAggregates = intervals.length > 0 ? 5 : 0;
          const deletedSessions = intervals.length > 0 ? 1 : 0;
          intervals = [];
          pushAudit("privacy_delete");
          const result: DeleteResultDto = {
            report: {
              scope,
              deleted_sessions: deletedSessions,
              deleted_intervals: deletedIntervals,
              deleted_aggregates: deletedAggregates,
              deleted_opportunities: 0,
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
                key: "sqlite_wal_integrity",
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

        default:
          throw domainError("UNSUPPORTED", `Comando IPC não suportado: ${command}`);
      }
    },
  };
}