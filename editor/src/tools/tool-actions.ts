import { actionAvailable } from "../edit-target";
import { registerPaletteAction, type PaletteAction } from "../palette/actions";
import { navigate, selection, view } from "../store";
import { deviceFrame, setTool, type ToolName } from "./tool-state";

const TOOLS: { tool: ToolName; title: string; shortcut: string; keywords: string[] }[] = [
  { tool: "select", title: "Tool: select and move", shortcut: "V", keywords: ["pointer", "arrow"] },
  { tool: "frame", title: "Tool: draw a frame", shortcut: "F", keywords: ["container", "box"] },
  { tool: "rect", title: "Tool: draw a rectangle", shortcut: "R", keywords: ["shape", "square"] },
  { tool: "ellipse", title: "Tool: draw an ellipse", shortcut: "O", keywords: ["shape", "circle", "oval"] },
  { tool: "text", title: "Tool: add text", shortcut: "T", keywords: ["label", "type"] },
  { tool: "instance", title: "Tool: place a component", shortcut: "I", keywords: ["instance", "insert"] },
];

function showScreen(): void {
  if (view.value !== "screen") navigate({ view: "screen", dir: null });
}

function available(tool: ToolName): boolean {
  const { screen, state } = selection.value;
  if (!screen) return false;
  return tool === "select" || actionAvailable({ screen, node: "root", state }, "add");
}

export const TOOL_ACTIONS: PaletteAction[] = [
  ...TOOLS.map(({ tool, title, shortcut, keywords }) => ({
    id: `tool:${tool}`,
    title,
    group: "tool" as const,
    keywords,
    shortcut,
    enabled: () => available(tool),
    run: () => {
      showScreen();
      setTool(tool);
    },
  })),
  {
    id: "toggle-device-frame",
    title: "Toggle device frame",
    group: "view",
    keywords: ["bezel", "phone", "status bar"],
    shortcut: "Shift+F",
    enabled: () => selection.value.screen !== null,
    run: () => {
      showScreen();
      deviceFrame.value = !deviceFrame.value;
    },
  },
];

for (const action of TOOL_ACTIONS) registerPaletteAction(action);
