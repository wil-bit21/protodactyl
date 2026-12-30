export type Trigger = "tap" | "long-press" | "swipe-left" | "swipe-right" | "after-delay";
export type Action = "navigate" | "back" | "overlay" | "close-overlay" | "open-url" | "set-state";
export type OverlayPosition = "center" | "top" | "bottom";

export type TransitionType =
  | "instant"
  | "push"
  | "slide"
  | "dissolve"
  | "modal"
  | "zoom"
  | "shared-axis"
  | "fade-through"
  | "expand"
  | "smart";
export type Direction = "left" | "right" | "up" | "down";
export type EasingName = "linear" | "ease-in" | "ease-out" | "ease-in-out" | "standard" | "emphasized" | "spring" | "bounce";
export type Easing = EasingName | [number, number, number, number];

export interface Transition {
  type: TransitionType;
  duration: number;
  easing?: Easing;
  direction?: Direction;
}

export const TRANSITIONS: TransitionType[] = [
  "push",
  "slide",
  "modal",
  "dissolve",
  "smart",
  "expand",
  "zoom",
  "shared-axis",
  "fade-through",
  "instant",
];
export const DIRECTIONS: Direction[] = ["left", "right", "up", "down"];
export const EASINGS: EasingName[] = ["standard", "emphasized", "ease-out", "ease-in", "ease-in-out", "linear", "spring", "bounce"];

export interface FlowLink {
  from: string;
  on: Trigger;
  action: Action;
  to?: string;
  position?: OverlayPosition;
  url?: string;
  state?: string;
  delay?: number;
  transition?: Transition;
}

export interface FlowsDoc {
  start: string | null;
  links: FlowLink[];
}

export interface OverlayEntry {
  screen: string;
  position: OverlayPosition;
}

export interface PreviewState {
  history: string[];
  states: Record<string, string | null>;
  past?: Record<string, string | null>[];
  overlays: OverlayEntry[];
  toast: string | null;
  message: string | null;
}

const TRIGGERS: Trigger[] = ["tap", "long-press", "swipe-left", "swipe-right", "after-delay"];
const ACTIONS: Action[] = ["navigate", "back", "overlay", "close-overlay", "open-url", "set-state"];
const POSITIONS: OverlayPosition[] = ["center", "top", "bottom"];

