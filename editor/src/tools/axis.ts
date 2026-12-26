import type { Box, HandleDir } from "../panels/geometry";

export type Axis = "x" | "y";

export type Anchor = "start" | "end" | "stretch" | "center" | "scale";

const HORIZONTAL: Record<string, Anchor> = { left: "start", right: "end", "left-right": "stretch", center: "center", scale: "scale" };
const VERTICAL: Record<string, Anchor> = { top: "start", bottom: "end", "top-bottom": "stretch", center: "center", scale: "scale" };

export function anchorOf(node: { constraints?: { h?: string; v?: string } | null }, axis: Axis): Anchor {
  const constraints = node.constraints;
  if (!constraints || typeof constraints !== "object") return "start";
  if (axis === "x") return HORIZONTAL[constraints.h ?? "left"] ?? "start";
  return VERTICAL[constraints.v ?? "top"] ?? "start";
}

export function anchorValue(anchor: Anchor, start: number, size: number, parent: number): number {
  if (anchor === "end") return parent - (start + size);
  if (anchor === "center") return start + size / 2 - parent / 2;
  if (anchor === "scale") return parent === 0 ? 0 : (start / parent) * 100;
  return start;
}

function widestInset(parent: number): number {
  return Math.max(0, Math.floor((parent - 1) / 2));
}

export function stretchInset(axis: Axis, current: number, grown: number, parent: number, limits: SizeLimits): number {
  const min = axis === "x" ? limits.minW : limits.minH;
  const max = axis === "x" ? limits.maxW : limits.maxH;
  const highest = Math.min(widestInset(parent), min === undefined ? Infinity : Math.max(0, Math.floor((parent - min) / 2)));
  const floor = Math.min(0, current);
  const lowest = Math.min(highest, max === undefined ? floor : Math.max(floor, Math.ceil((parent - max) / 2)));
  const hold = (inset: number) => Math.min(highest, Math.max(lowest, inset));
  return hold(Math.round(hold(current) - grown));
}

export function stretchNote(axis: Axis): string {
  return axis === "x"
    ? "This layer stretches left to right. Change its constraint to move it sideways."
    : "This layer stretches top to bottom. Change its constraint to move it up or down.";
}

export type Pin = "stretch" | "fill";

export function pinOf(node: object, axis: Axis): Pin | null {
  const anchor = anchorOf(node as { constraints?: { h?: string; v?: string } | null }, axis);
  if (anchor === "stretch") return "stretch";
  const size = (node as { size?: Record<string, unknown> | null }).size;
  const filled = !!size && typeof size === "object" && size[axis === "x" ? "w" : "h"] === "fill";
  return filled && (anchor === "start" || anchor === "end") ? "fill" : null;
}

export function pinNote(axis: Axis, pin: Pin): string {
  if (pin === "stretch") return stretchNote(axis);
  return axis === "x"
    ? "This layer fills the width. Give it a fixed width to move it sideways."
    : "This layer fills the height. Give it a fixed height to move it up or down.";
}

export function percentOf(delta: number, parent: number): number {
  return parent === 0 ? 0 : (delta / parent) * 100;
}

export function roundFor(anchor: Anchor, value: number): number {
  if (anchor === "scale") return Math.round(value * 100) / 100;
  return Math.round(value);
}

export function shareOf(size: number, parent: number, up = false): number {
  const smallest = Math.ceil(percentOf(1, parent) * 100) / 100;
  const share = percentOf(size, parent);
  return Math.max(up ? Math.ceil(share * 100) / 100 : roundFor("scale", share), smallest, 0.01);
}

export interface SizeLimits {
  minW?: number;
  maxW?: number;
  minH?: number;
  maxH?: number;
}

function within(value: number, min: number | undefined, max: number | undefined): number {
  let next = value;
  if (max !== undefined) next = Math.min(next, max);
  if (min !== undefined) next = Math.max(next, min);
  return next;
}

export function limitsOf(node: object | null | undefined): SizeLimits {
  const limits: SizeLimits = {};
  const size = (node as { size?: unknown } | null | undefined)?.size;
  if (!size || typeof size !== "object") return limits;
  for (const key of ["minW", "maxW", "minH", "maxH"] as const) {
    const value = (size as Record<string, unknown>)[key];
    if (typeof value === "number") limits[key] = value;
  }
  return limits;
}

export function fitAxis(axis: Axis, value: number, limits: SizeLimits): number {
  const fitted = axis === "x" ? within(value, limits.minW, limits.maxW) : within(value, limits.minH, limits.maxH);
  return Math.max(1, fitted);
}

export function clampResize(dir: HandleDir, from: Box, to: Box, limits: SizeLimits): Box {
  let [x, y, w, h] = to;
  const fixedRight = from[0] + from[2];
  const fixedBottom = from[1] + from[3];
  if (dir.includes("e") || dir.includes("w")) {
    w = within(w, limits.minW, limits.maxW);
    if (dir.includes("w")) x = fixedRight - w;
  }
  if (dir.includes("n") || dir.includes("s")) {
    h = within(h, limits.minH, limits.maxH);
    if (dir.includes("n")) y = fixedBottom - h;
  }
  return [x, y, w, h];
}
