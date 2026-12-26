import type { Op } from "../../src/api";
import { findNode, type Box, type LayoutNode } from "../../src/panels/geometry";
import { dropTarget, findRaw, parentOfRaw, type RawNode } from "../../src/tools/drop";
import { planMove, type MoveRequest } from "../../src/tools/plans";
import { SHOWN, type RealLayout } from "./real-layout";

export type Raw = Record<string, any>;
export type By = "canvas" | "ctrl" | "layers";

export function requestFor(root: Raw, layout: LayoutNode, id: string, to: string, by: By): MoveRequest {
  if (by === "layers") return { id, parent: to, anchor: { end: true }, shown: SHOWN };
  const box = findNode(layout, id)!.box;
  const holder = findNode(layout, to)!.box;
  const from = findNode(layout, parentOfRaw(root as RawNode, id)!.id)!.box;
  const point = { x: holder[0] + holder[2] * 0.6, y: holder[1] + holder[3] * 0.55 };
  const free = by === "ctrl" || findRaw(root as RawNode, id)?.position?.absolute === true;
  const drop = dropTarget({ raw: root as RawNode, layout, dragged: id, point, grab: { x: box[2] / 2, y: box[3] / 2 }, free });
  if (drop.kind === "refused") throw new Error(drop.reason);
  if (drop.kind === "reorder") return { id, parent: drop.parent, anchor: drop.anchor, shown: SHOWN };
  const relative: Box = [box[0] - from[0], box[1] - from[1], box[2], box[3]];
  return {
    id,
    parent: drop.parent,
    anchor: null,
    shown: SHOWN,
    place: { from: relative, to: { x: drop.x, y: drop.y }, parent: [drop.container[2], drop.container[3]], fromParent: [from[2], from[3]] },
  };
}

export interface Moved {
  before: Box;
  after: Box | null;
  refused: string | null;
  sets: Raw;
  batch: Op[];
  kept: boolean;
}

export async function move(real: RealLayout, root: Raw, id: string, to: string, by: By): Promise<Moved> {
  const { sender, layout } = await real.open(root);
  const before = findNode(layout, id)!.box;
  const outcome = planMove({ screen: "login", node: id, state: null }, requestFor(root, layout, id, to, by))(sender.view());
  if ("refused" in outcome) return { before, after: null, refused: outcome.refused, sets: {}, batch: [], kept: true };
  const kept = JSON.stringify(real.show()) === JSON.stringify(layout);
  if (outcome.batch.length) real.renderer.apply(outcome.batch);
  const after = findNode(real.show(), id)?.box ?? null;
  const sets: Raw = Object.assign({}, ...outcome.batch.filter((op) => op.op === "node.set").map((op) => op.set));
  return { before, after, refused: null, sets, batch: outcome.batch, kept };
}

export const PARENTS: Record<string, Raw> = {
  free: { layout: { mode: "none" }, size: { w: 300, h: 120 } },
  row: { layout: { mode: "row", gap: 4, padding: [4, 4, 4, 4] }, size: { w: 320, h: 90 } },
  column: { layout: { mode: "column", gap: 4, align: "stretch" }, size: { w: 280, h: 110 } },
  grid: { layout: { mode: "grid", gap: 6, columns: 2 }, size: { w: "fill", h: 100 } },
  hug: { layout: { mode: "column", padding: [8, 8, 8, 8] } },
  fill: { layout: { mode: "column", padding: [2, 2, 2, 2] }, size: { w: "fill", h: "fill" } },
  scroll: { layout: { mode: "column", gap: 4 }, size: { w: 260, h: 90 }, scroll: { axis: "y" } },
};

export const rect = (size: Raw | null, extra: Raw = {}): Raw => ({ type: "rect", fill: "#336699", ...(size ? { size } : {}), ...extra });
export const text = (words: string, extra: Raw = {}): Raw => ({ type: "text", text: words, style: "{type.headline}", ...extra });
export const ACROSS = { constraints: { h: "left-right", v: "top" } };
const DOWN = { constraints: { h: "left", v: "top-bottom" } };