function text(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

export function parseTransition(raw: unknown): Transition | undefined {
  if (typeof raw !== "object" || raw === null) return undefined;
  const item = raw as Record<string, unknown>;
  if (!TRANSITIONS.includes(item.type as TransitionType) || typeof item.duration !== "number") return undefined;
  const curve = Array.isArray(item.easing) && item.easing.length === 4 && item.easing.every((value) => typeof value === "number");
  return {
    type: item.type as TransitionType,
    duration: item.duration,
    ...(curve || EASINGS.includes(item.easing as EasingName) ? { easing: item.easing as Easing } : {}),
    ...(DIRECTIONS.includes(item.direction as Direction) ? { direction: item.direction as Direction } : {}),
  };
}

export function parseFlows(raw: unknown): FlowsDoc {
  const doc = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const links: FlowLink[] = [];
  const entries = Array.isArray(doc.links) ? doc.links : [];
  for (const entry of entries) {
    if (typeof entry !== "object" || entry === null) continue;
    const item = entry as Record<string, unknown>;
    const from = text(item.from);
    if (!from || !TRIGGERS.includes(item.on as Trigger) || !ACTIONS.includes(item.action as Action)) continue;
    links.push({
      from,
      on: item.on as Trigger,
      action: item.action as Action,
      to: text(item.to),
      position: POSITIONS.includes(item.position as OverlayPosition) ? (item.position as OverlayPosition) : undefined,
      url: text(item.url),
      state: text(item.state),
      delay: typeof item.delay === "number" ? item.delay : undefined,
      transition: parseTransition(item.transition),
    });
  }
  return { start: text(doc.start) ?? null, links };
}

export function linkScreen(link: FlowLink): string {
  return link.from.split("/")[0];
}

export function linkNode(link: FlowLink): string {
  return link.from.slice(link.from.indexOf("/") + 1);
}

export function refOf(ref: string): { screen: string; state: string | null } {
  const at = ref.indexOf("@");
  return at < 0 ? { screen: ref, state: null } : { screen: ref.slice(0, at), state: ref.slice(at + 1) || null };
}

export function flowLayout(screens: string[], flows: FlowsDoc): string[][] {
  if (screens.length === 0) return [];
  const known = new Set(screens);
  const first = refOf(flows.start ?? "").screen;
  const start = known.has(first) ? first : [...screens].sort()[0];
  const seen = new Set([start]);
  const columns: string[][] = [];
  let frontier = [start];
  while (frontier.length) {
    columns.push(frontier);
    const next: string[] = [];
    for (const id of frontier) {
      for (const link of flows.links) {
        if (linkScreen(link) !== id) continue;
        if (link.action !== "navigate" && link.action !== "overlay") continue;
        const to = refOf(link.to ?? "").screen;
        if (!known.has(to) || seen.has(to)) continue;
        seen.add(to);
        next.push(to);
      }
    }
    frontier = next;
  }
  const rest = screens.filter((id) => !seen.has(id)).sort();
  if (rest.length) columns.push(rest);
  return columns;
}

export function previewStart(screens: string[], flows: FlowsDoc, selected: string | null): string | null {
  if (flows.start && screens.includes(refOf(flows.start).screen)) return flows.start;
  if (selected && screens.includes(selected)) return selected;
  return [...screens].sort()[0] ?? null;
}

export const CARD_MAX = { w: 480, h: 520 };

export function cardSize(screen: { width: number; height: number }): { w: number; h: number; scale: number } {
  const scale = Math.min(1, CARD_MAX.w / screen.width, CARD_MAX.h / screen.height);
  return { w: screen.width * scale, h: screen.height * scale, scale };
}

export function arrowOrigin(box: number[] | undefined, screen: { width: number; height: number }): { x: number; y: number } {
  if (!box) return { x: screen.width / 2, y: screen.height / 2 };
  const held = (value: number, most: number) => Math.max(0, Math.min(most, value));
  return { x: held(box[0] + box[2] / 2, screen.width), y: held(box[1] + box[3] / 2, screen.height) };
}

export function nextScreen(history: string[], link: FlowLink): string[] {
  if (link.action === "navigate" && link.to) return [...history, refOf(link.to).screen];
  if (link.action === "back" && history.length > 1) return history.slice(0, -1);
  return history;
}

export function initialPreview(start: string): PreviewState {
  const { screen, state } = refOf(start);
  return { history: [screen], states: state ? { [screen]: state } : {}, overlays: [], toast: null, message: null };
}

export function currentScreen(state: PreviewState): string {
  return state.history[state.history.length - 1];
}

export function stateOf(state: PreviewState, screen: string): string | null {
  return state.states[screen] ?? null;
}

function withoutState(states: Record<string, string | null>, screen: string): Record<string, string | null> {
  const { [screen]: _dropped, ...rest } = states;
  return rest;
}

function withState(states: Record<string, string | null>, ref: string): Record<string, string | null> {
  const { screen, state } = refOf(ref);
  return state ? { ...states, [screen]: state } : withoutState(states, screen);
}

export function popPreview(state: PreviewState): PreviewState {
  if (state.overlays.length) return { ...state, overlays: state.overlays.slice(0, -1), toast: null, message: null };
  const history = nextScreen(state.history, { from: "", on: "tap", action: "back" });
  if (history === state.history) return state;
  const { past, ...rest } = state;
  const before = past?.[past.length - 1];
  const left = currentScreen(state);
  const again = before && history.includes(left);
  const states = again ? { ...state.states, [left]: before[left] ?? null } : withoutState(state.states, left);
  return { ...rest, ...(past && past.length > 1 ? { past: past.slice(0, -1) } : {}), history, states, toast: null, message: null };
}

function missing(state: PreviewState, target: string): PreviewState {
  return { ...state, toast: null, message: `Screen "${target}" does not exist` };
}

export function applyLink(state: PreviewState, link: FlowLink, screens?: string[]): PreviewState {
  switch (link.action) {
    case "navigate": {
      if (link.to && screens && !screens.includes(refOf(link.to).screen)) return missing(state, link.to);
      const history = nextScreen(state.history, link);
      if (history === state.history) return state;
      const past = [...(state.past ?? state.history.slice(1).map(() => ({}))), state.states];
      return { history, past, states: withState(state.states, link.to as string), overlays: [], toast: null, message: null };
    }
    case "back":
      return popPreview(state);
    case "overlay":
      if (!link.to) return state;
      if (screens && !screens.includes(refOf(link.to).screen)) return missing(state, link.to);
      return {
        ...state,
        states: withState(state.states, link.to),
        overlays: [...state.overlays, { screen: refOf(link.to).screen, position: link.position ?? "center" }],
        toast: null,
        message: null,
      };
    case "close-overlay":
      return { ...state, overlays: state.overlays.slice(0, -1), toast: null, message: null };
    case "open-url":
      return { ...state, toast: link.url ?? null, message: null };
    case "set-state": {
      const owner = linkScreen(link);
      const states = link.state ? { ...state.states, [owner]: link.state } : withoutState(state.states, owner);
      return { ...state, states, toast: null, message: null };
    }
  }
}

export function syncPreview(state: PreviewState, screens: string[], start: string | null): PreviewState {
  const known = new Set(screens);
  const history = state.history.filter((id) => known.has(id));
  const overlays = state.overlays.filter((entry) => known.has(entry.screen));
  if (history[history.length - 1] !== currentScreen(state)) {
    if (!start) return state;
    return { ...initialPreview(start), message: `Screen "${currentScreen(state)}" no longer exists; back at the start` };
  }
  if (history.length === state.history.length && overlays.length === state.overlays.length) return state;
  const past = state.past?.filter((_, index) => known.has(state.history[index + 1]));
  return { ...state, history, ...(past ? { past } : {}), overlays };
}

export function overlayRect(
  position: OverlayPosition,
  base: { w: number; h: number },
  over: { w: number; h: number },
  offset: number,
): { left: number; top: number; width: number; height: number } {
  const left = offset + (base.w - over.w) / 2;
  const top = position === "top" ? 0 : position === "bottom" ? base.h - over.h : (base.h - over.h) / 2;
  return { left, top: offset + top, width: over.w, height: over.h };
}
