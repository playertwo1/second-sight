import { useCallback, useEffect, useRef, useState } from "react";
import { formatSessionStateLabel, parseIpcError } from "../components/format";
import { handleRovingKeyDown } from "../components/rovingFocus";
import { useModalFocusTrap } from "../components/useModalFocusTrap";
import {
  privacyBackupLocal,
  privacyDeleteData,
  privacyGetOverview,
  privacyRestoreLocal,
  privacySetRetention,
} from "../ipc/client";
import {
  fallbackDocumentsFilePath,
  isNativeFileDialogAvailable,
  pickOpenFile,
  pickSaveFile,
  resolveDefaultDocumentsFile,
} from "../ipc/fileDialog";
import type {
  DeleteScopeDto,
  PrivacyOverviewDto,
  RetentionPolicy,
  SessionSnapshot,
  StoredSessionSummaryDto,
} from "../ipc/types";

interface PrivacyPageProps {
  snapshot: SessionSnapshot;
  busyAction: boolean;
  onRevokeSession: () => void;
  onDataChanged: () => void;
}

const RETENTION_OPTIONS: Array<{ value: RetentionPolicy; label: string; hint: string }> = [
  { value: "end_of_session", label: "Ao encerrar", hint: "Remove intervalos ao fechar sessão" },
  { value: "days1", label: "1 dia", hint: "Retenção curta de 24 horas" },
  { value: "days7", label: "7 dias", hint: "Intervalos e agregados por 7 dias" },
  {
    value: "days30",
    label: "30 dias",
    hint: "Padrão recomendado — intervalos brutos expiram em 7 dias",
  },
];

const BACKUP_DEFAULT_FILENAME = "second_sight_backup.db";
const BACKUP_FILE_FILTERS = [{ name: "Backup SQLite", extensions: ["db", "sqlite", "bak"] }];

type DeleteMode = "session" | "older_than_days" | "all_data";

const DELETE_SCOPE_OPTIONS: Array<{ id: DeleteMode; label: string }> = [
  { id: "session", label: "Por sessão" },
  { id: "older_than_days", label: "Mais antigos que X dias" },
  { id: "all_data", label: "Apagar tudo" },
];

function formatStoredSessionLabel(session: StoredSessionSummaryDto): string {
  const parsed = new Date(session.started_at);
  const dateLabel = Number.isNaN(parsed.getTime())
    ? session.started_at
    : parsed.toLocaleString("pt-BR");
  return `${dateLabel} · ${formatSessionStateLabel(session.state)} · ${session.id.slice(0, 8)}`;
}

