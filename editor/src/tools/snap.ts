import type { Box } from "../panels/geometry";

export type { Box };

export const SNAP_PX = 4;

export interface Guide {
  axis: "x" | "y";
  at: number;
  from: number;
  to: number;
}

export interface SnapResult {
  dx: number;
  dy: number;
  guides: Guide[];
}

function lines(start: number, size: number): number[] {
  return [start, start + size / 2, start + size];
}

interface Hit {
  delta: number;
  at: number;
  other: Box;
}

function nearest(moving: number[], boxes: Box[], axis: "x" | "y", limit: number): Hit | null {
  let best: Hit | null = null;
  for (const other of boxes) {
    const candidates = axis === "x" ? lines(other[0], other[2]) : lines(other[1], other[3]);
    for (const line of moving) {
      for (const at of candidates) {
        const delta = at - line;
        if (Math.abs(delta) > limit) continue;
        if (!best || Math.abs(delta) < Math.abs(best.delta)) best = { delta, at, other };
      }
    }
  }
  return best;
}

export function snapMove(box: Box, parent: Box, siblings: Box[], zoom: number): SnapResult {
  const limit = SNAP_PX / zoom;
  const targets = [parent, ...siblings];
  const x = nearest(lines(box[0], box[2]), targets, "x", limit);
  const y = nearest(lines(box[1], box[3]), targets, "y", limit);
  const dx = x ? x.delta : 0;
  const dy = y ? y.delta : 0;
  const moved: Box = [box[0] + dx, box[1] + dy, box[2], box[3]];
  const guides: Guide[] = [];
  if (x) {
    guides.push({
      axis: "x",
      at: x.at,
      from: Math.min(moved[1], x.other[1]),
      to: Math.max(moved[1] + moved[3], x.other[1] + x.other[3]),
    });
  }
  if (y) {
    guides.push({
      axis: "y",
      at: y.at,
      from: Math.min(moved[0], y.other[0]),
      to: Math.max(moved[0] + moved[2], y.other[0] + y.other[2]),
    });
  }
  return { dx: dx || 0, dy: dy || 0, guides };
}
