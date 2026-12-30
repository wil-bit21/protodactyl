import { actionAvailable, editable, NOT_AVAILABLE_HERE, type EditTarget } from "../edit-target";
import { findNode, hitTest, resizeBox, type Box, type HandleDir, type LayoutNode } from "../panels/geometry";
import { currentLayout } from "../panels/layout-state";
import { clampResize, limitsOf, pinNote, pinOf, type Axis, type Pin, type SizeLimits } from "./axis";
import { cancelPreview, preview, sendPlan, view as senderView, type Plan, type SendResult } from "../ops";
import type { LayoutRequest } from "../renderer";
import { shownTree } from "../state-tree";
import { select, selection } from "../store";
import { dropTarget, EDIT_THE_COMPONENT, findRaw, parentOfRaw, type DropResult, type Line, type Point, type RawNode } from "./drop";
import { planDelete, planDuplicate, planMove, planNudge, planResize, AUTO_LAYOUT_PLACES_THIS, instanceChildOf, isPlaced, type Memo, type Placement } from "./plans";
import { snapMove, type Guide } from "./snap";
import { collectIds } from "./ids";
import { setTool, showAlert, type AlertState, type Place } from "./tool-state";

export const DRAG_THRESHOLD = 3;

export interface PointerContext {
  point: Point;
  zoom: number;
}

export interface CanvasInteraction {
  down: (event: PointerEvent, context: PointerContext) => boolean;
  move: (event: PointerEvent, context: PointerContext) => void;
  up: (event: PointerEvent, context: PointerContext) => void;
  cancel: () => void;
}

export interface ToolOverlay {
  guides: Guide[];
  line: Line | null;
  container: Box | null;
  draw: Box | null;
}

export const EMPTY_OVERLAY: ToolOverlay = { guides: [], line: null, container: null, draw: null };

export function selectCreated(screen: string, id: string | null): void {
  if (id && collectIds(rawRoot(screen)).has(id)) select({ node: id });
  setTool("select");
}

interface FrameQueue {
  schedule: (job: () => void) => void;
  flush: () => void;
  drop: () => void;
}

export function frameQueue(): FrameQueue {
  let handle: number | null = null;
  let pending: (() => void) | null = null;
  const run = () => {
    const job = pending;
    pending = null;
    job?.();
  };
  return {
    schedule(job) {
      pending = job;
      if (handle === null) {
        handle = requestAnimationFrame(() => {
          handle = null;
          run();
        });
      }
    },
    flush() {
      if (handle !== null) cancelAnimationFrame(handle);
      handle = null;
      run();
    },
    drop() {
      if (handle !== null) cancelAnimationFrame(handle);
      handle = null;
      pending = null;
    },
  };
}

export function parentLayoutOf(root: LayoutNode | null, id: string): LayoutNode | null {
  if (!root) return null;
  for (const child of root.children) {
    if (child.id === id) return root;
    const found = parentLayoutOf(child, id);
    if (found) return found;
  }
  return null;
}

function relativeBox(parent: LayoutNode, box: Box): Box {
  return [box[0] - parent.box[0] + (parent.scroll?.x ?? 0), box[1] - parent.box[1] + (parent.scroll?.y ?? 0), box[2], box[3]];
}

function instanceOwner(raw: RawNode | null, id: string): string | null {
  for (let at = id.indexOf("."); at >= 0; at = id.indexOf(".", at + 1)) {
    const candidate = id.slice(0, at);
    if (findRaw(raw, candidate)?.type === "instance") return candidate;
  }
  return null;
}

interface Pinned {
  axis: Axis;
  pin: Pin;
}

function pinnedAxes(raw: RawNode | null, fills: boolean): Pinned[] {
  if (!raw) return [];
  const found: Pinned[] = [];
  for (const axis of ["x", "y"] as const) {
    const pin = pinOf(raw, axis);
    if (pin === "stretch" || (pin === "fill" && fills)) found.push({ axis, pin });
  }
  return found;
}

