import { signal } from "@preact/signals";
import { editable, NOT_AVAILABLE_HERE, type EditTarget } from "../edit-target";
import { view as senderView } from "../ops";
import { hitTest, type Box, type LayoutNode } from "../panels/geometry";
import { selection } from "../store";
import { EDIT_THE_COMPONENT, findRaw, type Point } from "./drop";
import { boundProp, planAddText, planPropText, planText, type Created } from "./plans";
import { componentOf, perform, rawRoot, refusalAlert, selectCreated, targetFor } from "./select";
import { setTool, showAlert } from "./tool-state";

export interface TextDraft {
  screen: string;
  parent: string;
  at: Point;
  point: Point;
}

export interface TextLook {
  family: string;
  size: number;
  weight: number;
  line: number;
  spacing: number;
  align: string;
  maxWidth: number;
}

export interface TextEdit {
  id: string;
  box: Box;
  text: string;
  prop: boolean;
  look: TextLook;
}

function parentIn(node: LayoutNode, id: string): LayoutNode | null {
  for (const child of node.children) {
    if (child.id === id) return node;
    const found = parentIn(child, id);
    if (found) return found;
  }
  return null;
}

export function textLook(layout: LayoutNode, node: LayoutNode, align: unknown): TextLook {
  const style = node.resolved.textStyle ?? {};
  const line = style.lineHeight ?? 19.2;
  const [left, , width, height] = node.box;
  const parent = parentIn(layout, node.id);
  const grows = node.size.w === "hug" && node.size.h === "hug" && height < line * 1.5;
  const edge = parent ? parent.box[0] + parent.box[2] - (parent.resolved.layout?.padding?.[1] ?? 0) : left + width;
  return {
    family: style.fontFamily ?? "Inter",
    size: style.fontSize ?? 16,
    weight: style.fontWeight ?? 400,
    line,
    spacing: style.letterSpacing ?? 0,
    align: typeof align === "string" ? align : "left",
    maxWidth: grows ? Math.max(width, edge - left) : width,
  };
}

export const textDraft = signal<TextDraft | null>(null);

export const textEdit = signal<TextEdit | null>(null);

export function beginText(draft: TextDraft): void {
  textEdit.value = null;
  textDraft.value = draft;
}

export function cancelText(): void {
  textDraft.value = null;
  textEdit.value = null;
}

export async function commitNewText(text: string): Promise<void> {
  const draft = textDraft.value;
  textDraft.value = null;
  const value = text.trim();
  if (!draft || !value) {
    setTool("select");
    return;
  }
  const current = selection.value;
  if (current.screen !== draft.screen) return;
  const target: EditTarget = { screen: draft.screen, node: draft.parent, state: current.state };
  const created: Created = { id: null };
  const result = await perform("canvas", planAddText(target, { parent: draft.parent, at: draft.at, text: value, created }));
  if (result.ok) selectCreated(draft.screen, created.id);
}

export function beginTextEdit(layout: LayoutNode, point: Point): void {
  const hit = hitTest(layout, point.x, point.y);
  const current = selection.value;
  if (!hit || hit.type !== "text" || !current.screen) return;
  const target = targetFor(hit.id);
  if (!target) return;
  if (!editable(target)) {
    showAlert("canvas", { message: NOT_AVAILABLE_HERE });
    return;
  }
  const root = rawRoot(current.screen);
  if (hit.id.includes(".")) {
    const bound = boundProp(senderView(), root, hit.id);
    if (bound === "refused" || bound === null) {
      showAlert("canvas", refusalAlert(`This text is inside an instance: ${EDIT_THE_COMPONENT}`, hit.id));
      return;
    }
    showAlert("canvas", null);
    textDraft.value = null;
    textEdit.value = { id: hit.id, box: hit.box, text: hit.text ?? "", prop: true, look: textLook(layout, hit, bound.align) };
    return;
  }
  const raw = findRaw(root, hit.id);
  if (!raw) return;
  showAlert("canvas", null);
  textDraft.value = null;
  textEdit.value = { id: hit.id, box: hit.box, text: typeof raw.text === "string" ? raw.text : (hit.text ?? ""), prop: false, look: textLook(layout, hit, raw.align) };
}

export async function commitTextEdit(text: string): Promise<void> {
  const edit = textEdit.value;
  textEdit.value = null;
  if (!edit || text === edit.text) return;
  const target = targetFor(edit.id);
  if (!target) return;
  await perform("canvas", edit.prop ? planPropText(target, text) : planText(target, text), { component: componentOf(edit.id) });
}
