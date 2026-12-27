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
  | "opportunities"
  | "review"
  | "shortcuts"
  | "automations"
  | "reports"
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

export interface StoredSessionSummaryDto {
  id: string;
  started_at: string;
  ended_at: string | null;
  state: string;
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
  stored_sessions: StoredSessionSummaryDto[];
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
  idle_threshold_secs: number;
  pause_on_battery_saver: boolean;
  silent_alerts: boolean;
  reduced_motion: boolean;
  high_contrast: boolean;
  retention_policy: RetentionPolicy;
  integrations: IntegrationsLockedDto;
}

export interface SettingsUpdateDto {
  cpu_limit_pct?: number;
  idle_threshold_secs?: number;
  pause_on_battery_saver?: boolean;
  silent_alerts?: boolean;
  reduced_motion?: boolean;
  high_contrast?: boolean;
  enable_lumen?: boolean;
  enable_segundamente?: boolean;
  enable_command?: boolean;
}

export type OpportunityConfidence = "low" | "medium" | "confirmed";

export type OpportunityStatus =
  | "candidate"
  | "needs_confirmation"
  | "actionable"
  | "dismissed"
  | "trial"
  | "measured"
  | "archived";

export type FeedbackVerdict = "useful" | "not_applicable" | "edit_hypothesis" | "dismiss";

export interface OpportunityDto {
  id: string;
  session_id: string;
  rule_key: string;
  rule_version: number;
  kind: string;
  hypothesis: string;
  confidence: OpportunityConfidence;
  status: OpportunityStatus;
  observation_kind: string;
  evidence_id: string;
  interval_count: number;
  count: number;
  window_ms: number;
  coverage_bps: number;
  coverage_pct: number;
  bounded_range: string;
  limitation: string;
  next_action: string;
  created_at: string;
  review_note: string | null;
  review_verdict: FeedbackVerdict | null;
}

export interface TrialRecordDto {
  id: string;
  task_id: string;
  opportunity_id: string | null;
  baseline_ms: number;
  alternative_ms: number;
  comparable: boolean;
  result: string;
  created_at: string;
}

export interface TrialSummaryDto {
  task_id: string;
  sample_count: number;
  median_diff_ms: number | null;
  total_measured_gain_ms: number;
  potential_gain_ms: number | null;
  comparable_only: boolean;
}

export interface TrialRecordResponseDto {
  record: TrialRecordDto;
  summary: TrialSummaryDto;
}

export interface ShortcutItemDto {
  id: string;
  app_id: string;
  version_range: string;
  layout: string;
  action: string;
  chord: string;
  docs_url: string;
  verified_at: string;
}

export interface CatalogEntryDto {
  item: ShortcutItemDto;
  platform: string;
  learned: boolean;
  practice_count: number;
}

export interface AutomationPlanDto {
  id: string;
  task_id: string;
  title: string;
  plan_markdown: string;
  risk: string;
  status: string;
  created_at: string;
}

export interface WeeklyCoveragePointDto {
  label: string;
  active_ms: number;
  idle_ms: number;
  unobserved_ms: number;
  coverage_pct: number;
}

export interface WeeklyReportKpisDto {
  sessions_count: number;
  total_active_ms: number;
  total_idle_ms: number;
  total_unobserved_ms: number;
  average_coverage_pct: number;
  transitions_count: number;
  validated_opportunities: number;
  measured_trials_count: number;
  total_measured_gain_ms: number;
  daily_series: WeeklyCoveragePointDto[];
  data_source: string;
}

export type ExportFormat = "markdown" | "json" | "csv";

export interface ExportPreviewDto {
  preview_id: string;
  format: ExportFormat;
  destination: string;
  payload_minimal: string;
  payload_hash_sha256: string;
  record_count: number;
}

export interface ExportReceiptDto {
  export_id: string;
  format: ExportFormat;
  destination: string;
  payload_hash_sha256: string;
  exported_at: string;
  status: string;
}