function emptyPlan(plan: Plan): boolean {
  const outcome = plan(senderView());
  return "batch" in outcome && outcome.batch.length === 0;
}

export function rawRoot(screen: string): RawNode | null {
  return shownTree(senderView().file(`screens/${screen}.json`), selection.peek().state) as RawNode | null;
}

export function selectedTarget(): EditTarget | null {
  const current = selection.value;
  if (!current.screen || !current.node) return null;
  return { screen: current.screen, node: current.node, state: current.state };
}

export function targetFor(node: string): EditTarget | null {
  const current = selection.value;
  if (!current.screen) return null;
  return { screen: current.screen, node, state: current.state };
}

export function componentOf(id: string): string | undefined {
  const current = selection.value;
  if (!current.screen) return undefined;
  const root = rawRoot(current.screen);
  const child = instanceChildOf(root, id);
  if (child && typeof child.owner.component === "string") return child.owner.component;
  const node = findRaw(root, id);
  return node?.type === "instance" && typeof node.component === "string" ? node.component : undefined;
}

export interface Extras {
  onReferenced?: () => void;
  component?: string;
}

export function alertFromFailure(result: Extract<SendResult, { ok: false }>, extras: Extras = {}): AlertState {
  const references = !result.conflict && result.code === "REFERENCED" ? referencesOf(result.details) : [];
  let message = result.message;
  if (references.length) message = `${message}: ${references.join(", ")}`;
  else if (!result.conflict && result.hint) message = `${message}. ${result.hint}`;
  const alert: AlertState = { message };
  if (!result.conflict && result.code === "REFERENCED" && extras.onReferenced) alert.removeAnyway = extras.onReferenced;
  if (message.includes(EDIT_THE_COMPONENT) && extras.component) alert.openComponent = extras.component;
  return alert;
}

function referencesOf(details: unknown): string[] {
  const list = (details as { references?: unknown } | null)?.references;
  return Array.isArray(list) ? list.filter((entry): entry is string => typeof entry === "string") : [];
}

export async function perform(place: Place, plan: Plan, extras: Extras = {}): Promise<SendResult> {
  showAlert(place, null);
  const result = await sendPlan(plan);
  if (!result.ok) showAlert(place, alertFromFailure(result, extras));
  return result;
}

export function refusalAlert(reason: string, node: string): AlertState {
  const component = componentOf(node);
  return component && reason.includes(EDIT_THE_COMPONENT) ? { message: reason, openComponent: component } : { message: reason };
}

function refuseUnavailable(place: Place): void {
  showAlert(place, { message: NOT_AVAILABLE_HERE });
}

export async function removeNode(id: string, place: Place, cascade = false): Promise<void> {
  const target = targetFor(id);
  if (!target) return;
  if (!actionAvailable(target, "remove")) return refuseUnavailable(place);
  const result = await perform(place, planDelete(target, { cascade }), { onReferenced: () => void removeNode(id, place, true), component: componentOf(id) });
  if (result.ok && selection.value.node === id) select({ node: null });
}

export async function duplicateNode(id: string, place: Place): Promise<void> {
  const target = targetFor(id);
  if (!target) return;
  if (!actionAvailable(target, "dup")) return refuseUnavailable(place);
  const layout = currentLayout.peek();
  const parent = layout ? parentLayoutOf(layout.layout.root, id) : null;
  let copy: string | null = null;
  const plan = planDuplicate(target, parent ? [parent.box[2], parent.box[3]] : undefined);
  const remembered: Plan = (view) => {
    const outcome = plan(view);
    const made = "batch" in outcome ? outcome.batch.find((op) => op.op === "node.dup")?.newId : undefined;
    copy = typeof made === "string" ? made : null;
    return outcome;
  };
  const result = await perform(place, remembered, { component: componentOf(id) });
  if (result.ok && copy && selection.value.node === id && selection.value.screen === target.screen) select({ node: copy });
}

