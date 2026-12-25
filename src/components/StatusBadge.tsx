import { sessionStateMeta } from "./format";
import type { SessionState } from "../ipc/types";

interface StatusBadgeProps {
  state: SessionState;
  compact?: boolean;
  testId?: string;
}

export function StatusBadge({ state, compact = false, testId }: StatusBadgeProps) {
  const meta = sessionStateMeta(state);
  return (
    <span
      data-testid={testId}
      className="inline-flex items-center gap-2 rounded-full border px-2.5 py-1 text-xs font-medium"
      style={{
        backgroundColor: meta.bgColor,
        color: meta.textColor,
        borderColor: "var(--border-strong)",
      }}
    >
      <span
        aria-hidden="true"
        className="h-2 w-2 rounded-full"
        style={{ backgroundColor: meta.dotColor }}
      />
      <span>{compact ? meta.shortLabel : meta.label}</span>
    </span>
  );
}