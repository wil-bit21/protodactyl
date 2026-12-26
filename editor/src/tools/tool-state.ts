import { signal } from "@preact/signals";
import { selection } from "../store";

export type ToolName = "select" | "frame" | "rect" | "ellipse" | "text" | "instance";

export const activeTool = signal<ToolName>("select");

export const deviceFrame = signal(false);

export const pendingComponent = signal<string | null>(null);

export const componentPickerOpen = signal(false);

export function setTool(tool: ToolName): void {
  if (tool !== "instance") pendingComponent.value = null;
  componentPickerOpen.value = tool === "instance" && pendingComponent.value === null;
  activeTool.value = tool;
}

export interface AlertState {
  message: string;
  kind?: "error" | "note";
  openComponent?: string;
  removeAnyway?: () => void;
}

export const canvasAlert = signal<AlertState | null>(null);

export const layersAlert = signal<AlertState | null>(null);

export type Place = "canvas" | "layers";

export function showAlert(place: Place, alert: AlertState | null): void {
  if (place === "canvas") canvasAlert.value = alert;
  else layersAlert.value = alert;
}

export function resetTools(): void {
  activeTool.value = "select";
  deviceFrame.value = false;
  pendingComponent.value = null;
  componentPickerOpen.value = false;
  canvasAlert.value = null;
  layersAlert.value = null;
}

let seen = selection.value;

selection.subscribe((next) => {
  const changed = next.screen !== seen.screen || next.state !== seen.state || next.node !== seen.node;
  seen = next;
  if (!changed) return;
  canvasAlert.value = null;
  layersAlert.value = null;
});
