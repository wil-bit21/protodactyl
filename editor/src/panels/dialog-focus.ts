import type { RefObject } from "preact";
import { useLayoutEffect } from "preact/hooks";

export function useHeldFocus(root: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    if (document.activeElement === null || document.activeElement === document.body) root.current?.focus();
  });
}
