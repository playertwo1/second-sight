import type { ActivityState, IntervalDto } from "../ipc/types";

export const MAX_TIMELINE_BLOCKS = 120;

export interface TimelineBlock {
  id: string;
  start_ms: number;
  end_ms: number;
  duration_ms: number;
  state: ActivityState;
  app_label: string | null;
  count: number;
}

/**
 * Busca binária O(log n) sobre `intervals` ordenados monotonicamente por `start_ms`.
 * Lida com sessões vazias, intervalos de duração zero (`start_ms === end_ms`) e
 * o limite superior exato (`targetMs === bounds.max`).
 */
export function findIntervalAtTimestamp(
  intervals: readonly IntervalDto[],
  targetMs: number,
): IntervalDto | null {
  const len = intervals.length;
  if (len === 0) return null;

  let lo = 0;
  let hi = len - 1;

  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const item = intervals[mid];
    if (targetMs < item.start_ms) {
      hi = mid - 1;
    } else if (targetMs >= item.end_ms) {
      lo = mid + 1;
    } else {
      return item;
    }
  }

  if (lo >= len) return intervals[len - 1];
  if (hi < 0) return intervals[0];
  return intervals[hi] ?? intervals[len - 1];
}

/**
 * Agrupa intervalos adjacentes de mesmo estado dentro de buckets temporais estreitos
 * (até `maxBlocks`, padrão 120) quando `items.length > maxBlocks`.
 *
 * Nunca mescla lacunas `unobserved` com blocos `active` ou `idle`, preservando
 * fronteiras visuais exatas de redação de privacidade.
 */
export function coalesceTimelineBlocks(
  items: readonly IntervalDto[],
  minMs: number,
  maxMs: number,
  maxBlocks: number = MAX_TIMELINE_BLOCKS,
): TimelineBlock[] {
  if (items.length === 0) return [];
  if (items.length <= maxBlocks) {
    return items.map((item) => ({
      id: item.id,
      start_ms: item.start_ms,
      end_ms: item.end_ms,
      duration_ms: item.duration_ms,
      state: item.state,
      app_label: item.app_label,
      count: 1,
    }));
  }

  const safeMaxBlocks = Math.max(1, maxBlocks);
  const span = Math.max(1, maxMs - minMs);
  const bucketSize = span / safeMaxBlocks;

  const blocks: TimelineBlock[] = [];
  let lastBucket = -1;

  for (const item of items) {
    const rawBucket = Math.floor((item.start_ms - minMs) / bucketSize);
    const bucket = Math.max(0, Math.min(safeMaxBlocks - 1, rawBucket));
    const prev = blocks[blocks.length - 1];

    if (prev && lastBucket === bucket && prev.state === item.state) {
      prev.end_ms = Math.max(prev.end_ms, item.end_ms);
      prev.duration_ms += item.duration_ms;
      prev.count += 1;
      if (prev.app_label !== item.app_label) {
        prev.app_label = null;
      }
    } else {
      blocks.push({
        id: item.id,
        start_ms: item.start_ms,
        end_ms: item.end_ms,
        duration_ms: item.duration_ms,
        state: item.state,
        app_label: item.app_label,
        count: 1,
      });
      lastBucket = bucket;
    }
  }

  return blocks;
}
