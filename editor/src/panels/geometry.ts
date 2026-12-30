export type Box = [number, number, number, number];

export interface LayoutNode {
  id: string;
  type: string;
  role?: string;
  box: Box;
  size: { w: number | string; h: number | string };
  resolved: Record<string, any>;
  tokens: Record<string, string>;
  text?: string;
  src?: string;
  fit?: string;
  placeholder?: { seed?: string; style?: string; label?: string | null };
  textDecoration?: string;
  safeArea?: string[];
  scroll?: { axis: string; x?: number; y?: number; contentW?: number; contentH?: number; requestedX?: number; requestedY?: number };
  offscreen?: boolean;
  hidden?: boolean;
  platform?: "ios" | "android";
  platformSet?: string[];
  photo?: { id: string; request: string; category: string | null; title: string | null };
  children: LayoutNode[];
}

export interface LayoutResult {
  screen: string;
  state: string | null;
  mode: string;
  device: string;
  width: number;
  height: number;
  frameRadius?: number;
  insets?: number[];
  statusBar?: string;
  root: LayoutNode;
}

export interface SpacingLine {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  distance: number;
  label: string;
  labelX: number;
  labelY: number;
}

export interface ViewTransform {
  zoom: number;
  panX: number;
  panY: number;
}

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 8;
export const ZOOM_STEP = 1.25;

function contains(box: Box, x: number, y: number): boolean {
  return x >= box[0] && x < box[0] + box[2] && y >= box[1] && y < box[1] + box[3];
}

export function hitTest(root: LayoutNode, x: number, y: number): LayoutNode | null {
  if (!contains(root.box, x, y)) return null;
  for (let index = root.children.length - 1; index >= 0; index -= 1) {
    const hit = hitTest(root.children[index], x, y);
    if (hit) return hit;
  }
  return root;
}

export function findNode(root: LayoutNode | null, id: string | null): LayoutNode | null {
  if (!root || !id) return null;
  if (root.id === id) return root;
  for (const child of root.children) {
    const found = findNode(child, id);
    if (found) return found;
  }
  return null;
}

function formatDistance(value: number): string {
  return String(Math.round(value * 10) / 10);
}

function line(x1: number, y1: number, x2: number, y2: number): SpacingLine {
  const distance = Math.abs(x2 - x1) + Math.abs(y2 - y1);
  return {
    x1,
    y1,
    x2,
    y2,
    distance,
    label: formatDistance(distance),
    labelX: (x1 + x2) / 2,
    labelY: (y1 + y2) / 2,
  };
}

function inside(outer: Box, inner: Box): boolean {
  return (
    inner[0] >= outer[0] &&
    inner[1] >= outer[1] &&
    inner[0] + inner[2] <= outer[0] + outer[2] &&
    inner[1] + inner[3] <= outer[1] + outer[3]
  );
}

function containedLines(outer: Box, inner: Box): SpacingLine[] {
  const midX = inner[0] + inner[2] / 2;
  const midY = inner[1] + inner[3] / 2;
  const lines = [
    line(outer[0], midY, inner[0], midY),
    line(inner[0] + inner[2], midY, outer[0] + outer[2], midY),
    line(midX, outer[1], midX, inner[1]),
    line(midX, inner[1] + inner[3], midX, outer[1] + outer[3]),
  ];
  return lines.filter((entry) => entry.distance > 0);
}

export function spacingLines(a: Box, b: Box): SpacingLine[] {
  if (inside(a, b)) return containedLines(a, b);
  if (inside(b, a)) return containedLines(b, a);
  const aRight = a[0] + a[2];
  const aBottom = a[1] + a[3];
  const bRight = b[0] + b[2];
  const bBottom = b[1] + b[3];
  const overlapX = [Math.max(a[0], b[0]), Math.min(aRight, bRight)];
  const overlapY = [Math.max(a[1], b[1]), Math.min(aBottom, bBottom)];
  const hasX = overlapX[1] > overlapX[0];
  const hasY = overlapY[1] > overlapY[0];
  const lines: SpacingLine[] = [];
  if (!hasY) {
    const below = b[1] >= aBottom;
    const from = below ? aBottom : bBottom;
    const to = below ? b[1] : a[1];
    const x = hasX ? (overlapX[0] + overlapX[1]) / 2 : b[0] >= aRight ? b[0] : bRight;
    lines.push(line(x, from, x, to));
  }
  if (!hasX) {
    const right = b[0] >= aRight;
    const from = right ? aRight : bRight;
    const to = right ? b[0] : a[0];
    const y = hasY ? (overlapY[0] + overlapY[1]) / 2 : b[1] >= aBottom ? aBottom : a[1];
    lines.push(line(from, y, to, y));
  }
  return lines.filter((entry) => entry.distance > 0);
}

