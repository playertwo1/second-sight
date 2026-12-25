import { useCallback, useEffect, useState } from "react";
import { AppShell } from "./components/AppShell";
import { CommandPalette } from "./components/CommandPalette";
import { generateUuidV4, parseIpcError } from "./components/format";
import {
  activityGetDashboardSummary,
  activityListIntervals,
  activityLoadFixtureDemo,
  isTauriRuntime,
  sessionConfirm,
  sessionGetState,
  sessionListKnownSafeApps,
  sessionPause,
  sessionRequest,
  sessionResetSafeOff,
  sessionResume,
  sessionStop,
  trayGetStatus,
} from "./ipc/client";
import type {
  AllowedDurationMinutes,
  ConsentPreview,
  DashboardSummaryDto,
  IntervalDto,
  ScreenId,
  SessionSnapshot,
  TrayStatusDto,
} from "./ipc/types";
import { ActivityPage } from "./pages/ActivityPage";
import { DashboardPage } from "./pages/DashboardPage";
import { NewSessionPage } from "./pages/NewSessionPage";
import { OnboardingPage } from "./pages/OnboardingPage";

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

export default function App() {
  const [activeScreen, setActiveScreen] = useState<ScreenId>("onboarding");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [snapshot, setSnapshot] = useState<SessionSnapshot>(INITIAL_SNAPSHOT);
  const [trayStatus, setTrayStatus] = useState<TrayStatusDto>(INITIAL_TRAY);
  const [availableApps, setAvailableApps] = useState<string[]>([]);
  const [preview, setPreview] = useState<ConsentPreview | null>(null);
  const [summary, setSummary] = useState<DashboardSummaryDto>(INITIAL_SUMMARY);
  const [intervals, setIntervals] = useState<IntervalDto[]>([]);
  const [busyAction, setBusyAction] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const refreshAll = useCallback(async () => {
    try {
      const [nextSnap, nextTray, nextApps, nextSummary, nextIntervals] = await Promise.all([
        sessionGetState(),
        trayGetStatus(),
        sessionListKnownSafeApps(),
        activityGetDashboardSummary(),
        activityListIntervals(),
      ]);
      setSnapshot(nextSnap);
      setTrayStatus(nextTray);
      setAvailableApps(nextApps);
      setSummary(nextSummary);
      setIntervals(nextIntervals);
    } catch (err) {
      setErrorMessage(parseIpcError(err));
    }
  }, []);

  useEffect(() => {
    let active = true;
    Promise.all([
      sessionGetState(),
      trayGetStatus(),
      sessionListKnownSafeApps(),
      activityGetDashboardSummary(),
      activityListIntervals(),
    ])
      .then(([nextSnap, nextTray, nextApps, nextSummary, nextIntervals]) => {
        if (!active) return;
        setSnapshot(nextSnap);
        setTrayStatus(nextTray);
        setAvailableApps(nextApps);
        setSummary(nextSummary);
        setIntervals(nextIntervals);
      })
      .catch((err: unknown) => {
        if (!active) return;
        setErrorMessage(parseIpcError(err));
      });
    return () => {
      active = false;
    };
  }, []);

  // Atualiza contagem regressiva sincronizada com tray_get_status apenas em sessão ativa/pausada.
  useEffect(() => {
    if (snapshot.state !== "ACTIVE_METADATA" && snapshot.state !== "PAUSED") return;
    const timer = window.setInterval(() => {
      void trayGetStatus()
        .then((nextTray) => {
          setTrayStatus(nextTray);
          if (nextTray.state !== snapshot.state) {
            void refreshAll();
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => window.clearInterval(timer);
  }, [refreshAll, snapshot.state]);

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

  const handleLoadDemo = useCallback(async () => {
    setBusyAction(true);
    setErrorMessage(null);
    try {
      const [nextSummary, nextIntervals] = await Promise.all([
        activityLoadFixtureDemo(),
        activityListIntervals(),
      ]);
      setSummary(nextSummary);
      setIntervals(nextIntervals);
    } catch (err) {
      setErrorMessage(parseIpcError(err));
    } finally {
      setBusyAction(false);
    }
  }, []);

  const handleRequestPreview = useCallback(
    async (appKeys: string[], durationMinutes: AllowedDurationMinutes) => {
      setBusyAction(true);
      setErrorMessage(null);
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
        setErrorMessage(parseIpcError(err));
      } finally {
        setBusyAction(false);
      }
    },
    [refreshAll],
  );

  const handleConfirmPreview = useCallback(
    async (previewId: string) => {
      setBusyAction(true);
      setErrorMessage(null);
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
        setErrorMessage(parseIpcError(err));
      } finally {
        setBusyAction(false);
      }
    },
    [refreshAll],
  );

  const handleCancelPreview = useCallback(async () => {
    setBusyAction(true);
    setErrorMessage(null);
    try {
      await sessionStop({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id ?? "00000000-0000-0000-0000-000000000000",
        reason: "user_stopped",
      });
      setPreview(null);
      await refreshAll();
    } catch {
      setPreview(null);
    } finally {
      setBusyAction(false);
    }
  }, [refreshAll, snapshot.session_id]);

  const handlePause = useCallback(async () => {
    if (!snapshot.session_id) return;
    setBusyAction(true);
    setErrorMessage(null);
    try {
      const nextSnap = await sessionPause({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id,
      });
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      setErrorMessage(parseIpcError(err));
    } finally {
      setBusyAction(false);
    }
  }, [refreshAll, snapshot.session_id]);

  const handleResume = useCallback(async () => {
    if (!snapshot.session_id) return;
    setBusyAction(true);
    setErrorMessage(null);
    try {
      const nextSnap = await sessionResume({
        requestId: generateUuidV4(),
        sessionId: snapshot.session_id,
      });
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      setErrorMessage(parseIpcError(err));
    } finally {
      setBusyAction(false);
    }
  }, [refreshAll, snapshot.session_id]);

  const handleStop = useCallback(async () => {
    setBusyAction(true);
    setErrorMessage(null);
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
      setErrorMessage(parseIpcError(err));
    } finally {
      setBusyAction(false);
    }
  }, [refreshAll, snapshot.session_id]);

  const handleResetSafeOff = useCallback(async () => {
    setBusyAction(true);
    setErrorMessage(null);
    try {
      const nextSnap = await sessionResetSafeOff();
      setSnapshot(nextSnap);
      await refreshAll();
    } catch (err) {
      setErrorMessage(parseIpcError(err));
    } finally {
      setBusyAction(false);
    }
  }, [refreshAll]);

  return (
    <>
      <AppShell
        activeScreen={activeScreen}
        snapshot={snapshot}
        trayStatus={trayStatus}
        isPreviewFallback={!isTauriRuntime()}
        busyAction={busyAction}
        onNavigate={setActiveScreen}
        onOpenPalette={() => setPaletteOpen(true)}
        onPause={() => void handlePause()}
        onResume={() => void handleResume()}
        onStop={() => void handleStop()}
        onResetSafeOff={() => void handleResetSafeOff()}
      >
        {activeScreen === "onboarding" && (
          <OnboardingPage sessionState={snapshot.state} onNavigate={setActiveScreen} />
        )}
        {activeScreen === "dashboard" && (
          <DashboardPage
            snapshot={snapshot}
            trayStatus={trayStatus}
            summary={summary}
            intervals={intervals}
            busyAction={busyAction}
            onNavigate={setActiveScreen}
            onLoadDemo={() => void handleLoadDemo()}
            onPause={() => void handlePause()}
            onResume={() => void handleResume()}
            onStop={() => void handleStop()}
          />
        )}
        {activeScreen === "session" && (
          <NewSessionPage
            snapshot={snapshot}
            availableApps={availableApps}
            preview={preview}
            busyAction={busyAction}
            errorMessage={errorMessage}
            onRequestPreview={(apps, dur) => void handleRequestPreview(apps, dur)}
            onConfirmPreview={(previewId) => void handleConfirmPreview(previewId)}
            onCancelPreview={() => void handleCancelPreview()}
            onResetSafeOff={() => void handleResetSafeOff()}
            onStopSession={() => void handleStop()}
          />
        )}
        {activeScreen === "activity" && (
          <ActivityPage
            intervals={intervals}
            busyAction={busyAction}
            onLoadDemo={() => void handleLoadDemo()}
          />
        )}
      </AppShell>

      <CommandPalette
        open={paletteOpen}
        sessionState={snapshot.state}
        onClose={() => setPaletteOpen(false)}
        onNavigate={setActiveScreen}
        onLoadDemo={() => void handleLoadDemo()}
        onPause={() => void handlePause()}
        onResume={() => void handleResume()}
        onStop={() => void handleStop()}
      />
    </>
  );
}