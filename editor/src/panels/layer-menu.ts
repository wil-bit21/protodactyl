import { signal } from "@preact/signals";
import { actionAvailable, editable } from "../edit-target";
import type { MenuItem } from "../shell/ContextMenu";
import { openComponent } from "../store";
import { parentOfRaw, type RawNode } from "../tools/drop";
import { planMove } from "../tools/plans";
import { componentOf, duplicateNode, perform, rawRoot, refusalAlert, removeNode, shownOf, targetFor } from "../tools/select";
import { showAlert, type Place } from "../tools/tool-state";
import { focusNode, planNewFromSelection } from "./components-model";
import { leftTab } from "./left-tab-state";
import { dropForRow } from "./tree";

export const renameRequest = signal<{ id: string; mode: "name" | "id" } | null>(null);

export const DUPLICATE_KEYS = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent) ? "\u2318D" : "Ctrl+D";

export function openComponentBase(id: string): void {
  focusNode(id, null);
  openComponent(id);
}

export function stepTarget(root: RawNode | null, id: string, later: boolean): string | null {
  const kids = (root && parentOfRaw(root, id)?.children) ?? [];
  const at = kids.findIndex((child) => child.id === id);
  return at < 0 ? null : (kids[at + (later ? 1 : -1)]?.id ?? null);
}

async function stepOrder(id: string, later: boolean, place: Place): Promise<void> {
  const target = targetFor(id);
  if (!target) return;
  const root = rawRoot(target.screen);
  const beside = stepTarget(root, id, later);
  if (!root || !beside) return;
  const drop = dropForRow(root, id, beside, later ? "after" : "before");
  if ("noop" in drop) return;
  if ("refused" in drop) {
    showAlert(place, refusalAlert(drop.refused, drop.node ?? id));
    return;
  }
  await perform(place, planMove(target, { id, parent: drop.parent, anchor: drop.anchor, shown: shownOf(target.screen) }), { component: componentOf(id) });
}

async function makeComponent(screen: string, id: string, place: Place): Promise<void> {
  const result = await perform(place, planNewFromSelection(screen, id));
  if (!result.ok) return;
  const made = result.changed.map((path) => /^components\/(.+)\.json$/.exec(path)?.[1]).find((name) => name !== undefined);
  if (made) openComponentBase(made);
}

export function layerMenu(id: string, place: Place): MenuItem[] {
  const target = targetFor(id);
  if (!target) return [];
  const component = componentOf(id);
  const open: MenuItem[] = component ? [{ id: "open-component", label: "Open component", icon: "component", run: () => openComponentBase(component) }] : [];
  if (id.includes(".")) return open;
  const root = rawRoot(target.screen);
  const isRoot = root?.id === id;
  const fixed = isRoot || !actionAvailable(target, "move");
  const rename = (mode: "name" | "id") => () => {
    leftTab.value = "layers";
    renameRequest.value = { id, mode };
  };
  const items: MenuItem[] = [
    ...open,
    { id: "duplicate", label: "Duplicate", icon: "copy", hint: DUPLICATE_KEYS, disabled: isRoot || !actionAvailable(target, "dup"), run: () => void duplicateNode(id, place) },
    { id: "rename", label: "Rename", icon: "pencil", hint: "F2", disabled: !editable(target), run: rename("name") },
    { id: "change-id", label: "Change id", icon: "hash", disabled: target.state !== null, run: rename("id") },
    { id: "earlier", label: "Move earlier", icon: "arrow-up", disabled: fixed || !stepTarget(root, id, false), run: () => void stepOrder(id, false, place) },
    { id: "later", label: "Move later", icon: "arrow-down", disabled: fixed || !stepTarget(root, id, true), run: () => void stepOrder(id, true, place) },
  ];
  if (!component) {
    items.push({ id: "make-component", label: "Make component", icon: "component", disabled: isRoot || target.state !== null, run: () => void makeComponent(target.screen, id, place) });
  }
  items.push({ id: "delete", label: "Delete", icon: "trash", hint: "Del", danger: true, apart: true, disabled: isRoot || !actionAvailable(target, "remove"), run: () => void removeNode(id, place) });
  return items;
}