let nudging = false;
let owed: { id: string; dx: number; dy: number } | null = null;

export async function nudgeHeld(id: string, dx: number, dy: number): Promise<void> {
  if (nudging) {
    owed = owed?.id === id ? { id, dx: owed.dx + dx, dy: owed.dy + dy } : { id, dx, dy };
    return;
  }
  nudging = true;
  try {
    await nudgeNode(id, dx, dy);
    while (owed) {
      const next: { id: string; dx: number; dy: number } = owed;
      owed = null;
      if (selection.value.node === next.id) await nudgeNode(next.id, next.dx, next.dy);
    }
  } finally {
    nudging = false;
    owed = null;
  }
}

export async function nudgeNode(id: string, dx: number, dy: number): Promise<void> {
  const target = targetFor(id);
  if (!target) return;
  if (!editable(target)) {
    showAlert("canvas", { message: NOT_AVAILABLE_HERE });
    return;
  }
  if (id.includes(".")) {
    showAlert("canvas", refusalAlert(`This node is inside an instance: ${EDIT_THE_COMPONENT}`, id));
    return;
  }
  const layout = currentLayout.peek();
  const parent = layout ? parentLayoutOf(layout.layout.root, id) : null;
  const box = findNode(layout?.layout.root ?? null, id)?.box;
  const seen = parent && box ? { box: relativeBox(parent, box), shown: shownOf(target.screen) } : undefined;
  const plan = planNudge(target, dx, dy, parent ? [parent.box[2], parent.box[3]] : undefined, seen);
  const outcome = plan(senderView());
  if ("refused" in outcome) {
    showAlert("canvas", outcome.refused === AUTO_LAYOUT_PLACES_THIS ? { message: outcome.refused, kind: "note" } : { message: outcome.refused });
    return;
  }
  const stuck = pinnedAxes(findRaw(rawRoot(target.screen), id), true).find((entry) => (entry.axis === "x" ? dx : dy) !== 0);
  const note = stuck ? pinNote(stuck.axis, stuck.pin) : null;
  if (note && outcome.batch.length === 0) {
    showAlert("canvas", { message: note, kind: "note" });
    return;
  }
  const result = await perform("canvas", plan);
  if (note && result.ok) showAlert("canvas", { message: note, kind: "note" });
}

interface MoveSession {
  id: string;
  layout: LayoutNode;
  raw: RawNode | null;
  target: EditTarget;
  shown: LayoutRequest;
  memo: Memo;
  start: Point;
  grab: Point;
  size: [number, number];
  from: Box;
  fromParent: [number, number];
  moved: boolean;
  blocked: boolean;
  noted: string | null;
  result: DropResult | null;
  free: { x: number; y: number } | null;
}

interface ResizeSession {
  id: string;
  dir: HandleDir;
  box: Box;
  parent: [number, number];
  limits: SizeLimits;
  target: EditTarget;
  shown: LayoutRequest;
  memo: Memo;
  start: Point;
  latest: Plan | null;
}

export function shownOf(screen: string): LayoutRequest {
  const { state, mode, device } = selection.peek();
  return { screen, state, mode, device };
}

export interface SelectDeps {
  getLayout: () => LayoutNode | null;
  onSelect: (id: string | null) => void;
  setOverlay: (overlay: ToolOverlay) => void;
}

export interface SelectController extends CanvasInteraction {
  beginResize: (dir: HandleDir, point: Point) => void;
  moveResize: (event: PointerEvent, point: Point) => void;
  endResize: (event: PointerEvent, point: Point) => void;
  moveNow: (event: PointerEvent, context: PointerContext) => void;
  resizeNow: (event: PointerEvent, point: Point) => void;
  busy: () => boolean;
  cancelBusy: () => void;
}

