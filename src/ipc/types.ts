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

export type ScreenId = "onboarding" | "dashboard" | "session" | "activity";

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