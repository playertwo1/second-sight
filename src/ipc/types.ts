export type SessionState =
  | "OFF"
  | "CONSENT_PENDING"
  | "ACTIVE_METADATA"
  | "PAUSED"
  | "STOPPING"
  | "SAFE_OFF";

export type ConsentMode = "OFF" | "METADATA" | "ON_DEMAND";

export type ActivityState = "active" | "idle" | "unobserved";

export type ObservationQuality = "observed" | "estimated_idle" | "gap" | "recovered";

export type StopReason =
  | "user_stopped"
  | "expired"
  | "session_locked"
  | "system_suspended"
  | "logoff"
  | "session_disconnected"
  | "policy_failure"
  | "indicator_failure"
  | "sensor_error"
  | "crash_recovered"
  | "scope_changed";

export type AllowedDurationMinutes = "M15" | "M30" | "M60" | "M90";

export type AllowedDurationValue = 15 | 30 | 60 | 90;

export type ErrorCode =
  | "CONSENT_REQUIRED"
  | "SESSION_EXPIRED"
  | "DENIED_SCOPE"
  | "UNSUPPORTED"
  | "LOCKED"
  | "POLICY_UNAVAILABLE"
  | "STORAGE_FULL"
  | "MODEL_UNAVAILABLE"
  | "INVALID_INPUT"
  | "CANCELED";

export type ScreenId =
  | "onboarding"
  | "dashboard"
  | "session"
  | "activity"
  | "privacy"
  | "settings";

export type RetentionPolicy = "end_of_session" | "days1" | "days7" | "days30";

export interface SessionSnapshot {
  schema_version: number;
  session_id: string | null;
  consent_id: string | null;
  state: SessionState;
  mode: ConsentMode;
  policy_version: string;
  policy_scope_sha256: string;
  allowed_app_ids: string[];
  planned_ms: number;
  started_at_ms: number | null;
  expires_at_ms: number;
  ended_at_ms: number | null;
  stop_reason: StopReason | null;
}

export interface ConsentPreview {
  preview_id: string;
  schema_version: number;
  policy_version: string;
  policy_scope_sha256: string;
  mode: ConsentMode;
  allowed_app_ids: string[];
  duration: AllowedDurationMinutes;
  requested_at_ms: number;
  expires_at_ms: number;
}

export interface TrayStatusDto {
  state: SessionState;
  label: string;
  remaining_seconds: number;
  indicator_healthy: boolean;
}

export interface AppBreakdownDto {
  app_id: string;
  app_key: string;
  label: string;
  active_ms: number;
  idle_ms: number;
  share_pct: number;
  transitions: number;
}

export interface RhythmBucketDto {
  bucket_index: number;
  label: string;
  active_ms: number;
  idle_ms: number;
  unobserved_ms: number;
}

export interface DashboardSummaryDto {
  session_state: SessionState;
  session_id: string | null;
  active_ms: number;
  idle_ms: number;
  unobserved_ms: number;
  total_ms: number;
  coverage_pct: number;
  transitions: number;
  app_breakdown: AppBreakdownDto[];
  rhythm_buckets: RhythmBucketDto[];
  data_source: "empty" | "fixture_demo" | "session" | string;
}

export interface IntervalDto {
  id: string;
  session_id: string;
  app_id: string | null;
  app_key: string | null;
  app_label: string | null;
  start_ms: number;
  end_ms: number;
  duration_ms: number;
  state: ActivityState;
  quality: ObservationQuality;
}

export interface DomainErrorDto {
  code: ErrorCode;
  message: string;
}

export interface SessionRequestArgs {
  requestId: string;
  mode: ConsentMode;
  appKeys: string[];
  durationMinutes: AllowedDurationValue | AllowedDurationMinutes;
}

export interface SessionConfirmArgs {
  requestId: string;
  previewId: string;
}

export interface SessionActionArgs {
  requestId: string;
  sessionId: string;
}

export interface SessionStopArgs {
  requestId: string;
  sessionId: string;
  reason?: StopReason;
}

export interface IpcTransport {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
}

export interface PrivacyAuditDto {
  id: string;
  action: string;
  result: string;
  timestamp: string;
  policy_version: string;
}

export interface PrivacyOverviewDto {
  visual_bytes: number;
  captured_frames: number;
  network_requests: number;
  retention_policy: RetentionPolicy;
  sessions_count: number;
  intervals_count: number;
  aggregates_count: number;
  opportunities_count: number;
  privacy_audit: PrivacyAuditDto[];
  deletion_limitations_notice: string;
}

export type DeleteScopeDto =
  | { kind: "session"; session_id: string }
  | { kind: "older_than_days"; days: number }
  | { kind: "all_data" };

export interface DeleteReport {
  scope: unknown;
  deleted_sessions: number;
  deleted_intervals: number;
  deleted_aggregates: number;
  deleted_opportunities: number;
  wal_checkpointed: boolean;
  completed_at: string;
}

export interface DeleteResultDto {
  report: DeleteReport;
  notice: string;
}

export interface BackupResultDto {
  ok: boolean;
  message: string;
}

export interface DoctorCheck {
  key: string;
  ok: boolean;
  detail: string;
}

export interface DoctorReport {
  schema_version: number;
  policy_version: string;
  all_ok: boolean;
  checks: DoctorCheck[];
}

export interface IntegrationsLockedDto {
  lumen: boolean;
  segundamente: boolean;
  command: boolean;
}

export interface SettingsDto {
  cpu_limit_pct: number;
  pause_on_battery_saver: boolean;
  silent_alerts: boolean;
  reduced_motion: boolean;
  high_contrast: boolean;
  retention_policy: RetentionPolicy;
  integrations: IntegrationsLockedDto;
}

export interface SettingsUpdateDto {
  cpu_limit_pct?: number;
  pause_on_battery_saver?: boolean;
  silent_alerts?: boolean;
  reduced_motion?: boolean;
  high_contrast?: boolean;
  enable_lumen?: boolean;
  enable_segundamente?: boolean;
  enable_command?: boolean;
}