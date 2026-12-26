import { signal } from "@preact/signals";
import { type ChangeSpec, type EditTarget, resolveSpec } from "./edit-target";
import type { SendResult, View } from "./ops";
import { CHANGED_BY_ANOTHER } from "./refusal";
import { notify } from "./store";
import type { FieldError } from "./panels/properties/context";

type Raw = Record<string, any>;

export const refusedState = signal<{ screen: string; state: string } | null>(null);

function copy<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T);
}

export function findNode(node: Raw | null | undefined, id: string): Raw | null {
  if (!node || typeof node !== "object") return null;
  if (node.id === id) return node;
  for (const child of Array.isArray(node.children) ? node.children : []) {
    const found = findNode(child, id);
    if (found) return found;
  }
  return null;
}

function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const keys = Object.keys(a as Raw);
  if (keys.length !== Object.keys(b as Raw).length) return false;
  return keys.every((key) => same((a as Raw)[key], (b as Raw)[key]));
}

function sameAsBase(value: unknown, base: unknown): boolean {
  if (same(value, base)) return true;
  return Array.isArray(value) && value.length > 0 && typeof base === "number" && value.every((entry) => entry === base);
}

function valueAt(node: Raw | null | undefined, field: string): unknown {
  let value: any = node;
  for (const part of field.split(".")) value = value?.[part];
  return value;
}

function partIn(value: unknown, path: string): { container: any; leaf: string } | null {
  const parts = path.split(".");
  let container: any = value;
  for (const part of parts.slice(0, -1)) {
    container = container?.[part];
    if (!container || typeof container !== "object") return null;
  }
  const leaf = parts[parts.length - 1];
  if (!container || typeof container !== "object") return null;
  if (Array.isArray(container)) return Number.isInteger(Number(leaf)) && Number(leaf) < container.length ? { container, leaf } : null;
  return leaf in container ? { container, leaf } : null;
}

function baseOfPart(base: Raw | null | undefined, key: string, rest: string, field: string): unknown {
  const whole = valueAt(base, key);
  if (typeof whole === "number" && /^\d+$/.test(rest)) return whole;
  return valueAt(base, field);
}

function reachedInto(overrides: Raw[], node: string, key: string, base: Raw | null | undefined): boolean {
  const whole = valueAt(base, key);
  if (whole !== null && typeof whole === "object") return false;
  return overrides.some((override) => override.target === node && override.set && Object.keys(override.set).some((other) => other.startsWith(`${key}.`)));
}

function hides(earlier: Raw[], node: string, key: string): boolean {
  return earlier.some((override) => {
    if (override.op === "replace" || override.op === "add") return findNode(override.node, node) !== null;
    if ((override.op ?? "set") !== "set" || !override.set) return false;
    if (Array.isArray(override.set.children) && findNode({ children: override.set.children }, node)) return true;
    if (override.target !== node) return false;
    return Object.keys(override.set).some((other) => other === key || other.startsWith(`${key}.`) || key.startsWith(`${other}.`));
  });
}

function withoutCopies(overrides: Raw[], node: string, field: string, base: Raw | null | undefined): Raw[] {
  const next: Raw[] = [];
  for (const override of overrides) {
    if ((override.op ?? "set") !== "set" || override.target !== node || !override.set) {
      next.push(override);
      continue;
    }
    const set: Raw = { ...override.set };
    let pruned = false;
    for (const key of Object.keys(set).sort()) {
      if (
        field.startsWith(`${key}.`) &&
        sameAsBase(set[key], valueAt(base, key)) &&
        !Object.keys(set).some((wider) => key.startsWith(`${wider}.`)) &&
        !reachedInto(overrides, node, key, base) &&
        !hides(next, node, key)
      ) {
        delete set[key];
        pruned = true;
      }
    }
    if (!pruned) next.push(override);
    else if (Object.keys(set).length) next.push({ ...override, set });
  }
  return next;
}

export interface Dropped {
  next: Raw[];
  dropped: boolean;
  blocked: boolean;
}

export function dropField(overrides: Raw[], node: string, field: string, base: Raw | null | undefined): Dropped {
  const next: Raw[] = [];
  let dropped = false;
  let blocked = false;
  for (const override of overrides) {
    if ((override.op ?? "set") !== "set" || override.target !== node || !override.set) {
      next.push(override);
      continue;
    }
    const set: Raw = { ...override.set };
    let touched = false;
    for (const key of Object.keys(set)) {
      if (key === field || key.startsWith(`${field}.`)) {
        delete set[key];
        touched = true;
      } else if (field.startsWith(`${key}.`)) {
        const rest = field.slice(key.length + 1);
        const inner = copy(set[key]);
        const part = partIn(inner, rest);
        if (!part) continue;
        const wanted = baseOfPart(base, key, rest, field);
        if (wanted === undefined) {
          blocked = true;
          continue;
        }
        if (sameAsBase(part.container[part.leaf], wanted)) continue;
        part.container[part.leaf] = copy(wanted);
        touched = true;
        set[key] = inner;
      }
    }
    if (!touched) {
      next.push(override);
      continue;
    }
    dropped = true;
    if (Object.keys(set).length) next.push({ ...override, set });
  }
  return { next: dropped ? withoutCopies(next, node, field, base) : next, dropped, blocked };
}

export function resetFieldOf(field: string): string {
  return field === "fill.kind" ? "fill" : field;
}

export interface StateStatus {
  overridden: boolean;
  resettable: boolean;
}

export function stateStatus(view: View, target: EditTarget, field: string): StateStatus | null {
  if (target.state === null || target.component) return null;
  const file = view.file(`screens/${target.screen}.json`) as Raw | null;
  const list = file?.states?.[target.state]?.overrides;
  if (!Array.isArray(list)) return { overridden: false, resettable: false };
  const result = dropField(list, target.node, resetFieldOf(field), view.node(target.screen, target.node) as Raw | null);
  return { overridden: result.dropped || result.blocked, resettable: result.dropped };
}

function isReset(change: { kind: string; verb?: string }): boolean {
  return change.kind === "unset" ? change.verb !== "remove" : change.verb === "reset";
}

export function plainResetFailure(target: EditTarget, spec: ChangeSpec, error: FieldError, node: Raw | null = null): FieldError {
  if (target.state === null || target.component) return error;
  const changes = resolveSpec(spec, node);
  if ("refused" in changes || !changes.length || !changes.every(isReset)) return error;
  return { message: `This field could not be reset in @${target.state}. Nothing was changed.`, hint: null, path: error.path };
}

export function resetFailure(target: EditTarget, spec: ChangeSpec, error: FieldError, node: Raw | null): FieldError {
  const shown = plainResetFailure(target, spec, error, node);
  if (shown !== error) notify(shown.message, "error");
  return shown;
}

export function noteRefusal(target: EditTarget, result: SendResult): void {
  if (result.ok || target.state === null || !result.conflict || result.message !== CHANGED_BY_ANOTHER) return;
  refusedState.value = { screen: target.screen, state: target.state };
}
