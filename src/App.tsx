import { useCallback, useEffect, useRef, useState } from "react";
import { AppShell } from "./components/AppShell";
import { CommandPalette } from "./components/CommandPalette";
import { generateUuidV4, parseIpcError } from "./components/format";
import {
  activityGetDashboardSummary,
  activityListIntervals,
  activityLoadFixtureDemo,
  exportConfirm,
  exportPreview,
  isTauriRuntime,
  opportunitiesList,
  opportunityReview,
  plansDiscard,
  plansDraft,
  plansList,
  privacyGetOverview,
  reportsGetWeeklyKpis,
  sessionConfirm,
  sessionGetState,
  sessionListKnownSafeApps,
  sessionPause,
  sessionRequest,
  sessionResetSafeOff,
  sessionResume,
  sessionStop,
  settingsGet,
  shortcutsMarkLearned,
  shortcutsSearch,
  trayGetStatus,
  trialsRecord,
  trialsSummary,
} from "./ipc/client";
import type {
  AllowedDurationMinutes,
  AutomationPlanDto,
  CatalogEntryDto,
  ConsentPreview,
  DashboardSummaryDto,
  ExportFormat,
  ExportPreviewDto,
  ExportReceiptDto,
  FeedbackVerdict,
  IntervalDto,
  OpportunityDto,
  ScreenId,
  SessionSnapshot,
  SettingsDto,
  StoredSessionSummaryDto,
  TrayStatusDto,
  TrialRecordDto,
  TrialSummaryDto,
  WeeklyReportKpisDto,
} from "./ipc/types";
import { ActivityPage } from "./pages/ActivityPage";
import { AutomationsPage } from "./pages/AutomationsPage";
import { DashboardPage } from "./pages/DashboardPage";
import { NewSessionPage } from "./pages/NewSessionPage";
import { OnboardingPage } from "./pages/OnboardingPage";
import { OpportunitiesPage } from "./pages/OpportunitiesPage";
import { OpportunityDetailPage } from "./pages/OpportunityDetailPage";
import { PrivacyPage } from "./pages/PrivacyPage";
import { ReportsPage } from "./pages/ReportsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { ShortcutsPage } from "./pages/ShortcutsPage";

const INITIAL_SNAPSHOT: SessionSnapshot = {
  schema_version: 1,
  session_id: null,
  consent_id: null,
  state: "OFF",
  mode: "OFF",
  policy_version: "policy-v1",
  policy_scope_sha256: "",
  allowed_app_ids: [],
  planned_ms: 0,
  started_at_ms: null,
  expires_at_ms: 0,
  ended_at_ms: null,
  stop_reason: null,
};

const INITIAL_TRAY: TrayStatusDto = {
  state: "OFF",
  label: "Second Sight — Desligado",
  remaining_seconds: 0,
  indicator_healthy: true,
};

