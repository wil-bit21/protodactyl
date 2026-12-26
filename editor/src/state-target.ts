import type { Op } from "./api";
import { type EditRoute, type EditTarget, type FieldChange, type NodeAction, NOT_AVAILABLE_HERE, registerEditRoute } from "./edit-target";
import type { PlanOutcome, View } from "./ops";
import { CHANGED_BY_ANOTHER } from "./refusal";
import { dropField, findNode, refusedState } from "./state-overrides";
import { resolveStateTree, stateNodeOf } from "./state-tree";

export { resolveStateTree, stateNodeOf };

type Raw = Record<string, any>;

const LABEL_CHARACTERS = 80;

interface Loaded {
  overrides: Raw[];
  tree: Raw;
}

function load(view: View, target: EditTarget): Loaded | null {
  const file = view.file(`screens/${target.screen}.json`) as Raw | null;
  const tree = resolveStateTree(file, target.state ?? "");
  if (!file || !tree) return null;
  const overrides = file.states[target.state as string].overrides;
  return { overrides: Array.isArray(overrides) ? overrides : [], tree };
}

export function stateLabel(label: string, state: string): string {
  const suffix = ` in @${state}`;
  if (label.endsWith(suffix)) return Array.from(label).slice(0, LABEL_CHARACTERS).join("");
  const room = LABEL_CHARACTERS - Array.from(suffix).length;
  const characters = Array.from(label);
  return `${characters.length > room ? characters.slice(0, room).join("") : label}${suffix}`;
}

function valueAt(node: Raw, field: string): unknown {
  let value: any = node;
  for (const part of field.split(".")) value = value?.[part];
  return value;
}

function refused(label: string, target: EditTarget): PlanOutcome {
  refusedState.value = { screen: target.screen, state: target.state as string };
  return { refused: CHANGED_BY_ANOTHER, label };
}

function planChanges(view: View, target: EditTarget, changes: FieldChange[], label: string): PlanOutcome {
  const state = target.state as string;
  const text = stateLabel(label, state);
  const loaded = load(view, target);
  const shown = loaded ? findNode(loaded.tree, target.node) : null;
  if (!loaded || !shown) return refused(text, target);
  const baseNode = view.node(target.screen, target.node) as Raw | null;
  const sets: Raw = {};
  const drops: string[] = [];
  const hides: string[] = [];
  for (const change of changes) {
    if (change.kind === "set" && change.verb === "reset") drops.push(change.field);
    else if (change.kind === "set") sets[change.field] = change.value;
    else if (change.verb === "remove") hides.push(change.field);
    else drops.push(change.field);
  }
  const base = { screen: target.screen, state };
  let overrides = loaded.overrides;
  let dropped = false;
  for (const field of drops) {
    const result = dropField(overrides, target.node, field, baseNode);
    if (result.dropped) {
      overrides = result.next;
      dropped = true;
    }
  }
  const hidden: Raw = {};
  for (const field of hides) {
    const present = valueAt(shown, field);
    if (present !== undefined && present !== null) hidden[field] = null;
  }
  const set: Raw = { ...hidden, ...sets };
  const written = Object.keys(set).length > 0;
  const batch: Op[] = [];
  if (dropped) batch.push({ op: "state.set", ...base, overrides });
  if (written) batch.push({ op: "state.override", ...base, override: { target: target.node, set } });
  return { batch, label: text };
}

function planAction(view: View, target: EditTarget, action: NodeAction, label: string): PlanOutcome {
  if (action.kind === "move" || action.kind === "dup") return { refused: NOT_AVAILABLE_HERE, label };
  const state = target.state as string;
  const text = stateLabel(label, state);
  const loaded = load(view, target);
  if (!loaded) return refused(text, target);
  const base = { screen: target.screen, state };
  let override: Raw;
  if (action.kind === "add") {
    if (!findNode(loaded.tree, action.parent)) return refused(text, target);
    override = { op: "add", target: action.parent, ...(action.index !== undefined ? { index: action.index } : {}), node: action.node };
  } else {
    if (!findNode(loaded.tree, action.id)) return refused(text, target);
    override = { op: "remove", target: action.id };
  }
  const op: Op = { op: "state.override", ...base, override };
  return { batch: [op], label: text };
}

export const stateRoute: EditRoute = {
  claims: (target) => target.state !== null && !target.component,
  node: (view, target) => {
    const file = view.file(`screens/${target.screen}.json`) as Raw | null;
    return stateNodeOf(file, target.state ?? "", target.node);
  },
  plan: planChanges,
  actions: ["add", "remove"],
  action: planAction,
};

registerEditRoute(stateRoute);