function placementOf(session: MoveSession, result: Extract<DropResult, { kind: "free" }>): Placement {
  return {
    from: session.from,
    to: session.free ?? { x: result.x, y: result.y },
    parent: [result.container[2], result.container[3]],
    fromParent: session.fromParent,
  };
}

function previewPlan(plan: Plan): void {
  const outcome = plan(senderView());
  if ("batch" in outcome && outcome.batch.length) preview(outcome.batch);
  else cancelPreview();
}

export function createSelectController(deps: SelectDeps): SelectController {
  let move: MoveSession | null = null;
  let resize: ResizeSession | null = null;
  const frames = frameQueue();

  const reset = () => {
    frames.drop();
    move = null;
    resize = null;
    deps.setOverlay(EMPTY_OVERLAY);
  };

  const block = (session: MoveSession): boolean => {
    if (session.id.includes(".")) {
      showAlert("canvas", refusalAlert(`This node is inside an instance: ${EDIT_THE_COMPONENT}`, session.id));
      return true;
    }
    if (!editable(session.target) || !actionAvailable(session.target, "move")) {
      showAlert("canvas", { message: NOT_AVAILABLE_HERE });
      return true;
    }
    return false;
  };

  const api: SelectController = {
    down(event, context) {
      if (event.button !== 0) return false;
      const layout = deps.getLayout();
      if (!layout) return false;
      const hit = hitTest(layout, context.point.x, context.point.y);
      deps.onSelect(hit ? hit.id : null);
      move = null;
      const current = selection.value;
      if (!hit || !current.screen || hit.id === layout.id) return true;
      const raw = rawRoot(current.screen);
      const ownerId = instanceOwner(raw, hit.id);
      const grabbed = (ownerId ? findNode(layout, ownerId) : null) ?? hit;
      const parent = parentLayoutOf(layout, grabbed.id) ?? layout;
      move = {
        id: grabbed.id,
        layout,
        raw,
        target: { screen: current.screen, node: grabbed.id, state: current.state },
        shown: shownOf(current.screen),
        memo: {},
        start: { x: event.clientX, y: event.clientY },
        grab: { x: context.point.x - grabbed.box[0], y: context.point.y - grabbed.box[1] },
        size: [grabbed.box[2], grabbed.box[3]],
        from: relativeBox(parent, grabbed.box),
        fromParent: [parent.box[2], parent.box[3]],
        moved: false,
        blocked: false,
        noted: null,
        result: null,
        free: null,
      };
      return true;
    },

    move(event, context) {
      if (!move || move.blocked) return;
      frames.schedule(() => api.moveNow(event, context));
    },

    moveNow(event, context) {
      const session = move;
      if (!session || session.blocked) return;
      if (!session.moved) {
        if (Math.hypot(event.clientX - session.start.x, event.clientY - session.start.y) < DRAG_THRESHOLD) return;
        session.moved = true;
        if (selection.peek().node !== session.id) deps.onSelect(session.id);
        showAlert("canvas", null);
        if (block(session)) {
          session.blocked = true;
          return;
        }
      }
      if (!session.raw) return;
      const node = findRaw(session.raw, session.id);
      const free = event.ctrlKey || event.metaKey || node?.position?.absolute === true;
      const result = dropTarget({ raw: session.raw, layout: session.layout, dragged: session.id, point: context.point, grab: session.grab, free });
      session.result = result;
      session.free = null;
      if (result.kind === "reorder") {
        cancelPreview();
        deps.setOverlay({ guides: [], line: result.line, container: result.container, draw: null });
        return;
      }
      if (result.kind === "refused") {
        cancelPreview();
        deps.setOverlay(EMPTY_OVERLAY);
        return;
      }
      if (!session.noted) {
        const holder = parentOfRaw(session.raw, session.id);
        const stays = !!node && !!holder && holder.id === result.parent && isPlaced(holder, node);
        const stuck = pinnedAxes(node ?? null, stays).find((entry) => Math.abs(entry.axis === "x" ? event.clientX - session.start.x : event.clientY - session.start.y) >= DRAG_THRESHOLD);
        if (stuck) {
          session.noted = pinNote(stuck.axis, stuck.pin);
          showAlert("canvas", { message: session.noted, kind: "note" });
        }
      }
      const holder = findNode(session.layout, result.parent);
      const moving: Box = [context.point.x - session.grab.x, context.point.y - session.grab.y, session.size[0], session.size[1]];
      const siblings = (holder?.children ?? []).filter((child) => child.id !== session.id).map((child) => child.box);
      const snapped = snapMove(moving, result.container, siblings, context.zoom);
      session.free = { x: result.x + snapped.dx, y: result.y + snapped.dy };
      deps.setOverlay({ guides: snapped.guides, line: null, container: result.container, draw: null });
      previewPlan(planMove(session.target, { id: session.id, parent: result.parent, anchor: null, place: placementOf(session, result), shown: session.shown, memo: session.memo }));
    },

    up() {
      frames.flush();
      const session = move;
      move = null;
      deps.setOverlay(EMPTY_OVERLAY);
      if (!session || !session.moved || session.blocked) return;
      const result = session.result;
      if (!result) {
        cancelPreview();
        return;
      }
      if (result.kind === "refused") {
        cancelPreview();
        showAlert("canvas", refusalAlert(result.reason, result.node ?? session.id));
        return;
      }
      if (result.kind === "reorder") {
        void perform("canvas", planMove(session.target, { id: session.id, parent: result.parent, anchor: result.anchor, shown: session.shown }));
        return;
      }
      if (!session.free) {
        cancelPreview();
        return;
      }
      const placed = planMove(session.target, { id: session.id, parent: result.parent, anchor: null, place: placementOf(session, result), shown: session.shown, memo: session.memo });
      if (emptyPlan(placed)) {
        cancelPreview();
        return;
      }
      const noted = session.noted;
      void perform("canvas", placed).then((outcome) => {
        if (noted && outcome.ok) showAlert("canvas", { message: noted, kind: "note" });
      });
    },

    cancel() {
      cancelPreview();
      reset();
    },

    cancelBusy() {
      if (move || resize) api.cancel();
    },

    busy() {
      return move?.moved === true || resize !== null;
    },

    beginResize(dir, point) {
      const layout = deps.getLayout();
      const current = selection.value;
      if (!layout || !current.screen || !current.node) return;
      const node = findNode(layout, current.node);
      const root = rawRoot(current.screen);
      const raw = findRaw(root, current.node);
      if (!node || !raw) return;
      const holder = parentLayoutOf(layout, current.node) ?? layout;
      const target: EditTarget = { screen: current.screen, node: current.node, state: current.state };
      showAlert("canvas", null);
      resize = {
        id: current.node,
        dir,
        box: node.box,
        parent: [holder.box[2], holder.box[3]],
        limits: limitsOf(raw),
        target,
        shown: shownOf(current.screen),
        memo: {},
        start: point,
        latest: null,
      };
    },

    moveResize(event, point) {
      if (!resize) return;
      frames.schedule(() => api.resizeNow(event, point));
    },

    resizeNow(event, point) {
      const session = resize;
      if (!session) return;
      const grown = resizeBox(session.dir, session.box, point.x - session.start.x, point.y - session.start.y, event.shiftKey);
      const next = clampResize(session.dir, session.box, grown, session.limits);
      session.latest = planResize(session.target, { from: session.box, to: next, parent: session.parent, shown: session.shown, memo: session.memo });
      deps.setOverlay({ guides: [], line: null, container: null, draw: null });
      previewPlan(session.latest);
    },

    endResize() {
      frames.flush();
      const session = resize;
      resize = null;
      deps.setOverlay(EMPTY_OVERLAY);
      if (!session?.latest) return;
      if (emptyPlan(session.latest)) {
        cancelPreview();
        return;
      }
      void perform("canvas", session.latest);
    },
  };
  return api;
}
