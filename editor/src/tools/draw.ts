import { actionAvailable, NOT_AVAILABLE_HERE, type EditTarget } from "../edit-target";
import type { Box, LayoutNode } from "../panels/geometry";
import { selection } from "../store";
import { containerAt, type ContainerHit, type Point } from "./drop";
import { placeInstance } from "./instance";
import { planDraw, type Created, type DrawType } from "./plans";
import { DRAG_THRESHOLD, EMPTY_OVERLAY, perform, rawRoot, selectCreated, type CanvasInteraction, type ToolOverlay } from "./select";
import { beginText, textDraft } from "./text";
import { componentPickerOpen, pendingComponent, showAlert, type ToolName } from "./tool-state";

export const DEFAULT_DRAW_SIZE: Record<DrawType, [number, number]> = {
  frame: [200, 200],
  rect: [100, 100],
  ellipse: [100, 100],
};

export interface CreateDeps {
  getLayout: () => LayoutNode | null;
  setOverlay: (overlay: ToolOverlay) => void;
  tool: () => ToolName;
}

export interface Placement {
  screen: string;
  state: string | null;
  parent: string;
  at: Point;
  hit: ContainerHit;
}

function relativeTo(hit: ContainerHit, point: Point): Point {
  const scroll = hit.container.scroll;
  return { x: point.x - hit.container.box[0] + (scroll?.x ?? 0), y: point.y - hit.container.box[1] + (scroll?.y ?? 0) };
}

export function placementAt(layout: LayoutNode, point: Point): Placement | null {
  const current = selection.value;
  if (!current.screen) return null;
  const root = rawRoot(current.screen);
  if (!root) return null;
  const hit = containerAt(root, layout, point);
  if (!hit) return null;
  return { screen: current.screen, state: current.state, parent: hit.holder.id, at: relativeTo(hit, point), hit };
}

export function normalized(a: Point, b: Point): Box {
  return [Math.min(a.x, b.x), Math.min(a.y, b.y), Math.abs(b.x - a.x), Math.abs(b.y - a.y)];
}

interface Session {
  tool: ToolName;
  placement: Placement;
  start: Point;
  client: Point;
  moved: boolean;
}

export function createToolController(deps: CreateDeps): CanvasInteraction {
  let session: Session | null = null;

  const finish = () => {
    session = null;
    deps.setOverlay(EMPTY_OVERLAY);
  };

  return {
    down(event, context) {
      if (event.button !== 0) return false;
      const layout = deps.getLayout();
      const tool = deps.tool();
      if (!layout || tool === "select") return false;
      if (tool === "text" && textDraft.peek()) return true;
      const current = selection.value;
      if (!current.screen) return true;
      const gate: EditTarget = { screen: current.screen, node: layout.id, state: current.state };
      if (!actionAvailable(gate, "add")) {
        showAlert("canvas", { message: NOT_AVAILABLE_HERE });
        return true;
      }
      if (tool === "instance" && pendingComponent.value === null) {
        componentPickerOpen.value = true;
        return true;
      }
      const placement = placementAt(layout, context.point);
      if (!placement) return true;
      showAlert("canvas", null);
      session = { tool, placement, start: context.point, client: { x: event.clientX, y: event.clientY }, moved: false };
      return true;
    },

    move(event, context) {
      const active = session;
      if (!active) return;
      if (!active.moved && Math.hypot(event.clientX - active.client.x, event.clientY - active.client.y) < DRAG_THRESHOLD) return;
      active.moved = true;
      if (active.tool === "frame" || active.tool === "rect" || active.tool === "ellipse") {
        deps.setOverlay({ guides: [], line: null, container: active.placement.hit.container.box, draw: normalized(active.start, context.point) });
      }
    },

    up(_event, context) {
      const active = session;
      finish();
      if (!active) return;
      const { placement } = active;
      const target: EditTarget = { screen: placement.screen, node: placement.parent, state: placement.state };
      if (active.tool === "text") {
        beginText({ screen: placement.screen, parent: placement.parent, at: placement.at, point: active.start });
        return;
      }
      if (active.tool === "instance") {
        void placeInstance(target, placement.at);
        return;
      }
      const type = active.tool as DrawType;
      let box: Box;
      let origin: Point = placement.at;
      if (active.moved) {
        box = normalized(active.start, context.point);
        origin = { x: placement.at.x + (box[0] - active.start.x), y: placement.at.y + (box[1] - active.start.y) };
      } else {
        const [w, h] = DEFAULT_DRAW_SIZE[type];
        box = [active.start.x, active.start.y, w, h];
      }
      const created: Created = { id: null };
      void perform("canvas", planDraw(target, { type, parent: placement.parent, box: { x: origin.x, y: origin.y, w: box[2], h: box[3] }, created })).then((result) => {
        if (result.ok) selectCreated(placement.screen, created.id);
      });
    },

    cancel() {
      finish();
    },
  };
}
