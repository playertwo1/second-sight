import { sessionStateMeta } from "./format";
import type { SessionState } from "../ipc/types";

interface StatusBadgeProps {
  state: SessionState;
  unknown?: boolean;
  loading?: boolean;
  compact?: boolean;
  testId?: string;
}

export function StatusBadge({
  state,
  unknown = false,
  loading = false,
  compact = false,
  testId,
}: StatusBadgeProps) {
  const meta = unknown
    ? {
        label: "Estado desconhecido — Backend indisponível",
        shortLabel: "Desconhecido",
        dotColor: "var(--danger)",
        bgColor: "var(--danger-soft)",
        textColor: "var(--danger)",
      }
    : loading
      ? {
          label: "Carregando estado local…",
          shortLabel: "Carregando…",
          dotColor: "var(--accent)",
          bgColor: "var(--accent-soft)",
          textColor: "var(--text-2)",
        }
      : sessionStateMeta(state);
  return (
    <span
      data-testid={testId}
      className="inline-flex items-center gap-2 rounded-full border px-2.5 py-1 text-xs font-medium"
      style={{
        backgroundColor: meta.bgColor,
        color: meta.textColor,
        borderColor: unknown ? "rgba(229, 107, 111, 0.4)" : "var(--border-strong)",
      }}
    >
      <span
        aria-hidden="true"
        className={loading && !unknown ? "h-2 w-2 animate-pulse rounded-full" : "h-2 w-2 rounded-full"}
        style={{ backgroundColor: meta.dotColor }}
      />
      <span>{compact ? meta.shortLabel : meta.label}</span>
    </span>
  );
}