const INITIAL_SUMMARY: DashboardSummaryDto = {
  session_state: "OFF",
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

const INITIAL_KPIS: WeeklyReportKpisDto = {
  sessions_count: 0,
  total_active_ms: 0,
  total_idle_ms: 0,
  total_unobserved_ms: 0,
  average_coverage_pct: 0,
  transitions_count: 0,
  validated_opportunities: 0,
  measured_trials_count: 0,
  total_measured_gain_ms: 0,
  daily_series: [],
  data_source: "empty",
};

export default function App() {
  const [activeScreen, setActiveScreen] = useState<ScreenId>("onboarding");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [snapshot, setSnapshot] = useState<SessionSnapshot>(INITIAL_SNAPSHOT);
  const [trayStatus, setTrayStatus] = useState<TrayStatusDto>(INITIAL_TRAY);
  const [availableApps, setAvailableApps] = useState<string[]>([]);
  const [preview, setPreview] = useState<ConsentPreview | null>(null);
  const [summary, setSummary] = useState<DashboardSummaryDto>(INITIAL_SUMMARY);
  const [intervals, setIntervals] = useState<IntervalDto[]>([]);
  const [storedSessions, setStoredSessions] = useState<StoredSessionSummaryDto[]>([]);
  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(null);
  const selectedSessionIdRef = useRef<string | null>(null);
  const [opportunities, setOpportunities] = useState<OpportunityDto[]>([]);
  const [selectedOpportunityId, setSelectedOpportunityId] = useState<string | null>(null);
  const [trials, setTrials] = useState<TrialRecordDto[]>([]);
  const [trialSummary, setTrialSummary] = useState<TrialSummaryDto | null>(null);
  const [shortcuts, setShortcuts] = useState<CatalogEntryDto[]>([]);
  const [plans, setPlans] = useState<AutomationPlanDto[]>([]);
  const [kpis, setKpis] = useState<WeeklyReportKpisDto>(INITIAL_KPIS);
  const [activeExportPreview, setActiveExportPreview] = useState<ExportPreviewDto | null>(null);
  const [activeExportReceipt, setActiveExportReceipt] = useState<ExportReceiptDto | null>(null);
  const exportPreviewSeqRef = useRef(0);
  const inFlightExportPreviewSeqRef = useRef<number | null>(null);
  const [reportsIncludePlans, setReportsIncludePlans] = useState(false);
  const [settings, setSettings] = useState<SettingsDto | null>(null);
  const [hydrating, setHydrating] = useState(true);
  const [busyAction, setBusyAction] = useState(false);
  const [backendUnavailable, setBackendUnavailable] = useState(false);
  const [globalError, setGlobalError] = useState<string | null>(null);
  const errorFromBackendRef = useRef(false);
  const userNavigatedRef = useRef(false);

  const reportBackendFailure = useCallback((err: unknown) => {
    setBackendUnavailable(true);
    setTrayStatus((prev) => ({ ...prev, indicator_healthy: false }));
    errorFromBackendRef.current = true;
    setGlobalError(parseIpcError(err));
  }, []);

  const reportActionError = useCallback((err: unknown) => {
    errorFromBackendRef.current = false;
    setGlobalError(parseIpcError(err));
  }, []);

  const clearBackendFailure = useCallback(() => {
    setBackendUnavailable(false);
    if (errorFromBackendRef.current) {
      setGlobalError(null);
      errorFromBackendRef.current = false;
    }
  }, []);

  const dismissError = useCallback(() => {
    setGlobalError(null);
    errorFromBackendRef.current = false;
  }, []);

  const closePalette = useCallback(() => {
    setPaletteOpen(false);
  }, []);

  const handleNavigate = useCallback((screen: ScreenId) => {
    userNavigatedRef.current = true;
    setReportsIncludePlans(false);
    setActiveScreen(screen);
  }, []);

  const handleInvalidateExportPreview = useCallback(() => {
    exportPreviewSeqRef.current += 1;
    setActiveExportPreview(null);
  }, []);

  const handleOpenPlansExport = useCallback(() => {
    userNavigatedRef.current = true;
    setReportsIncludePlans(true);
    exportPreviewSeqRef.current += 1;
    setActiveExportPreview(null);
    setActiveExportReceipt(null);
    setActiveScreen("reports");
  }, []);

  useEffect(() => {
    document.documentElement.dataset.reducedMotion = settings?.reduced_motion ? "true" : "false";
    document.documentElement.dataset.highContrast = settings?.high_contrast ? "true" : "false";
  }, [settings?.reduced_motion, settings?.high_contrast]);

  const refreshAll = useCallback(async (overrideSessionId?: string | null) => {
    try {
      const overview = await privacyGetOverview();
      const nextSessions = overview.stored_sessions;
      setStoredSessions(nextSessions);

      let effectiveSessionId =
        overrideSessionId !== undefined ? overrideSessionId : selectedSessionIdRef.current;
      if (effectiveSessionId && !nextSessions.some((s) => s.id === effectiveSessionId)) {
        effectiveSessionId = null;
        selectedSessionIdRef.current = null;
        setSelectedSessionId(null);
      }

      const [nextSnap, nextTray, nextApps, nextSummary, nextIntervals] = await Promise.all([
        sessionGetState(),
        trayGetStatus(),
        sessionListKnownSafeApps(),
        activityGetDashboardSummary(effectiveSessionId),
        activityListIntervals(effectiveSessionId),
      ]);
      setSnapshot(nextSnap);
      setTrayStatus(nextTray);
      setAvailableApps(nextApps);
      setSummary(nextSummary);
      setIntervals(nextIntervals);
      clearBackendFailure();
    } catch (err) {
      reportBackendFailure(err);
    }
  }, [clearBackendFailure, reportBackendFailure]);

  useEffect(() => {
    let active = true;
    Promise.all([
      sessionGetState(),
      trayGetStatus(),
      sessionListKnownSafeApps(),
      activityGetDashboardSummary(),
      activityListIntervals(),
      opportunitiesList(),
      shortcutsSearch(),
      plansList(),
      settingsGet(),
      privacyGetOverview(),
    ])
      .then(
        ([
          nextSnap,
          nextTray,
          nextApps,
          nextSummary,
          nextIntervals,
          nextOpps,
          nextShortcuts,
          nextPlans,
          nextSettings,
          nextOverview,
        ]) => {
          if (!active) return;
          setSnapshot(nextSnap);
          setTrayStatus(nextTray);
          setAvailableApps(nextApps);
          setSummary(nextSummary);
          setIntervals(nextIntervals);
          setOpportunities(nextOpps);
          setShortcuts(nextShortcuts);
          setPlans(nextPlans);
          setSettings(nextSettings);
          setStoredSessions(nextOverview.stored_sessions);
          setSelectedOpportunityId((prev) => prev ?? nextOpps[0]?.id ?? null);
          if (
            !userNavigatedRef.current &&
            (nextSnap.state !== "OFF" || nextSummary.total_ms > 0 || nextOpps.length > 0)
          ) {
            setActiveScreen("dashboard");
          }
          clearBackendFailure();
          return reportsGetWeeklyKpis(nextOpps.map((o) => o.id));
        },
      )
      .then((nextKpis) => {
        if (!active || !nextKpis) return;
        setKpis(nextKpis);
      })
      .catch((err: unknown) => {
        if (!active) return;
        reportBackendFailure(err);
      })
      .finally(() => {
        if (!active) return;
        setHydrating(false);
      });
    return () => {
      active = false;
    };
  }, [clearBackendFailure, reportBackendFailure]);

  // Atualiza contagem regressiva sincronizada com tray_get_status e session_get_state.
  // Também tenta recuperar automaticamente quando o backend estava indisponível.
  useEffect(() => {
    if (
      snapshot.state !== "ACTIVE_METADATA" &&
      snapshot.state !== "PAUSED" &&
      !backendUnavailable
    ) {
      return;
    }
    let active = true;
    const timer = window.setInterval(() => {
      void Promise.all([trayGetStatus(), sessionGetState()])
        .then(([nextTray, nextSnap]) => {
          if (!active) return;
          const wasUnavailable = backendUnavailable;
          setTrayStatus(nextTray);
          setSnapshot(nextSnap);
          clearBackendFailure();
          if (wasUnavailable || nextTray.state !== snapshot.state || nextSnap.state !== snapshot.state) {
            void refreshAll();
          }
        })
        .catch((err: unknown) => {
          if (!active) return;
          reportBackendFailure(err);
        });
    }, 1000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [backendUnavailable, clearBackendFailure, refreshAll, reportBackendFailure, snapshot.state]);

  // Atalho global Ctrl+K / Cmd+K para busca rápida.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPaletteOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const refreshInsights = useCallback(
    async (knownOppIds?: string[], overrideSessionId?: string | null) => {
      const targetSessionId =
        overrideSessionId !== undefined ? overrideSessionId : selectedSessionIdRef.current;
      try {
        const [nextOpps, nextShortcuts, nextPlans] = await Promise.all([
          opportunitiesList(targetSessionId),
          shortcutsSearch(),
          plansList(),
        ]);
        setOpportunities(nextOpps);
        setShortcuts(nextShortcuts);
        setPlans(nextPlans);
        setSelectedOpportunityId((prev) =>
          prev && nextOpps.some((o) => o.id === prev) ? prev : nextOpps[0]?.id ?? null,
        );
        const ids = knownOppIds ?? nextOpps.map((o) => o.id);
        const nextKpis = await reportsGetWeeklyKpis(ids);
        setKpis(nextKpis);
      } catch (err) {
        reportActionError(err);
      }
    },
    [reportActionError],
  );

  const handleSelectSession = useCallback(
    async (nextSessionId: string | null) => {
      const previousSessionId = selectedSessionIdRef.current;
      selectedSessionIdRef.current = nextSessionId;
      setSelectedSessionId(nextSessionId);
      setBusyAction(true);
      dismissError();
      try {
        const [nextSummary, nextIntervals, nextOpps] = await Promise.all([
          activityGetDashboardSummary(nextSessionId),
          activityListIntervals(nextSessionId),
          opportunitiesList(nextSessionId),
        ]);
        setSummary(nextSummary);
        setIntervals(nextIntervals);
        setOpportunities(nextOpps);
        setSelectedOpportunityId(nextOpps[0]?.id ?? null);
      } catch (err) {
        selectedSessionIdRef.current = previousSessionId;
        setSelectedSessionId(previousSessionId);
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, reportActionError],
  );

  const handleLoadDemo = useCallback(async () => {
    setBusyAction(true);
    dismissError();
    exportPreviewSeqRef.current += 1;
    setActiveExportPreview(null);
    try {
      const nextSummary = await activityLoadFixtureDemo();
      const demoSessionId = nextSummary.session_id;
      const overview = await privacyGetOverview();
      setStoredSessions(overview.stored_sessions);
      const isLatest = overview.stored_sessions[0]?.id === demoSessionId;
      const nextSelected = isLatest ? null : demoSessionId;
      selectedSessionIdRef.current = nextSelected;
      setSelectedSessionId(nextSelected);
      const nextIntervals = await activityListIntervals(nextSelected);
      setSummary(nextSummary);
      setIntervals(nextIntervals);
      await refreshInsights(undefined, nextSelected);
    } catch (err) {
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshInsights, reportActionError]);

  const handleReviewOpportunity = useCallback(
    async (
      opportunityId: string,
      verdict: FeedbackVerdict,
      safeNote?: string,
    ): Promise<boolean> => {
      setBusyAction(true);
      dismissError();
      try {
        const updated = await opportunityReview({ opportunityId, verdict, safeNote });
        setOpportunities((prev) => prev.map((o) => (o.id === updated.id ? updated : o)));
        const nextKpis = await reportsGetWeeklyKpis(
          opportunities.map((o) => o.id),
        );
        setKpis(nextKpis);
        return true;
      } catch (err) {
        reportActionError(err);
        return false;
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, opportunities, reportActionError],
  );

  const handleLoadTrials = useCallback(
    async (taskId: string, declaredWeeklyFrequency: number | null) => {
      try {
        const [recs, sum] = await trialsSummary(taskId, declaredWeeklyFrequency);
        setTrials(recs);
        setTrialSummary(sum);
      } catch (err) {
        reportActionError(err);
      }
    },
    [reportActionError],
  );

  const handleRecordTrial = useCallback(
    async (args: {
      taskId: string;
      opportunityId: string;
      baselineMs: number;
      alternativeMs: number;
      comparable: boolean;
      declaredWeeklyFrequency: number | null;
    }) => {
      setBusyAction(true);
      dismissError();
      try {
        const res = await trialsRecord(args);
        setTrials((prev) => [...prev, res.record]);
        setTrialSummary(res.summary);
        const nextKpis = await reportsGetWeeklyKpis(
          opportunities.map((o) => o.id),
        );
        setKpis(nextKpis);
      } catch (err) {
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, opportunities, reportActionError],
  );

  const handleSearchShortcuts = useCallback(
    (query: string, appFilter: string) => {
      void shortcutsSearch({ query, appFilter })
        .then((next) => setShortcuts(next))
        .catch((err: unknown) => reportActionError(err));
    },
    [reportActionError],
  );

  const handleMarkShortcutLearned = useCallback(
    async (shortcutId: string, learned: boolean) => {
      setBusyAction(true);
      dismissError();
      try {
        const updated = await shortcutsMarkLearned({ shortcutId, learned });
        setShortcuts((prev) =>
          prev.map((e) => (e.item.id === updated.item.id ? updated : e)),
        );
      } catch (err) {
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, reportActionError],
  );

  const handleDraftPlan = useCallback(
    async (args: {
      taskId: string;
      voluntaryDescription: string;
      safeTemplateId: string;
    }): Promise<boolean> => {
      setBusyAction(true);
      dismissError();
      try {
        const created = await plansDraft(args);
        setPlans((prev) => [created, ...prev]);
        return true;
      } catch (err) {
        reportActionError(err);
        return false;
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, reportActionError],
  );

  const handleDiscardPlan = useCallback(
    async (planId: string): Promise<boolean> => {
      setBusyAction(true);
      dismissError();
      try {
        await plansDiscard(planId);
        setPlans((prev) => prev.filter((p) => p.id !== planId));
        return true;
      } catch (err) {
        reportActionError(err);
        return false;
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, reportActionError],
  );

  const handleDataChanged = useCallback(async () => {
    exportPreviewSeqRef.current += 1;
    setActiveExportPreview(null);
    setActiveExportReceipt(null);
    setTrials([]);
    setTrialSummary(null);
    setSelectedOpportunityId(null);
    await refreshAll();
    try {
      const [nextOpps, nextPlans] = await Promise.all([
        opportunitiesList(selectedSessionIdRef.current),
        plansList(),
      ]);
      setOpportunities(nextOpps);
      setPlans(nextPlans);
      const nextKpis = await reportsGetWeeklyKpis(nextOpps.map((o) => o.id));
      setKpis(nextKpis);
    } catch (err) {
      reportActionError(err);
    }
  }, [refreshAll, reportActionError]);

  const handleGenerateExportPreview = useCallback(
    async (
      format: ExportFormat,
      destination: string,
      includePlans: boolean,
      sessionIds?: string[] | null,
    ) => {
      const requestSeq = ++exportPreviewSeqRef.current;
      inFlightExportPreviewSeqRef.current = requestSeq;
      setBusyAction(true);
      dismissError();
      setActiveExportPreview(null);
      setActiveExportReceipt(null);
      try {
        const nextPreview = await exportPreview({
          format,
          destination,
          includePlans,
          sessionIds: includePlans ? null : (sessionIds ?? null),
        });
        if (exportPreviewSeqRef.current !== requestSeq) {
          return;
        }
        setActiveExportPreview(nextPreview);
      } catch (err) {
        if (exportPreviewSeqRef.current !== requestSeq) {
          return;
        }
        reportActionError(err);
      } finally {
        if (inFlightExportPreviewSeqRef.current === requestSeq) {
          inFlightExportPreviewSeqRef.current = null;
          setBusyAction(false);
        }
      }
    },
    [dismissError, reportActionError],
  );

  const handleConfirmExport = useCallback(
    async (previewId: string) => {
      exportPreviewSeqRef.current += 1;
      setBusyAction(true);
      dismissError();
      try {
        const receipt = await exportConfirm({
          previewId,
          requestId: generateUuidV4(),
        });
        setActiveExportReceipt(receipt);
        setActiveExportPreview(null);
      } catch (err) {
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, reportActionError],
  );

  const handleRequestPreview = useCallback(
    async (appKeys: string[], durationMinutes: AllowedDurationMinutes) => {
      setBusyAction(true);
      dismissError();
      try {
        const nextPreview = await sessionRequest({
          requestId: generateUuidV4(),
          mode: "METADATA",
          appKeys,
          durationMinutes,
        });
        setPreview(nextPreview);
        await refreshAll();
      } catch (err) {
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, refreshAll, reportActionError],
  );

  const handleConfirmPreview = useCallback(
    async (previewId: string) => {
      setBusyAction(true);
      dismissError();
      try {
        const nextSnap = await sessionConfirm({
          requestId: generateUuidV4(),
          previewId,
        });
        setSnapshot(nextSnap);
        setPreview(null);
        await refreshAll();
        setActiveScreen("dashboard");
      } catch (err) {
        reportActionError(err);
      } finally {
        setBusyAction(false);
      }
    },
    [dismissError, refreshAll, reportActionError],
  );

  const handleCancelPreview = useCallback(async () => {
    setBusyAction(true);
    dismissError();
    try {
      await sessionStop({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id ?? "00000000-0000-0000-0000-000000000000",
        reason: "user_stopped",
      });
      setPreview(null);
      await refreshAll();
    } catch (err) {
      setPreview(null);
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshAll, reportActionError, snapshot.session_id]);

  const handlePause = useCallback(async () => {
    if (!snapshot.session_id) return;
    setBusyAction(true);
    dismissError();
    try {
      const nextSnap = await sessionPause({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id,
      });
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshAll, reportActionError, snapshot.session_id]);

  const handleResume = useCallback(async () => {
    if (!snapshot.session_id) return;
    setBusyAction(true);
    dismissError();
    try {
      const nextSnap = await sessionResume({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id,
      });
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshAll, reportActionError, snapshot.session_id]);

  const handleStop = useCallback(async () => {
    setBusyAction(true);
    dismissError();
    try {
      const nextSnap = await sessionStop({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id ?? "00000000-0000-0000-0000-000000000000",
        reason: "user_stopped",
      });
      setSnapshot(nextSnap);
      setPreview(null);
      await refreshAll();
    } catch (err) {
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshAll, reportActionError, snapshot.session_id]);

  const handleResetSafeOff = useCallback(async () => {
    setBusyAction(true);
    dismissError();
    try {
      const nextSnap = await sessionResetSafeOff();
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      reportActionError(err);
    } finally {
      setBusyAction(false);
    }
  }, [dismissError, refreshAll, reportActionError]);

  const onLoadDemo = useCallback(() => {
    void handleLoadDemo();
  }, [handleLoadDemo]);

  const onSelectSession = useCallback(
    (id: string | null) => {
      void handleSelectSession(id);
    },
    [handleSelectSession],
  );

  const onPause = useCallback(() => {
    void handlePause();
  }, [handlePause]);

  const onResume = useCallback(() => {
    void handleResume();
  }, [handleResume]);

  const onStop = useCallback(() => {
    void handleStop();
  }, [handleStop]);

  return (
    <>
      <AppShell
        activeScreen={activeScreen}
        snapshot={snapshot}
        trayStatus={trayStatus}
        hydrating={hydrating}
        backendUnavailable={backendUnavailable}
        globalError={globalError}
        isPreviewFallback={!isTauriRuntime()}
        busyAction={busyAction}
        onNavigate={handleNavigate}
        onOpenPalette={() => setPaletteOpen(true)}
        onDismissError={dismissError}
        onPause={() => void handlePause()}
        onResume={() => void handleResume()}
        onStop={() => void handleStop()}
        onResetSafeOff={() => void handleResetSafeOff()}
      >
        {activeScreen === "onboarding" && (
          <OnboardingPage
            sessionState={snapshot.state}
            backendUnavailable={backendUnavailable}
            onNavigate={handleNavigate}
          />
        )}
        {activeScreen === "dashboard" && (
          <DashboardPage
            snapshot={snapshot}
            trayStatus={trayStatus}
            backendUnavailable={backendUnavailable}
            summary={summary}
            intervals={intervals}
            storedSessions={storedSessions}
            selectedSessionId={selectedSessionId}
            busyAction={busyAction}
            onNavigate={handleNavigate}
            onLoadDemo={onLoadDemo}
            onSelectSession={onSelectSession}
            onPause={onPause}
            onResume={onResume}
            onStop={onStop}
          />
        )}
        {activeScreen === "session" && (
          <NewSessionPage
            snapshot={snapshot}
            backendUnavailable={backendUnavailable}
            availableApps={availableApps}
            preview={preview}
            busyAction={busyAction}
            onRequestPreview={(apps, dur) => void handleRequestPreview(apps, dur)}
            onConfirmPreview={(previewId) => void handleConfirmPreview(previewId)}
            onCancelPreview={() => void handleCancelPreview()}
            onResetSafeOff={() => void handleResetSafeOff()}
            onStopSession={onStop}
          />
        )}
        {activeScreen === "activity" && (
          <ActivityPage
            intervals={intervals}
            dataSource={summary.data_source}
            storedSessions={storedSessions}
            selectedSessionId={selectedSessionId}
            busyAction={busyAction}
            onLoadDemo={onLoadDemo}
            onSelectSession={onSelectSession}
          />
        )}
        {activeScreen === "opportunities" && (
          <OpportunitiesPage
            opportunities={opportunities}
            selectedOpportunityId={selectedOpportunityId}
            storedSessions={storedSessions}
            selectedSessionId={selectedSessionId}
            busyAction={busyAction}
            onSelectOpportunity={setSelectedOpportunityId}
            onOpenReview={(id) => {
              userNavigatedRef.current = true;
              setSelectedOpportunityId(id);
              setActiveScreen("review");
            }}
            onLoadDemo={() => void handleLoadDemo()}
            onSelectSession={onSelectSession}
            onNavigate={handleNavigate}
          />
        )}
        {activeScreen === "review" && (
          <OpportunityDetailPage
            opportunity={
              opportunities.find((o) => o.id === selectedOpportunityId) ??
              opportunities[0] ??
              null
            }
            trials={trials}
            trialSummary={trialSummary}
            busyAction={busyAction}
            onReview={handleReviewOpportunity}
            onRecordTrial={handleRecordTrial}
            onLoadTrials={handleLoadTrials}
            onNavigate={handleNavigate}
          />
        )}
        {activeScreen === "shortcuts" && (
          <ShortcutsPage
            shortcuts={shortcuts}
            busyAction={busyAction}
            onSearch={handleSearchShortcuts}
            onMarkLearned={handleMarkShortcutLearned}
          />
        )}
        {activeScreen === "automations" && (
          <AutomationsPage
            plans={plans}
            opportunities={opportunities}
            selectedOpportunityId={selectedOpportunityId}
            busyAction={busyAction}
            onDraftPlan={handleDraftPlan}
            onDiscardPlan={handleDiscardPlan}
            onExportPlans={handleOpenPlansExport}
          />
        )}
        {activeScreen === "reports" && (
          <ReportsPage
            key={reportsIncludePlans ? "plans" : "sessions"}
            kpis={kpis}
            storedSessions={storedSessions}
            selectedSessionId={selectedSessionId}
            exportPreview={activeExportPreview}
            exportReceipt={activeExportReceipt}
            defaultIncludePlans={reportsIncludePlans}
            busyAction={busyAction}
            onGeneratePreview={handleGenerateExportPreview}
            onInvalidatePreview={handleInvalidateExportPreview}
            onConfirmExport={handleConfirmExport}
            onLoadDemo={() => void handleLoadDemo()}
          />
        )}
        {activeScreen === "privacy" && (
          <PrivacyPage
            snapshot={snapshot}
            busyAction={busyAction}
            onRevokeSession={() => void handleStop()}
            onDataChanged={() => void handleDataChanged()}
          />
        )}
        {activeScreen === "settings" && (
          <SettingsPage
            initialSettings={settings}
            onSettingsChanged={setSettings}
          />
        )}
      </AppShell>

      <CommandPalette
        open={paletteOpen}
        sessionState={snapshot.state}
        onClose={closePalette}
        onNavigate={handleNavigate}
        onLoadDemo={() => void handleLoadDemo()}
        onPause={() => void handlePause()}
        onResume={() => void handleResume()}
        onStop={() => void handleStop()}
      />
    </>
  );
}