export const LAYERS: Record<string, Raw> = {
  fixed: rect({ w: 90, h: 24 }),
  "fixed, centred": rect({ w: 90, h: 24 }, { constraints: { h: "center", v: "bottom" } }),
  "hugging text": text("Welcome home"),
  "hugging text, left-right": text("Welcome home", ACROSS),
  "hugging text, scale": text("Hello there you", { constraints: { h: "scale", v: "scale" } }),
  "text filling the width": text("Welcome home", { size: { w: "fill", h: "hug" } }),
  "hugging frame with a label": { type: "frame", layout: { mode: "row", padding: [4, 4, 4, 4] }, children: [text("Continue", { id: "label" })] },
  "hugging frame, left-right": { type: "frame", layout: { mode: "row", padding: [4, 4, 4, 4] }, children: [text("Continue", { id: "label" })], ...ACROSS },
  "fill width": rect({ w: "fill", h: 20 }),
  "fill width, right": rect({ w: "fill", h: 20 }, { constraints: { h: "right", v: "top" } }),
  "fill width, scale": rect({ w: "fill", h: 20 }, { constraints: { h: "scale", v: "top" } }),
  "fill height": rect({ w: 40, h: "fill" }),
  "fill both": rect({ w: "fill", h: "fill" }),
  "stretch across": rect({ w: 70, h: 20 }, ACROSS),
  "stretch across, no width": rect({ h: 20 }, ACROSS),
  "stretch down": rect({ w: 40, h: 30 }, DOWN),
  "stretch down, no height": rect({ w: 40 }, DOWN),
  "stretch both ways, no size": rect(null, { constraints: { h: "left-right", v: "top-bottom" } }),
  scale: rect({ w: 40, h: 30 }, { constraints: { h: "scale", v: "scale" } }),
  "capped fill": rect({ w: "fill", h: 20, maxW: 120 }),
  "sized by the parent, across": rect({ h: 22 }),
  "sized by the parent, down": rect({ w: 44 }),
};

export function treeFor(from: string, to: string, layer: Raw): Raw {
  const dot = { id: "it", ...structuredClone(layer) };
  if (from === "free") Object.assign(dot, { position: { x: 12, y: 10 } });
  const filler = (id: string) => ({ id, type: "rect", size: { w: 30, h: 16 }, fill: "#999999" });
  return {
    id: "root",
    type: "frame",
    layout: { mode: "column", gap: 6, padding: [10, 10, 10, 10] },
    size: { w: "fill", h: "fill" },
    children: [
      { id: "from", type: "frame", ...structuredClone(PARENTS[from]), children: [dot, filler("one")] },
      { id: "to", type: "frame", ...structuredClone(PARENTS[to]), children: [filler("two")] },
    ],
  };
}

export interface Case {
  tag: string;
  root: Raw;
  to: string;
  by: By;
  words: boolean;
  refills: ("w" | "h")[];
}

function refillsIn(layer: Raw, from: string, to: string, by: By): ("w" | "h")[] {
  if (from === "free" || to === "free" || to === "itself" || by === "ctrl") return [];
  return (["w", "h"] as const).filter((key) => layer.size?.[key] === "fill" && !(to === "hug" && key === "h"));
}

export function casesFrom(from: string): Case[] {
  const cases: Case[] = [];
  for (const to of [...Object.keys(PARENTS), "itself"]) {
    for (const [name, layer] of Object.entries(LAYERS)) {
      for (const by of ["canvas", "ctrl", "layers"] as const) {
        if (to === "itself" && by !== "ctrl") continue;
        const root = treeFor(from, to === "itself" ? "free" : to, layer);
        cases.push({ tag: `${name}, ${from} to ${to}, ${by}`, root, to: to === "itself" ? "from" : "to", by, words: layer.type === "text", refills: refillsIn(layer, from, to, by) });
      }
    }
  }
  return cases;
}

export function broken(before: Box, after: Box, words: boolean, refills: ("w" | "h")[] = []): boolean {
  const wide = refills.includes("w") ? 0 : after[2] - before[2];
  const high = refills.includes("h") || (words && refills.includes("w")) ? 0 : Math.abs(after[3] - before[3]);
  if (after[2] <= 0 || after[3] <= 0) return true;
  return high > 0.5 || (words ? wide < -0.02 || wide > 1.02 : Math.abs(wide) > 0.5);
}