export function PrivacyPage({
  snapshot,
  busyAction,
  onRevokeSession,
  onDataChanged,
}: PrivacyPageProps) {
  const [overview, setOverview] = useState<PrivacyOverviewDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [localBusy, setLocalBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const [backupPath, setBackupPath] = useState(() =>
    fallbackDocumentsFilePath(BACKUP_DEFAULT_FILENAME),
  );
  const userEditedBackupPathRef = useRef(false);

  // Modal de exclusão em cascata (AC17).
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteMode, setDeleteMode] = useState<DeleteMode>("all_data");
  const [deleteDays, setDeleteDays] = useState(7);
  const [selectedSessionId, setSelectedSessionId] = useState("");

  // Modal de confirmação explícita para restauração de backup local (P2).
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [restoreConfirmed, setRestoreConfirmed] = useState(false);

  const retentionRadioRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const deleteScopeRadioRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const restoreModalRef = useRef<HTMLDivElement>(null);
  const deleteModalRef = useRef<HTMLDivElement>(null);

  const loadOverview = useCallback(async () => {
    try {
      const next = await privacyGetOverview();
      setOverview(next);
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let active = true;
    privacyGetOverview()
      .then((next) => {
        if (!active) return;
        setOverview(next);
      })
      .catch((err: unknown) => {
        if (!active) return;
        setFeedback({ kind: "error", text: parseIpcError(err) });
      })
      .finally(() => {
        if (!active) return;
        setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    void resolveDefaultDocumentsFile(BACKUP_DEFAULT_FILENAME).then((resolved) => {
      if (!active || userEditedBackupPathRef.current) return;
      setBackupPath(resolved);
    });
    return () => {
      active = false;
    };
  }, []);

  const handlePickBackupSavePath = async () => {
    if (!isNativeFileDialogAvailable()) {
      setFeedback({
        kind: "ok",
        text: "Seletor nativo disponível no aplicativo desktop Tauri; no modo preview, edite o caminho diretamente.",
      });
      return;
    }
    try {
      const selected = await pickSaveFile({
        title: "Escolher arquivo de backup local",
        defaultPath: backupPath.trim() || undefined,
        filters: BACKUP_FILE_FILTERS,
      });
      if (selected) {
        userEditedBackupPathRef.current = true;
        setBackupPath(selected);
      }
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    }
  };

  const handlePickRestoreOpenPath = async () => {
    if (!isNativeFileDialogAvailable()) {
      setFeedback({
        kind: "ok",
        text: "Seletor nativo disponível no aplicativo desktop Tauri; no modo preview, edite o caminho diretamente.",
      });
      return;
    }
    try {
      const selected = await pickOpenFile({
        title: "Selecionar arquivo de backup para restaurar",
        defaultPath: backupPath.trim() || undefined,
        filters: BACKUP_FILE_FILTERS,
      });
      if (selected) {
        userEditedBackupPathRef.current = true;
        setBackupPath(selected);
      }
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    }
  };

  const canRevoke =
    snapshot.state === "ACTIVE_METADATA" ||
    snapshot.state === "PAUSED" ||
    snapshot.state === "CONSENT_PENDING";

  const handleRetentionChange = async (policy: RetentionPolicy) => {
    setLocalBusy(true);
    setFeedback(null);
    try {
      const report = await privacySetRetention(policy);
      setFeedback({
        kind: "ok",
        text: `Retenção atualizada. Limpeza concluída (${report.deleted_intervals} intervalos, ${report.deleted_aggregates} agregados removidos).`,
      });
      await loadOverview();
      onDataChanged();
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setLocalBusy(false);
    }
  };

  const handleBackup = async () => {
    setLocalBusy(true);
    setFeedback(null);
    try {
      const res = await privacyBackupLocal(backupPath);
      setFeedback({ kind: "ok", text: res.message });
      await loadOverview();
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setLocalBusy(false);
    }
  };

  const handleRestore = async () => {
    if (!restoreConfirmed) return;
    setLocalBusy(true);
    setFeedback(null);
    try {
      const res = await privacyRestoreLocal(backupPath);
      setRestoreOpen(false);
      setRestoreConfirmed(false);
      setFeedback({ kind: "ok", text: res.message });
      await loadOverview();
      onDataChanged();
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setLocalBusy(false);
    }
  };

  const storedSessions = overview?.stored_sessions ?? [];
  const effectiveSessionId = storedSessions.some((s) => s.id === selectedSessionId)
    ? selectedSessionId
    : (storedSessions[0]?.id ?? "");

  const handleConfirmDelete = async () => {
    setLocalBusy(true);
    setFeedback(null);
    let scope: DeleteScopeDto;
    if (deleteMode === "session") {
      if (!effectiveSessionId) {
        setFeedback({ kind: "error", text: "Nenhuma sessão armazenada no banco local." });
        setLocalBusy(false);
        return;
      }
      scope = {
        kind: "session",
        session_id: effectiveSessionId,
      };
    } else if (deleteMode === "older_than_days") {
      scope = { kind: "older_than_days", days: deleteDays };
    } else {
      scope = { kind: "all_data" };
    }

    try {
      const res = await privacyDeleteData(scope, true);
      setDeleteOpen(false);
      setSelectedSessionId("");
      setFeedback({
        kind: "ok",
        text: `Exclusão concluída (${res.report.deleted_sessions} sessões, ${res.report.deleted_intervals} intervalos, ${res.report.deleted_aggregates} agregados). ${res.notice}`,
      });
      await loadOverview();
      onDataChanged();
    } catch (err) {
      setFeedback({ kind: "error", text: parseIpcError(err) });
    } finally {
      setLocalBusy(false);
    }
  };

  const busy = busyAction || localBusy;

  useModalFocusTrap({
    open: restoreOpen,
    containerRef: restoreModalRef,
    onClose: () => {
      setRestoreOpen(false);
      setRestoreConfirmed(false);
    },
    closeDisabled: busy,
  });

  useModalFocusTrap({
    open: deleteOpen,
    containerRef: deleteModalRef,
    onClose: () => setDeleteOpen(false),
    closeDisabled: busy,
  });

  return (
    <div className="space-y-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p
            className="font-mono-tabular text-[11px] uppercase tracking-widest"
            style={{ color: "var(--text-3)" }}
          >
            Privacidade e ciclo de dados
          </p>
          <h1 className="font-display mt-1 text-2xl font-semibold" style={{ color: "var(--text-1)" }}>
            Controle total sobre seus metadados
          </h1>
          <p className="mt-1.5 max-w-2xl text-sm" style={{ color: "var(--text-2)" }}>
            Gerencie retenção, backup local opt-in, revogação imediata e exclusão em cascata com
            aviso explícito sobre SQLite WAL e mídia SSD.
          </p>
        </div>

        {canRevoke && (
          <button
            type="button"
            disabled={busy}
            onClick={onRevokeSession}
            className="btn-danger-outline rounded-lg px-4 py-2 text-xs font-semibold"
          >
            Revogar sessão ativa
          </button>
        )}
      </header>

      {/* Faixa de garantia explícita (AC17) */}
      <section
        aria-label="Garantia de privacidade zero mídia e zero rede"
        data-testid="privacy-guarantee-strip"
        className="mica-panel flex flex-wrap items-center justify-between gap-3 rounded-2xl px-5 py-3.5"
        style={{ borderColor: "rgba(56, 201, 133, 0.28)", backgroundColor: "var(--ok-soft)" }}
      >
        <div className="flex items-center gap-2.5">
          <span
            aria-hidden="true"
            className="h-2.5 w-2.5 rounded-full"
            style={{ backgroundColor: "var(--ok)" }}
          />
          <span className="font-mono-tabular text-xs font-semibold" style={{ color: "var(--ok)" }}>
            {overview?.visual_bytes ?? 0} bytes visuais / {overview?.captured_frames ?? 0} frames /{" "}
            {overview?.network_requests ?? 0} rede
          </span>
        </div>
        <span className="text-[11.5px]" style={{ color: "var(--text-2)" }}>
          Armazenamento 100% local · Zero telemetria · ACL restrita ao usuário
        </span>
      </section>

      {feedback && (
        <div
          role={feedback.kind === "error" ? "alert" : "status"}
          className="rounded-xl px-4 py-3 text-xs"
          style={{
            backgroundColor: feedback.kind === "error" ? "var(--danger-soft)" : "var(--ok-soft)",
            border: `1px solid ${
              feedback.kind === "error" ? "rgba(229, 107, 111, 0.4)" : "rgba(56, 201, 133, 0.35)"
            }`,
            color: feedback.kind === "error" ? "var(--danger)" : "var(--ok)",
          }}
        >
          {feedback.text}
        </div>
      )}

      {/* Contagem local */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        {[
          { label: "Sessões", value: overview?.sessions_count ?? 0 },
          { label: "Intervalos", value: overview?.intervals_count ?? 0 },
          { label: "Agregados", value: overview?.aggregates_count ?? 0 },
          { label: "Oportunidades", value: overview?.opportunities_count ?? 0 },
        ].map((item) => (
          <div key={item.label} className="mica-panel rounded-xl p-4">
            <p className="text-[11px] uppercase tracking-wider" style={{ color: "var(--text-3)" }}>
              {item.label}
            </p>
            <p
              className="font-mono-tabular mt-1 text-xl font-semibold"
              style={{ color: "var(--text-1)" }}
            >
              {loading ? "—" : item.value}
            </p>
          </div>
        ))}
      </div>

      {/* Controle segmentado de retenção */}
      <section className="mica-panel rounded-2xl p-5" aria-label="Política de retenção">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Retenção automática
            </h2>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
              Intervalos mínimos nunca excedem 7 dias.
            </p>
          </div>
        </div>

        <div
          role="radiogroup"
          aria-label="Selecionar período de retenção"
          className="mt-4 grid gap-2 sm:grid-cols-4"
        >
          {RETENTION_OPTIONS.map((opt, idx) => {
            const active = (overview?.retention_policy ?? "days30") === opt.value;
            return (
              <button
                key={opt.value}
                ref={(el) => {
                  retentionRadioRefs.current[idx] = el;
                }}
                type="button"
                role="radio"
                aria-checked={active}
                tabIndex={active ? 0 : -1}
                disabled={busy}
                onClick={() => void handleRetentionChange(opt.value)}
                onKeyDown={(e) =>
                  handleRovingKeyDown(e, {
                    items: RETENTION_OPTIONS,
                    currentIndex: idx,
                    orientation: "both",
                    isDisabled: () => busy,
                    onSelect: (nextOpt) => void handleRetentionChange(nextOpt.value),
                    itemRefs: retentionRadioRefs,
                  })
                }
                className="rounded-xl px-3.5 py-3 text-left transition-colors"
                style={{
                  backgroundColor: active ? "var(--accent-soft)" : "var(--bg-surface-2)",
                  border: active
                    ? "1px solid var(--accent)"
                    : "1px solid var(--border-control)",
                  color: active ? "var(--text-1)" : "var(--text-2)",
                }}
              >
                <p className="text-xs font-semibold">{opt.label}</p>
                <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-3)" }}>
                  {opt.hint}
                </p>
              </button>
            );
          })}
        </div>
      </section>

      <div className="grid gap-5 lg:grid-cols-12">
        {/* Backup / Restauração local opt-in (AC18) */}
        <section className="mica-panel rounded-2xl p-5 lg:col-span-7" aria-label="Backup local">
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
            Backup e restauração local (opt-in)
          </h2>
          <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
            Aceita apenas caminhos locais absolutos com extensão <code>.db</code>,{" "}
            <code>.sqlite</code> ou <code>.bak</code>. Caminhos de rede (UNC), ADS e <code>..</code>{" "}
            são recusados.
          </p>

          <div className="mt-4">
            <label
              htmlFor="backup-path-input"
              className="block text-xs font-medium"
              style={{ color: "var(--text-2)" }}
            >
              Caminho local do arquivo
            </label>
            <div className="mt-1.5 flex flex-wrap items-center gap-2 sm:flex-nowrap">
              <input
                id="backup-path-input"
                type="text"
                value={backupPath}
                onChange={(e) => {
                  userEditedBackupPathRef.current = true;
                  setBackupPath(e.target.value);
                }}
                data-testid="backup-path-input"
                className="font-mono-tabular min-w-0 flex-1 rounded-lg px-3 py-2 text-xs"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-control)",
                  color: "var(--text-1)",
                }}
              />
              <button
                type="button"
                disabled={busy}
                onClick={() => void handlePickBackupSavePath()}
                data-testid="backup-pick-file-btn"
                className="btn-secondary shrink-0 rounded-lg px-3 py-2 text-xs"
              >
                Escolher arquivo…
              </button>
            </div>
          </div>

          <div className="mt-4 flex flex-wrap gap-2.5">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleBackup()}
              className="btn-primary rounded-lg px-4 py-2 text-xs"
            >
              Criar backup verificado
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setRestoreConfirmed(false);
                setRestoreOpen(true);
              }}
              className="btn-secondary rounded-lg px-4 py-2 text-xs"
            >
              Restaurar backup local
            </button>
          </div>
        </section>

        {/* Exclusão em cascata (AC17) */}
        <section
          className="mica-panel flex flex-col justify-between rounded-2xl p-5 lg:col-span-5"
          aria-label="Exclusão de dados"
        >
          <div>
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
              Exclusão em cascata
            </h2>
            <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
              Remove sessões, intervalos, agregados e oportunidades vinculadas do banco local.
            </p>
          </div>

          <button
            type="button"
            disabled={busy}
            onClick={() => setDeleteOpen(true)}
            className="btn-danger-outline mt-5 w-full rounded-lg px-4 py-2.5 text-xs font-semibold"
          >
            Excluir dados locais…
          </button>
        </section>
      </div>

      {/* Trilha redigida privacy_audit */}
      <section className="mica-panel rounded-2xl p-5" aria-label="Trilha de auditoria de privacidade">
        <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-1)" }}>
          Auditoria redigida (registro local)
        </h2>
        <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
          Apenas tokens operacionais e versão da política — zero nomes de aplicativos ou caminhos.
        </p>

        {!overview || overview.privacy_audit.length === 0 ? (
          <p className="mt-4 text-xs" style={{ color: "var(--text-3)" }}>
            Nenhuma operação registrada ainda.
          </p>
        ) : (
          <div className="mt-3 overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead>
                <tr style={{ borderBottom: "1px solid var(--border)", color: "var(--text-3)" }}>
                  <th scope="col" className="py-2 pr-4 font-medium">Ação</th>
                  <th scope="col" className="py-2 pr-4 font-medium">Resultado</th>
                  <th scope="col" className="py-2 pr-4 font-medium">Política</th>
                  <th scope="col" className="py-2 font-medium">Horário (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {overview.privacy_audit.map((entry) => (
                  <tr
                    key={entry.id}
                    style={{ borderBottom: "1px solid var(--border)", color: "var(--text-2)" }}
                  >
                    <td className="font-mono-tabular py-2 pr-4" style={{ color: "var(--text-1)" }}>
                      {entry.action}
                    </td>
                    <td className="font-mono-tabular py-2 pr-4" style={{ color: "var(--ok)" }}>
                      {entry.result}
                    </td>
                    <td className="font-mono-tabular py-2 pr-4">{entry.policy_version}</td>
                    <td className="font-mono-tabular py-2">{entry.timestamp}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Modal de confirmação explícita para restauração de backup local */}
      {restoreOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Confirmar restauração de backup local"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 px-4"
          onClick={(event) => {
            if (event.target === event.currentTarget && !busy) {
              setRestoreOpen(false);
              setRestoreConfirmed(false);
            }
          }}
        >
          <div
            ref={restoreModalRef}
            tabIndex={-1}
            className="mica-elevated w-full max-w-lg rounded-2xl p-6"
          >
            <h3 className="font-display text-lg font-semibold" style={{ color: "var(--text-1)" }}>
              Confirmar restauração de backup local
            </h3>
            <p className="mt-2 text-xs leading-relaxed" style={{ color: "var(--text-2)" }}>
              O arquivo abaixo será validado localmente antes de substituir os dados atuais:
            </p>
            <div className="mt-2 flex flex-wrap items-center gap-2 sm:flex-nowrap">
              <p
                data-testid="restore-selected-path"
                className="font-mono-tabular min-w-0 flex-1 break-all rounded-lg px-3 py-2 text-[11.5px]"
                style={{
                  backgroundColor: "var(--bg-root)",
                  border: "1px solid var(--border-strong)",
                  color: "var(--text-1)",
                }}
              >
                {backupPath}
              </p>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handlePickRestoreOpenPath()}
                data-testid="restore-pick-file-btn"
                className="btn-secondary shrink-0 rounded-lg px-3 py-2 text-xs"
              >
                Escolher arquivo…
              </button>
            </div>

            <label
              className="mt-4 flex cursor-pointer items-start gap-2.5 text-xs"
              style={{ color: "var(--text-2)" }}
            >
              <input
                type="checkbox"
                checked={restoreConfirmed}
                onChange={(e) => setRestoreConfirmed(e.target.checked)}
                className="mt-0.5"
              />
              <span>
                Confirmo que desejo substituir os dados locais atuais por este backup verificado.
              </span>
            </label>

            <div className="mt-5 flex justify-end gap-2.5">
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setRestoreOpen(false);
                  setRestoreConfirmed(false);
                }}
                className="btn-secondary rounded-lg px-4 py-2 text-xs"
              >
                Cancelar
              </button>
              <button
                type="button"
                disabled={busy || !restoreConfirmed}
                onClick={() => void handleRestore()}
                className="btn-danger-outline rounded-lg px-4 py-2 text-xs font-semibold"
              >
                Confirmar restauração
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Modal de confirmação de exclusão exibindo obrigatoriamente DELETION_LIMITATIONS_NOTICE */}
      {deleteOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Confirmar exclusão em cascata"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 px-4"
          onClick={(event) => {
            if (event.target === event.currentTarget && !busy) {
              setDeleteOpen(false);
            }
          }}
        >
          <div
            ref={deleteModalRef}
            tabIndex={-1}
            className="mica-elevated w-full max-w-lg rounded-2xl p-6"
          >
            <h3 className="font-display text-lg font-semibold" style={{ color: "var(--text-1)" }}>
              Confirmar exclusão de dados locais
            </h3>

            <div className="mt-4 space-y-2">
              <p
                id="privacy-delete-scope-label"
                className="text-xs font-medium"
                style={{ color: "var(--text-2)" }}
              >
                Escolha o escopo:
              </p>
              <div
                role="radiogroup"
                aria-labelledby="privacy-delete-scope-label"
                className="grid grid-cols-1 gap-2 sm:grid-cols-3"
              >
                {DELETE_SCOPE_OPTIONS.map((item, idx) => {
                  const selected = deleteMode === item.id;
                  return (
                    <button
                      key={item.id}
                      ref={(el) => {
                        deleteScopeRadioRefs.current[idx] = el;
                      }}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={selected ? 0 : -1}
                      onClick={() => setDeleteMode(item.id)}
                      onKeyDown={(e) =>
                        handleRovingKeyDown(e, {
                          items: DELETE_SCOPE_OPTIONS,
                          currentIndex: idx,
                          orientation: "both",
                          onSelect: (nextItem) => setDeleteMode(nextItem.id),
                          itemRefs: deleteScopeRadioRefs,
                        })
                      }
                      className="rounded-lg px-2.5 py-2 text-xs font-medium"
                      style={{
                        backgroundColor: selected ? "var(--danger-soft)" : "var(--bg-root)",
                        border: selected
                          ? "1px solid var(--danger)"
                          : "1px solid var(--border-control)",
                        color: selected ? "var(--danger)" : "var(--text-2)",
                      }}
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>

              {deleteMode === "session" && (
                <div className="mt-2">
                  {storedSessions.length === 0 ? (
                    <p
                      className="rounded-lg px-3 py-2 text-xs"
                      style={{
                        backgroundColor: "var(--bg-root)",
                        border: "1px solid var(--border)",
                        color: "var(--text-3)",
                      }}
                    >
                      Nenhuma sessão armazenada no banco local.
                    </p>
                  ) : (
                    <label className="block text-xs" style={{ color: "var(--text-2)" }}>
                      Sessão armazenada
                      <select
                        aria-label="Sessão armazenada para excluir"
                        value={effectiveSessionId}
                        onChange={(e) => setSelectedSessionId(e.target.value)}
                        className="font-mono-tabular mt-1 w-full rounded-lg px-2.5 py-2 text-xs"
                        style={{
                          backgroundColor: "var(--bg-root)",
                          border: "1px solid var(--border-control)",
                          color: "var(--text-1)",
                        }}
                      >
                        {storedSessions.map((session) => (
                          <option key={session.id} value={session.id}>
                            {formatStoredSessionLabel(session)}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                </div>
              )}

              {deleteMode === "older_than_days" && (
                <label className="mt-2 block text-xs" style={{ color: "var(--text-2)" }}>
                  Remover registros com mais de (dias)
                  <input
                    type="number"
                    min={1}
                    max={3650}
                    value={deleteDays}
                    onChange={(e) => setDeleteDays(Math.max(1, Number(e.target.value) || 1))}
                    className="font-mono-tabular mt-1 w-28 rounded-lg px-2.5 py-1.5 text-xs"
                    style={{
                      backgroundColor: "var(--bg-root)",
                      border: "1px solid var(--border-control)",
                      color: "var(--text-1)",
                    }}
                  />
                </label>
              )}
            </div>

            <div
              className="mt-4 rounded-xl p-3.5 text-xs leading-relaxed"
              data-testid="deletion-limitations-notice"
              style={{
                backgroundColor: "var(--warn-soft)",
                border: "1px solid rgba(229, 169, 59, 0.35)",
                color: "var(--warn)",
              }}
            >
              <p className="font-semibold">Aviso sobre WAL, backups externos e SSD</p>
              <p className="mt-1">
                {overview?.deletion_limitations_notice ??
                  "A exclusão transacional com secure_delete, wal_checkpoint(TRUNCATE) e VACUUM remove resíduos lógicos do banco SQLite/WAL, mas não garante irrecuperabilidade forense em mídia SSD nem altera backups externos antigos."}
              </p>
            </div>

            <div className="mt-5 flex justify-end gap-2.5">
              <button
                type="button"
                disabled={busy}
                onClick={() => setDeleteOpen(false)}
                className="btn-secondary rounded-lg px-4 py-2 text-xs"
              >
                Cancelar
              </button>
              <button
                type="button"
                disabled={busy || (deleteMode === "session" && !effectiveSessionId)}
                onClick={() => void handleConfirmDelete()}
                className="btn-danger-outline rounded-lg px-4 py-2 text-xs font-semibold"
              >
                Confirmar exclusão
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
