import type { KeyboardEvent, MutableRefObject } from "react";

export interface RovingKeyDownOptions<T> {
  items: readonly T[];
  currentIndex: number;
  isDisabled?: (item: T, index: number) => boolean;
  orientation?: "horizontal" | "both";
  onSelect: (item: T, index: number) => void;
  itemRefs: MutableRefObject<Array<HTMLButtonElement | null>>;
}

/**
 * Navegação por teclado com roving tabIndex para WAI-ARIA `tablist` e `radiogroup`.
 * Suporta ArrowLeft/ArrowRight (e ArrowUp/ArrowDown quando `orientation === "both"`),
 * Home e End, pulando itens desabilitados.
 */
export function handleRovingKeyDown<T>(
  event: KeyboardEvent<HTMLElement>,
  {
    items,
    currentIndex,
    isDisabled,
    orientation = "horizontal",
    onSelect,
    itemRefs,
  }: RovingKeyDownOptions<T>,
): void {
  const count = items.length;
  if (count === 0) return;

  const isNext =
    event.key === "ArrowRight" || (orientation === "both" && event.key === "ArrowDown");
  const isPrev =
    event.key === "ArrowLeft" || (orientation === "both" && event.key === "ArrowUp");
  const isHome = event.key === "Home";
  const isEnd = event.key === "End";

  if (!isNext && !isPrev && !isHome && !isEnd) return;

  const checkDisabled = (idx: number) => (isDisabled ? isDisabled(items[idx], idx) : false);

  let nextIdx = -1;
  if (isHome) {
    for (let i = 0; i < count; i += 1) {
      if (!checkDisabled(i)) {
        nextIdx = i;
        break;
      }
    }
  } else if (isEnd) {
    for (let i = count - 1; i >= 0; i -= 1) {
      if (!checkDisabled(i)) {
        nextIdx = i;
        break;
      }
    }
  } else {
    const step = isNext ? 1 : -1;
    for (let offset = 1; offset <= count; offset += 1) {
      const candidate = (currentIndex + step * offset + count) % count;
      if (!checkDisabled(candidate)) {
        nextIdx = candidate;
        break;
      }
    }
  }

  if (nextIdx === -1) return;

  event.preventDefault();
  onSelect(items[nextIdx], nextIdx);
  itemRefs.current[nextIdx]?.focus();
}
