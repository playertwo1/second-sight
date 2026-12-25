import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { durationMinutesValue } from "../components/format";
import { createMockIpcTransport } from "./mockRuntime";
import type {
  BackupResultDto,
  ConsentPreview,
  DashboardSummaryDto,
  DeleteReport,
  DeleteResultDto,
  DeleteScopeDto,
  DoctorReport,
  IntervalDto,
  IpcTransport,
  PrivacyOverviewDto,
  RetentionPolicy,
  SessionActionArgs,
  SessionConfirmArgs,
  SessionRequestArgs,
  SessionSnapshot,
  SessionStopArgs,
  SettingsDto,
  SettingsUpdateDto,
  TrayStatusDto,
} from "./types";

const tauriTransport: IpcTransport = {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    return tauriInvoke<T>(command, args);
  },
};

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

let activeTransport: IpcTransport | null = null;

/** Injeta um transporte customizado (usado por testes Vitest ou preview controlado). */
export function setIpcTransport(transport: IpcTransport | null): void {
  activeTransport = transport;
}

function getTransport(): IpcTransport {
  if (activeTransport) return activeTransport;
  if (isTauriRuntime()) return tauriTransport;
  activeTransport = createMockIpcTransport();
  return activeTransport;
}

export function sessionGetState(): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_get_state");
}

export function sessionRequest(args: SessionRequestArgs): Promise<ConsentPreview> {
  return getTransport().invoke<ConsentPreview>("session_request", {
    requestId: args.requestId,
    mode: args.mode,
    appKeys: args.appKeys,
    durationMinutes: durationMinutesValue(args.durationMinutes),
  });
}

export function sessionConfirm(args: SessionConfirmArgs): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_confirm", {
    requestId: args.requestId,
    previewId: args.previewId,
  });
}

export function sessionPause(args: SessionActionArgs): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_pause", {
    requestId: args.requestId,
    sessionId: args.sessionId,
  });
}

export function sessionResume(args: SessionActionArgs): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_resume", {
    requestId: args.requestId,
    sessionId: args.sessionId,
  });
}

export function sessionStop(args: SessionStopArgs): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_stop", {
    requestId: args.requestId,
    sessionId: args.sessionId,
    reason: args.reason ?? null,
  });
}

export function sessionResetSafeOff(): Promise<SessionSnapshot> {
  return getTransport().invoke<SessionSnapshot>("session_reset_safe_off");
}

export function sessionListKnownSafeApps(): Promise<string[]> {
  return getTransport().invoke<string[]>("session_list_known_safe_apps");
}

export function trayGetStatus(): Promise<TrayStatusDto> {
  return getTransport().invoke<TrayStatusDto>("tray_get_status");
}

export function activityGetDashboardSummary(sessionId?: string | null): Promise<DashboardSummaryDto> {
  return getTransport().invoke<DashboardSummaryDto>("activity_get_dashboard_summary", {
    sessionId: sessionId ?? null,
  });
}

export function activityListIntervals(sessionId?: string | null): Promise<IntervalDto[]> {
  return getTransport().invoke<IntervalDto[]>("activity_list_intervals", {
    sessionId: sessionId ?? null,
  });
}

export function activityLoadFixtureDemo(): Promise<DashboardSummaryDto> {
  return getTransport().invoke<DashboardSummaryDto>("activity_load_fixture_demo");
}

export function privacyGetOverview(): Promise<PrivacyOverviewDto> {
  return getTransport().invoke<PrivacyOverviewDto>("privacy_get_overview");
}

export function privacySetRetention(retention: RetentionPolicy): Promise<DeleteReport> {
  return getTransport().invoke<DeleteReport>("privacy_set_retention", { retention });
}

export function privacyDeleteData(
  scope: DeleteScopeDto,
  confirmed: boolean,
): Promise<DeleteResultDto> {
  return getTransport().invoke<DeleteResultDto>("privacy_delete_data", {
    scope,
    confirmed,
  });
}

export function privacyBackupLocal(path: string): Promise<BackupResultDto> {
  return getTransport().invoke<BackupResultDto>("privacy_backup_local", { path });
}

export function privacyRestoreLocal(path: string): Promise<BackupResultDto> {
  return getTransport().invoke<BackupResultDto>("privacy_restore_local", { path });
}

export function healthDoctor(): Promise<DoctorReport> {
  return getTransport().invoke<DoctorReport>("health_doctor");
}

export function settingsGet(): Promise<SettingsDto> {
  return getTransport().invoke<SettingsDto>("settings_get");
}

export function settingsUpdate(patch: SettingsUpdateDto): Promise<SettingsDto> {
  return getTransport().invoke<SettingsDto>("settings_update", { patch });
}