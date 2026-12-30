import type { RenderImage } from "../renderer";
import type { OverlayPosition, Transition } from "./flows-model";

export type Box = [number, number, number, number];
type Matrix = [number, number, number, number, number, number];
type Radii = [number, number, number, number];

export interface Ink {
  r: number;
  g: number;
  b: number;
  a: number;
}

export type Op =
  | { op: "group"; matrix: Matrix; opacity: number; clip: { rect: Box; radii: Radii } | null; isolate: boolean; ops: Op[] }
  | { op: "layer"; raster: number; rect: Box }
  | { op: "fill"; rect: Box; radii: Radii; fill: Ink; stroke: [Ink, number] | null }
  | { op: "blur"; rect: Box; radii: Radii; radius: number }
  | { op: "sheen"; rect: Box; at: number; ink: Ink };

export interface PlayFrame {
  width: number;
  height: number;
  bezel: number;
  corner: number;
  active: boolean;
  ops: Op[];
}

export interface Cast {
  screen: string;
  state: string | null;
  overlays: { screen: string; state: string | null; position: OverlayPosition }[];
  mode: string | null;
  device: string | null;
  scale: number;
  framed: boolean;
  reduced: boolean;
  transition: Transition | null;
  back: boolean;
  origin: string | null;
}

export interface PlayApi {
  play(cast: Cast, now: number): void;
  frame(now: number): PlayFrame | null;
  raster(id: number): RenderImage | null;
  rects(screen: string, ids: string[]): Record<string, Box>;
  press(screen: string, id: string, x: number, y: number, now: number): void;
  release(now: number): void;
  grab(x: number, y: number, dx: number, dy: number): boolean;
  drag(dx: number, dy: number, now: number): void;
  letGo(vx: number, vy: number, now: number): void;
  wheel(x: number, y: number, dx: number, dy: number, now: number): boolean;
  close(): void;
}

type Sheet = HTMLCanvasElement;
type Pen = CanvasRenderingContext2D;

const KEEP_FRAMES = 240;

function css(ink: Ink): string {
  return `rgba(${Math.round(ink.r)}, ${Math.round(ink.g)}, ${Math.round(ink.b)}, ${ink.a})`;
}

function trace(pen: Pen, [x, y, w, h]: Box, radii: Radii): void {
  pen.beginPath();
  if (radii.every((radius) => radius <= 0)) pen.rect(x, y, w, h);
  else pen.roundRect(x, y, w, h, radii);
}

export class Painter {
  private sheets = new Map<number, { sheet: Sheet; used: number }>();
  private spare: Sheet[] = [];
  private tick = 0;

  constructor(private readonly load: (id: number) => RenderImage | null) {}

  private sheet(id: number): Sheet | null {
    const known = this.sheets.get(id);
    if (known) {
      known.used = this.tick;
      return known.sheet;
    }
    const image = this.load(id);
    if (!image) return null;
    const sheet = document.createElement("canvas");
    sheet.width = image.width;
    sheet.height = image.height;
    sheet.getContext("2d")?.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
    this.sheets.set(id, { sheet, used: this.tick });
    return sheet;
  }

  private isolated(pen: Pen, ops: Op[], opacity: number): void {
    const { width, height } = pen.canvas;
    const sheet = this.spare.pop() ?? document.createElement("canvas");
    sheet.width = width;
    sheet.height = height;
    const inner = sheet.getContext("2d");
    if (!inner) return;
    inner.setTransform(pen.getTransform());
    this.run(inner, ops, 1);
    pen.save();
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.globalAlpha = opacity;
    pen.drawImage(sheet, 0, 0);
    pen.restore();
    this.spare.push(sheet);
  }