export function clampZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
}

export function zoomAbout(view: ViewTransform, nextZoom: number, cx: number, cy: number): ViewTransform {
  const zoom = clampZoom(nextZoom);
  const contentX = (cx - view.panX) / view.zoom;
  const contentY = (cy - view.panY) / view.zoom;
  return { zoom, panX: cx - contentX * zoom, panY: cy - contentY * zoom };
}

export function stepZoom(zoom: number, direction: 1 | -1): number {
  return clampZoom(direction > 0 ? zoom * ZOOM_STEP : zoom / ZOOM_STEP);
}

export function fitView(contentW: number, contentH: number, viewW: number, viewH: number, margin = 32): ViewTransform {
  if (contentW <= 0 || contentH <= 0 || viewW <= 0 || viewH <= 0) return { zoom: 1, panX: 0, panY: 0 };
  const zoom = clampZoom(Math.min((viewW - margin * 2) / contentW, (viewH - margin * 2) / contentH));
  return { zoom, panX: (viewW - contentW * zoom) / 2, panY: (viewH - contentH * zoom) / 2 };
}

export function fitBeside(contentW: number, contentH: number, viewW: number, viewH: number, bar: { right: number; bottom: number }): ViewTransform {
  const view = fitView(contentW, contentH, viewW, viewH);
  if (view.panX >= bar.right || view.panY >= bar.bottom || bar.bottom >= viewH / 2) return view;
  const below = fitView(contentW, contentH, viewW, viewH - bar.bottom, 16);
  return { ...below, panY: below.panY + bar.bottom };
}

export function frameOffset(imageWidth: number, scale: number, layoutWidth: number): number {
  return Math.max(0, (imageWidth / scale - layoutWidth) / 2);
}

export function toLogical(
  view: ViewTransform,
  origin: { left: number; top: number },
  client: { clientX: number; clientY: number },
  offset: number,
): { x: number; y: number } {
  return {
    x: (client.clientX - origin.left - view.panX) / view.zoom - offset,
    y: (client.clientY - origin.top - view.panY) / view.zoom - offset,
  };
}

export function toViewport(view: ViewTransform, offset: number, x: number, y: number): { x: number; y: number } {
  return { x: view.panX + (x + offset) * view.zoom, y: view.panY + (y + offset) * view.zoom };
}

export function outlineRect(view: ViewTransform, offset: number, box: Box): { x: number; y: number; width: number; height: number } {
  const origin = toViewport(view, offset, box[0], box[1]);
  return { x: origin.x, y: origin.y, width: box[2] * view.zoom, height: box[3] * view.zoom };
}

export type HandleDir = "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "nw";

const GRIP = 18;

export function handleFrame(rect: { x: number; y: number; width: number; height: number }): { x: number; y: number; width: number; height: number } {
  const x = Math.max(0, (GRIP - rect.width) / 2);
  const y = Math.max(0, (GRIP - rect.height) / 2);
  return { x: rect.x - x, y: rect.y - y, width: rect.width + x * 2, height: rect.height + y * 2 };
}

export const HANDLE_DIRS: HandleDir[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

export function resizeBox(dir: HandleDir, box: Box, dx: number, dy: number, keepRatio: boolean): Box {
  const [left, top, width, height] = box;
  const west = dir.includes("w");
  const east = dir.includes("e");
  const north = dir.includes("n");
  const south = dir.includes("s");
  let w = east ? width + dx : west ? width - dx : width;
  let h = south ? height + dy : north ? height - dy : height;
  if (keepRatio && width > 0 && height > 0) {
    const horizontal = east || west;
    const vertical = north || south;
    if (horizontal && vertical) {
      const scale = Math.max(Math.abs(w / width), Math.abs(h / height));
      w = width * scale;
      h = height * scale;
    } else if (horizontal) {
      h = (w / width) * height;
    } else {
      w = (h / height) * width;
    }
  }
  w = Math.max(1, w);
  h = Math.max(1, h);
  const x = west ? left + width - w : left;
  const y = north ? top + height - h : top;
  return [x, y, w, h];
}
