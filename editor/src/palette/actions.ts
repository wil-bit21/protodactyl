import { canRedo, canUndo, redo, undo } from "../history";
import { activityOpen } from "../shell/activity-state";
import { problemsOpen } from "../shell/problems";
import { canvasZoom } from "../canvas-view";
import { motionReduced, toggleMotion } from "../motion-mode";
import { leftTab, type LeftTab } from "../panels/left-tab-state";
import { playFrom } from "../panels/play-state";
import { chooseTheme, themeChoice, type ThemeChoice } from "../theme-mode";
import { navigate, openScreen, project, select, selection, view } from "../store";

export interface PaletteAction {
  id: string;
  title: string;
  group: "tool" | "edit" | "view" | "go";
  keywords?: string[];
  shortcut?: string;
  enabled?: () => boolean;
  run: () => void | Promise<void>;
}

export const COVERED_BY_COMMAND: Record<string, string> = {
  undo: "undo",
  redo: "redo",
  "open-activity": "history",
  "open-problems": "validate",
};

const registry = new Map<string, PaletteAction>();

export function registerPaletteAction(action: PaletteAction): () => void {
  registry.set(action.id, action);
  return () => {
    if (registry.get(action.id) === action) registry.delete(action.id);
  };
}

export function paletteActions(): PaletteAction[] {
  return [...registry.values()];
}

const sources = new Set<() => PaletteAction[]>();

export function registerPaletteSource(source: () => PaletteAction[]): () => void {
  sources.add(source);
  return () => void sources.delete(source);
}

export function sourcedActions(): PaletteAction[] {
  return [...sources].flatMap((source) => source());
}

function modesOf(): string[] {
  const modes = project.value?.tokens?.["$modes"];
  return Array.isArray(modes) ? modes.filter((mode): mode is string => typeof mode === "string") : [];
}

export function switchMode(): void {
  const modes = modesOf();
  if (modes.length < 2) return;
  const screen = selection.value.screen ? project.value?.screens[selection.value.screen] : undefined;
  const active = selection.value.mode ?? screen?.mode ?? modes[0];
  select({ mode: modes[(modes.indexOf(active) + 1) % modes.length] });
}

const EDITOR_ACTIONS: PaletteAction[] = [
  {
    id: "undo",
    title: "Undo",
    group: "edit",
    keywords: ["revert", "back"],
    shortcut: "Ctrl+Z",
    enabled: () => canUndo.value,
    run: () => void undo(),
  },
  {
    id: "redo",
    title: "Redo",
    group: "edit",
    keywords: ["again", "forward"],
    shortcut: "Ctrl+Shift+Z",
    enabled: () => canRedo.value,
    run: () => void redo(),
  },
  {
    id: "switch-mode",
    title: "Switch between light and dark mode",
    group: "view",
    keywords: ["dark", "light", "theme", "mode"],
    enabled: () => modesOf().length >= 2,
    run: switchMode,
  },
  {
    id: "open-flows",
    title: "Open the flows preview",
    group: "view",
    keywords: ["flow", "prototype", "links"],
    run: () => navigate({ view: "flows" }),
  },
  {
    id: "open-compare",
    title: "Open the newest compare report",
    group: "view",
    keywords: ["compare", "report", "diff"],
    enabled: () => (project.value?.reports.length ?? 0) > 0,
    run: () => navigate({ view: "compare", dir: project.value?.reports[0]?.dir ?? null }),
  },
  {
    id: "open-canvas",
    title: "Back to the screen canvas",
    group: "view",
    keywords: ["screen", "canvas"],
    enabled: () => view.value !== "screen",
    run: () => navigate({ view: "screen", dir: null }),
  },
  {
    id: "open-activity",
    title: "Show the activity list",
    group: "view",
    keywords: ["history", "log", "recent edits"],
    run: () => {
      activityOpen.value = true;
    },
  },
  {
    id: "open-problems",
    title: "Show the problems list",
    group: "view",
    keywords: ["validate", "errors", "warnings"],
    run: () => {
      problemsOpen.value = true;
    },
  },
  {
    id: "play",
    title: "Play the mockup",
    group: "view",
    keywords: ["preview", "prototype", "run", "simulate"],
    enabled: () => Object.keys(project.value?.screens ?? {}).length > 0,
    run: () => playFrom(null),
  },
  {
    id: "play-here",
    title: "Play from this screen",
    group: "view",
    keywords: ["preview", "prototype", "run", "simulate"],
    enabled: () => selection.value.screen !== null,
    run: () => {
      const { screen, state } = selection.value;
      if (screen) playFrom(state ? `${screen}@${state}` : screen);
    },
  },
  {
    id: "zoom-fit",
    title: "Zoom to fit",
    group: "view",
    keywords: ["canvas", "whole", "reset"],
    shortcut: "0",
    enabled: () => canvasZoom.value !== null,
    run: () => canvasZoom.value?.fit(),
  },
  {
    id: "zoom-actual",
    title: "Zoom to 100%",
    group: "view",
    keywords: ["canvas", "actual size"],
    shortcut: "1",
    enabled: () => canvasZoom.value !== null,
    run: () => canvasZoom.value?.actual(),
  },
  {
    id: "reduce-motion",
    title: "Reduce motion in the preview",
    group: "view",
    keywords: ["animation", "accessibility"],
    enabled: () => !motionReduced.value,
    run: toggleMotion,
  },
  {
    id: "full-motion",
    title: "Play animations in the preview",
    group: "view",
    keywords: ["motion", "accessibility"],
    enabled: () => motionReduced.value,
    run: toggleMotion,
  },
  ...(["layers", "components", "tokens"] as LeftTab[]).map((tab) => ({
    id: `show-${tab}`,
    title: `Show ${tab}`,
    group: "view" as const,
    keywords: ["panel", "tab", "list"],
    run: () => {
      if (tab === "tokens") navigate({ view: "tokens", dir: null });
      else if (tab === "layers" && (view.value === "tokens" || view.value === "component")) navigate({ view: "screen", dir: null });
      leftTab.value = tab;
    },
  })),
  ...(["system", "light", "dark"] as ThemeChoice[]).map((choice) => ({
    id: `theme-${choice}`,
    title: choice === "system" ? "Editor theme: follow the system" : `Editor theme: ${choice}`,
    group: "view" as const,
    keywords: ["appearance", "colors", "mode"],
    enabled: () => themeChoice.value !== choice,
    run: () => chooseTheme(choice),
  })),
];

export function registerEditorActions(): () => void {
  const offs = EDITOR_ACTIONS.map(registerPaletteAction);
  return () => offs.forEach((off) => off());
}

export function goToScreenActions(): PaletteAction[] {
  return Object.keys(project.value?.screens ?? {}).map((id) => ({
    id: `go:screen:${id}`,
    title: `Go to screen: ${id}`,
    group: "go" as const,
    keywords: ["open", "screen"],
    run: () => openScreen(id),
  }));
}
