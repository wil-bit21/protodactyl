import { typingTarget } from "../typing";
import type { ToolName } from "./tool-state";

export interface KeyActions {
  tool: (tool: ToolName) => void;
  toggleFrame: () => void;
  remove: () => void;
  duplicate: () => void;
  nudge: (dx: number, dy: number) => void;
  escape: () => boolean;
  hasSelection: () => boolean;
}

export const OVERLAY_SELECTOR = '[role="dialog"], [role="menu"], [aria-modal="true"], [data-popover]';

const BIG_NUDGE = 8;

const TOOL_KEYS: Record<string, ToolName> = {
  v: "select",
  f: "frame",
  r: "rect",
  o: "ellipse",
  t: "text",
  i: "instance",
};

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

function pageFocus(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return true;
  return target === document.body || target.closest(".canvas-viewport") !== null;
}

export function handleToolKey(event: KeyboardEvent, actions: KeyActions, root: ParentNode = document): boolean {
  if (event.defaultPrevented || (event.repeat && !(event.key in ARROWS))) return false;
  if (typingTarget(event.target)) return false;
  if (root.querySelector(OVERLAY_SELECTOR)) return false;
  if (event.altKey) return false;
  const key = event.key;
  if (key === "Escape") {
    if (!actions.escape()) return false;
    event.preventDefault();
    return true;
  }
  if (event.ctrlKey || event.metaKey) {
    if (event.shiftKey || key.toLowerCase() !== "d" || !pageFocus(event.target) || !actions.hasSelection()) return false;
    event.preventDefault();
    actions.duplicate();
    return true;
  }
  if (key === "F" && event.shiftKey) {
    event.preventDefault();
    actions.toggleFrame();
    return true;
  }
  const tool = TOOL_KEYS[key.toLowerCase()];
  if (tool && !event.shiftKey) {
    actions.tool(tool);
    return true;
  }
  if (!pageFocus(event.target) || !actions.hasSelection()) return false;
  if (key === "Delete" || key === "Backspace") {
    event.preventDefault();
    actions.remove();
    return true;
  }
  const arrow = ARROWS[key];
  if (arrow) {
    event.preventDefault();
    const step = event.shiftKey ? BIG_NUDGE : 1;
    actions.nudge(arrow[0] * step, arrow[1] * step);
    return true;
  }
  return false;
}
