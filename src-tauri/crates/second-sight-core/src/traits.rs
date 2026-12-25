//! Contratos internos congelados do Second Sight (`SPEC.md` §10).
//!
//! Permitem desenvolver `second-sight-platform` (`S03`), `second-sight-storage`
//! (`S04`), `second-sight-analysis` (`S05`) e `second-sight-export` (`S06`) em
//! paralelo sem precisar re-editar `second-sight-core`.

use uuid::Uuid;

use crate::domain::{
    ActivityInterval, AllowedDurationMinutes, AutomationPlan, ConsentMode, ConsentPreview,
    DeleteReport, DeleteScope, DoctorReport, ExportFormat, ExportPreview, ExportReceipt,
    ExportSelection, FeedbackVerdict, MinimumActivityEvent, OpaqueAppId, Opportunity,
    OsLifecycleEvent, OsState, SessionAggregate, SessionSnapshot, ShortcutItem, StopReason,
    TrialRecord, TrialSummary,
};
use crate::error::DomainError;
use crate::policy::PolicyDecision;

/// Controle de ciclo de vida e consentimento da sessão (`IConsentService`).
pub trait ConsentService: Send + Sync {
    fn request_session(
        &self,
        request_id: Uuid,
        mode: ConsentMode,
        raw_app_keys: Vec<String>,
        duration: AllowedDurationMinutes,
    ) -> Result<ConsentPreview, DomainError>;

    fn confirm(&self, request_id: Uuid, preview_id: Uuid) -> Result<SessionSnapshot, DomainError>;

    fn pause(&self, request_id: Uuid, session_id: Uuid) -> Result<SessionSnapshot, DomainError>;

    fn resume(&self, request_id: Uuid, session_id: Uuid) -> Result<SessionSnapshot, DomainError>;

    fn stop(
        &self,
        request_id: Uuid,
        session_id: Uuid,
        reason: StopReason,
    ) -> Result<SessionSnapshot, DomainError>;

    fn snapshot(&self) -> SessionSnapshot;

    fn handle_os_event(&self, event: OsLifecycleEvent) -> SessionSnapshot;
}

/// Gate obrigatório de autorização antes de qualquer leitura de plataforma (`IPolicyEngine`).
pub trait PolicyEngine: Send + Sync {
    fn can_observe(
        &self,
        snapshot: &SessionSnapshot,
        app_key: &str,
        mode: ConsentMode,
        os_state: OsState,
        now_ms: u64,
    ) -> PolicyDecision;
}

/// Fonte mínima de atividade sem conteúdo (`IActivitySource`).
pub trait ActivitySource: Send + Sync {
    fn read(&self, snapshot: &SessionSnapshot)
        -> Result<Option<MinimumActivityEvent>, DomainError>;
}

/// Consolidador de eventos em intervalos sem sobreposição (`IIntervalizer`).
pub trait Intervalizer: Send {
    fn accept(&mut self, event: MinimumActivityEvent)
        -> Result<Vec<ActivityInterval>, DomainError>;

    fn flush(&mut self, session_id: Uuid, end_ms: u64) -> Vec<ActivityInterval>;
}

/// Motor determinístico de hipóteses e oportunidades (`IPatternEngine`).
pub trait PatternEngine: Send + Sync {
    fn evaluate(
        &self,
        session_id: Uuid,
        rule_version: u32,
        intervals: &[ActivityInterval],
    ) -> Result<Vec<Opportunity>, DomainError>;
}

/// Serviço de revisão e feedback humano de sugestões (`ISuggestionService`).
pub trait SuggestionService: Send + Sync {
    fn review(
        &self,
        opportunity_id: Uuid,
        verdict: FeedbackVerdict,
        safe_note: Option<String>,
    ) -> Result<Opportunity, DomainError>;
}

/// Catálogo curado e verificado de atalhos (`IShortcutCatalog`).
pub trait ShortcutCatalog: Send + Sync {
    fn find(
        &self,
        app_id: OpaqueAppId,
        app_version: &str,
        action: &str,
        layout: &str,
    ) -> Result<Vec<ShortcutItem>, DomainError>;
}

/// Serviço de registro e comparação de ensaios pareados (`ITrialService`).
pub trait TrialService: Send + Sync {
    fn record(
        &self,
        task_id: Uuid,
        opportunity_id: Option<Uuid>,
        baseline_ms: u64,
        alternative_ms: u64,
        comparable: bool,
        declared_weekly_frequency: Option<u32>,
    ) -> Result<(TrialRecord, TrialSummary), DomainError>;
}

/// Serviço de rascunho de planos revisáveis em Markdown, sem executor (`IPlanService`).
pub trait PlanService: Send + Sync {
    fn draft(
        &self,
        task_id: Uuid,
        voluntary_description: &str,
        safe_template_id: &str,
    ) -> Result<AutomationPlan, DomainError>;
}

/// Serviço de relatórios agregados e cobertura (`IReportService`).
pub trait ReportService: Send + Sync {
    fn get_aggregates(
        &self,
        from_utc: &str,
        to_utc: &str,
        app_filter: Option<OpaqueAppId>,
    ) -> Result<Vec<SessionAggregate>, DomainError>;
}

/// Serviço de exportação manual com preview e confirmação (`IExportService`).
pub trait ExportService: Send + Sync {
    fn preview(
        &self,
        selection: ExportSelection,
        format: ExportFormat,
        destination: &str,
    ) -> Result<ExportPreview, DomainError>;

    fn confirm(&self, preview_id: Uuid, request_id: Uuid) -> Result<ExportReceipt, DomainError>;
}

/// Serviço de exclusão efetiva e privacidade (`IPrivacyService`).
pub trait PrivacyService: Send + Sync {
    fn delete(&self, scope: DeleteScope, confirmed: bool) -> Result<DeleteReport, DomainError>;
}

/// Diagnóstico local redigido (`IHealthService`).
pub trait HealthService: Send + Sync {
    fn doctor(&self) -> DoctorReport;
}
