import { h, render } from "preact";
import { afterEach, beforeEach, vi } from "vitest";
import type { LayoutNode } from "../../src/panels/geometry";
import { Properties, type PropertiesProps } from "../../src/panels/Properties";
import { cancelPreview, preview, send } from "../../src/ops";
import { resetStore } from "../../src/store";
import { planView } from "./ops-mock";

export const tokens = {
  $modes: ["light", "dark"],
  color: {
    $type: "color",
    primary: { $value: { light: "#2563EB", dark: "#60A5FA" } },
    surface: { $value: "#FFFFFF" },
  },
  space: { md: { $type: "dimension", $value: 16 } },
};

export const frameRaw = {
  id: "card",
  type: "frame",
  layout: { mode: "column", gap: 8, padding: [24, 24, 24, 24], align: "stretch" },
  size: { w: "fill", h: 120 },
  fill: "{color.surface}",
  radius: 12,
};

export function layoutNode(id: string, type: string, extra: Partial<LayoutNode> = {}): LayoutNode {
  return { id, type, box: [0, 0, 200, 100], size: { w: 200, h: 100 }, resolved: {}, tokens: {}, children: [], ...extra };
}

let host: HTMLElement;

export const root = () => host;

export const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

export function installHarness(): void {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });
}

export function mount(overrides: Partial<PropertiesProps> & { key?: string; view?: Record<string, unknown> } = {}): void {
  const { key, view, ...rest } = overrides;
  planView.raw = view ?? (rest.raw as Record<string, unknown> | undefined) ?? frameRaw;
  render(
    h(Properties, {
      key: key ?? "card",
      node: layoutNode("card", "frame"),
      raw: frameRaw,
      target: { screen: "login", node: "card", state: null },
      tokens,
      mode: "light",
      ...rest,
    }),
    host,
  );
}

export function control<T extends Element = HTMLInputElement>(testid: string): T {
  const found = host.querySelector(`[data-testid="${testid}"]`);
  if (!found) throw new Error(`no ${testid}`);
  return found as unknown as T;
}

export const exists = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) !== null;

export async function type(testid: string, value: string): Promise<HTMLInputElement> {
  const field = control(testid);
  field.focus();
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  await wait();
  return field;
}

export async function key(element: Element, name: string, init: KeyboardEventInit = {}): Promise<KeyboardEvent> {
  const event = new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init });
  element.dispatchEvent(event);
  await wait();
  return event;
}

export async function commitText(testid: string, value: string): Promise<void> {
  const field = await type(testid, value);
  await key(field, "Enter");
}

export async function choose(testid: string, value: string): Promise<void> {
  const select = control<HTMLSelectElement>(testid);
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await wait();
}

export async function toggle(testid: string, on: boolean): Promise<void> {
  const box = control(testid);
  box.checked = on;
  box.dispatchEvent(new Event("change", { bubbles: true }));
  await wait();
}

export async function click(testid: string): Promise<void> {
  control<HTMLElement>(testid).click();
  await wait();
}

export const sent = () => (send as unknown as ReturnType<typeof vi.fn>).mock.calls as [Record<string, unknown>[], string][];
export const batchAt = (index: number) => sent()[index][0];
export const labelAt = (index: number) => sent()[index][1];
export const setOp = (id: string, values: Record<string, unknown>) => ({ op: "node.set", screen: "login", id, set: values });
export const unsetOp = (id: string, keys: string[]) => ({ op: "node.unset", screen: "login", id, keys });