  private run(pen: Pen, ops: Op[], alpha: number): void {
    for (const op of ops) {
      switch (op.op) {
        case "group": {
          const only = op.ops.length === 1 && op.ops[0].op === "layer";
          const opacity = op.opacity * alpha;
          pen.save();
          pen.transform(...op.matrix);
          if (op.clip) {
            trace(pen, op.clip.rect, op.clip.radii);
            pen.clip();
          }
          if (op.isolate || (opacity < 0.999 && !only)) this.isolated(pen, op.ops, opacity);
          else this.run(pen, op.ops, only ? opacity : 1);
          pen.restore();
          break;
        }
        case "layer": {
          const sheet = this.sheet(op.raster);
          if (!sheet) break;
          pen.globalAlpha = alpha;
          const at = pen.getTransform();
          const [x, y, w, h] = op.rect;
          const same = at.b === 0 && at.c === 0 && Math.abs(w * at.a - sheet.width) < 0.01 && Math.abs(h * at.d - sheet.height) < 0.01;
          if (same) {
            pen.save();
            pen.setTransform(1, 0, 0, 1, Math.round(x * at.a + at.e), Math.round(y * at.d + at.f));
            pen.drawImage(sheet, 0, 0);
            pen.restore();
          } else pen.drawImage(sheet, x, y, w, h);
          pen.globalAlpha = 1;
          break;
        }
        case "fill": {
          pen.globalAlpha = alpha;
          if (op.fill.a > 0) {
            trace(pen, op.rect, op.radii);
            pen.fillStyle = css(op.fill);
            pen.fill();
          }
          if (op.stroke && op.stroke[1] > 0) {
            const [ink, width] = op.stroke;
            const [x, y, w, h] = op.rect;
            const inner: Box = [x + width / 2, y + width / 2, Math.max(0, w - width), Math.max(0, h - width)];
            trace(pen, inner, op.radii.map((radius) => Math.max(0, radius - width / 2)) as Radii);
            pen.strokeStyle = css(ink);
            pen.lineWidth = width;
            pen.stroke();
          }
          pen.globalAlpha = 1;
          break;
        }
        case "blur": {
          pen.save();
          trace(pen, op.rect, op.radii);
          pen.clip();
          pen.filter = `blur(${op.radius * pen.getTransform().a}px)`;
          pen.setTransform(1, 0, 0, 1, 0, 0);
          pen.drawImage(pen.canvas, 0, 0);
          pen.restore();
          break;
        }
        case "sheen": {
          const [x, y, w, h] = op.rect;
          const band = Math.max(60, w * 0.4);
          const middle = x - band + (w + band * 2) * op.at;
          const light = pen.createLinearGradient(middle - band, 0, middle + band, 0);
          light.addColorStop(0, css({ ...op.ink, a: 0 }));
          light.addColorStop(0.5, css(op.ink));
          light.addColorStop(1, css({ ...op.ink, a: 0 }));
          pen.save();
          pen.globalCompositeOperation = "source-atop";
          pen.fillStyle = light;
          pen.fillRect(x, y, w, h);
          pen.restore();
          break;
        }
      }
    }
  }

  paint(pen: Pen, frame: PlayFrame, scale: number): void {
    this.tick += 1;
    const edge = Math.round(frame.bezel * scale);
    const width = Math.round(frame.width * scale) + edge * 2;
    const height = Math.round(frame.height * scale) + edge * 2;
    if (pen.canvas.width !== width || pen.canvas.height !== height) {
      pen.canvas.width = width;
      pen.canvas.height = height;
    }
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.clearRect(0, 0, width, height);
    pen.setTransform(scale, 0, 0, scale, edge, edge);
    const [content, ...chrome] = frame.ops;
    pen.save();
    trace(pen, [0, 0, frame.width, frame.height], Array(4).fill(frame.corner) as Radii);
    pen.clip();
    if (content) this.run(pen, [content], 1);
    pen.restore();
    this.run(pen, chrome, 1);
    for (const [id, entry] of this.sheets) if (this.tick - entry.used > KEEP_FRAMES) this.sheets.delete(id);
  }
}
