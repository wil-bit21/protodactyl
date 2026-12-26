export function focusableIn(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>("input, select, button:not(:disabled), [tabindex]:not([tabindex='-1'])")];
}

export function trapTab(event: KeyboardEvent, root: HTMLElement | null): void {
  if (event.key !== "Tab" || !root) return;
  const items = focusableIn(root);
  if (!items.length) return;
  const first = items[0];
  const last = items[items.length - 1];
  const here = document.activeElement;
  if (event.shiftKey && (here === first || here === root)) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && here === last) {
    event.preventDefault();
    first.focus();
  }
}
