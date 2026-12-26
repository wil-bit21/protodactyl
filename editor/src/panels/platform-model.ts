import type { FieldChange } from "../edit-target";
import { CHANGED_BY_ANOTHER } from "../refusal";
import { project, select, selection } from "../store";
import type { LayoutNode } from "./geometry";
import { currentLayout } from "./layout-state";

export type Form = "ios" | "android";

export const FORMS: Form[] = ["ios", "android"];

export const FORM_LABELS: Record<Form, string> = { ios: "iOS", android: "Android" };

export const BUILTIN_PLATFORMS: Record<string, "android" | "ios" | "web"> = {
  "pixel-8": "android",
  "small-android": "android",
  "galaxy-s24": "android",
  "iphone-15": "ios",
  "iphone-se": "ios",
  "tablet-android": "android",
  "web-mobile": "web",
  "web-desktop": "web",
};

interface Devices {
  defaultDevice?: string;
  devices?: { id: string; platform?: unknown }[];
}

type Raw = Record<string, any>;

export function otherForm(form: Form): Form {
  return form === "ios" ? "android" : "ios";
}

export function formOfDevice(device: string | null | undefined, manifest: Devices | undefined): Form | null {
  if (!device) return null;
  const platform = manifest?.devices?.find((entry) => entry.id === device)?.platform ?? BUILTIN_PLATFORMS[device];
  if (platform === undefined) return null;
  return platform === "android" ? "android" : "ios";
}

export function deviceForForm(form: Form, own: string | undefined, manifest: Devices | undefined): string | null {
  if (formOfDevice(own ?? manifest?.defaultDevice, manifest) === form) return null;
  const listed = (manifest?.devices ?? []).find((entry) => formOfDevice(entry.id, manifest) === form);
  return listed?.id ?? Object.keys(BUILTIN_PLATFORMS).find((id) => BUILTIN_PLATFORMS[id] === form) ?? null;
}

export function previewedForm(): Form | null {
  const { screen, device } = selection.value;
  if (!screen) return null;
  const manifest = project.value?.manifest;
  return formOfDevice(device ?? project.value?.screens[screen]?.device ?? manifest?.defaultDevice, manifest);
}

export function previewForm(form: Form): void {
  const { screen } = selection.value;
  if (!screen || previewedForm() === form) return;
  select({ device: deviceForForm(form, project.value?.screens[screen]?.device, project.value?.manifest) });
}

export function layoutForm(): Form | null {
  return formOfDevice(currentLayout.value?.layout.device, project.value?.manifest);
}

export function hiddenForForm(root: Raw | null | undefined, form: Form | null): Raw[] {
  if (!root || !form) return [];
  if (root.platform === otherForm(form)) return [root];
  return (Array.isArray(root.children) ? root.children : []).flatMap((child: Raw) => hiddenForForm(child, form));
}

export function withoutOtherForm(node: LayoutNode, root: Raw | null | undefined, form: Form | null): LayoutNode {
  const gone = new Set(hiddenForForm(root, form).map((entry) => entry.id));
  if (!gone.size) return node;
  const prune = (current: LayoutNode): LayoutNode => ({ ...current, children: current.children.filter((child) => !(child.hidden && gone.has(child.id))).map(prune) });
  return prune(node);
}

export interface PlatformEntry {
  form: Form;
  path: string;
  value: unknown;
}

export function platformEntries(set: unknown): PlatformEntry[] {
  const forms = (set ?? {}) as Partial<Record<Form, Raw>>;
  return FORMS.flatMap((form) => Object.entries(forms[form] ?? {}).map(([path, value]) => ({ form, path, value })));
}

export function platformValueText(value: unknown): string {
  if (typeof value !== "string") return JSON.stringify(value) ?? "";
  return readPlatformValue(value) === value && value.trim() === value && value !== "" ? value : JSON.stringify(value);
}

export function readPlatformValue(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

function withSet(node: Raw, form: Form, change: (values: Raw) => Raw): Raw {
  const next = { ...(node.platformSet ?? {}), [form]: change({ ...(node.platformSet?.[form] ?? {}) }) };
  return Object.fromEntries(Object.entries(next).filter(([, values]) => Object.keys(values as Raw).length > 0));
}

export function setPlatformValue(form: Form, path: string, value: unknown, whole: boolean, fresh = false): (node: Raw) => FieldChange[] | { refused: string } {
  return (node) => {
    const exists = Object.hasOwn(node.platformSet?.[form] ?? {}, path);
    if (exists === fresh) return { refused: fresh ? `${path} already has a value for ${FORM_LABELS[form]}. Change it in the list.` : CHANGED_BY_ANOTHER };
    if (!whole) return [{ kind: "set", field: `platformSet.${form}.${path}`, value }];
    return [{ kind: "set", field: "platformSet", value: withSet(node, form, (values) => ({ ...values, [path]: value })) }];
  };
}

export function unsetPlatformValue(form: Form, path: string): (node: Raw) => FieldChange[] {
  return (node) => {
    if (!Object.hasOwn(node.platformSet?.[form] ?? {}, path)) return [];
    const rest = withSet(node, form, ({ [path]: _gone, ...values }) => values);
    return Object.keys(rest).length ? [{ kind: "set", field: "platformSet", value: rest }] : [{ kind: "unset", field: "platformSet" }];
  };
}
