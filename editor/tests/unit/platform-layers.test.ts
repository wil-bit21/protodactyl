import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { Project } from "../../src/api";
import type { LayoutNode } from "../../src/panels/geometry";
import { currentLayout } from "../../src/panels/layout-state";
import { Layers } from "../../src/panels/Layers";
import { BUILTIN_PLATFORMS, deviceForForm, formOfDevice, hiddenForForm, platformValueText, readPlatformValue } from "../../src/panels/platform-model";
import { PlatformSwitch } from "../../src/shell/PlatformSwitch";
import { openComponent, openScreen, project, resetStore, select, selection } from "../../src/store";

const repo = resolve(import.meta.dirname, "../../..");
const adaptive = JSON.parse(readFileSync(resolve(repo, "fixtures/adaptive/design/screens/m11-adaptive.json"), "utf8"));

const screen = {
  id: "home",
  root: {
    id: "root",
    type: "frame",
    children: [
      { id: "title", type: "text", text: "Hi" },
      { id: "sheet", type: "frame", platform: "android", children: [{ id: "grip", type: "rect" }, { id: "tint", type: "rect", platform: "android" }] },
      { id: "fab", name: "Add button", type: "icon", platform: "android" },
      { id: "line", type: "rect", platform: "ios" },
      { id: "ghost", type: "text", text: "Boo", visible: false },
    ],
  },
  states: { busy: { overrides: [{ op: "add", target: "root", node: { id: "spinner", type: "icon", platform: "android" } }, { op: "remove", target: "fab" }] } },
};

const lay = (id: string, extra: Partial<LayoutNode> = {}): LayoutNode => ({ id, type: "frame", box: [0, 0, 10, 10], size: { w: 1, h: 1 }, resolved: {}, tokens: {}, children: [], ...extra });

let host: HTMLElement;
const find = (testid: string) => host.querySelector<HTMLElement>(`[data-testid="${testid}"]`);

async function show(device: string, children: LayoutNode[], state: string | null = null): Promise<void> {
  await act(() => {
    select({ screen: "home", state });
    currentLayout.value = {
      screen: "home",
      state,
      layout: { screen: "home", state, mode: "light", device, width: 393, height: 852, root: lay("root", { children }) },
    };
    render(h(Layers, {}), host);
  });
}

beforeEach(() => {
  resetStore();
  project.value = {
    projectRev: "p1",
    manifest: { defaultDevice: "iphone-15", devices: [{ id: "acme", platform: "android" }] },
    tokens: {},
    screens: { home: screen },
    components: {},
    flows: null,
    files: { "screens/home.json": screen },
    reports: [],
    imports: [],
    skipped: { reports: 0, imports: 0 },
  } as unknown as Project;
  host = document.createElement("div");
  document.body.appendChild(host);
});

afterEach(() => {
  render(null, host);
  host.remove();
  currentLayout.value = null;
});

describe("which form a device shows", () => {
  it("knows every built-in device as the model does, and a project device by its own platform", () => {
    const source = readFileSync(resolve(repo, "crates/protodactyl-model/src/devices.rs"), "utf8");
    const listed = [...source.matchAll(/profile\(\s*"([a-z0-9-]+)",\s*\([^)]*\),\s*[\d.]+,\s*(Android|Ios|Web),/g)].map((match) => [match[1], match[2].toLowerCase()]);
    expect(listed.length).toBeGreaterThan(7);
    expect(Object.entries(BUILTIN_PLATFORMS).sort()).toEqual(listed.sort());
    const manifest = { devices: [{ id: "acme", platform: "android" }, { id: "iphone-15", platform: "android" }] };
    expect(formOfDevice("acme", manifest)).toBe("android");
    expect(formOfDevice("iphone-15", manifest)).toBe("android");
    expect(formOfDevice("iphone-se", manifest)).toBe("ios");
    expect(formOfDevice("web-mobile", manifest)).toBe("ios");
    expect(formOfDevice("gone", manifest)).toBeNull();
  });

  it("previews a form on the screen's own device, then a project device, then the first built-in", () => {
    const plain = { defaultDevice: "iphone-15" };
    expect(deviceForForm("ios", undefined, plain)).toBeNull();
    expect(deviceForForm("android", undefined, plain)).toBe("pixel-8");
    expect(deviceForForm("android", "galaxy-s24", plain)).toBeNull();
    expect(deviceForForm("ios", "galaxy-s24", plain)).toBe("iphone-15");
    expect(deviceForForm("android", undefined, { ...plain, devices: [{ id: "acme", platform: "android" } as { id: string }] })).toBe("acme");
  });
});

describe("the nodes of the other platform", () => {
  it("finds the outermost ones in document order", () => {
    expect(hiddenForForm(screen.root, "ios").map((node) => node.id)).toEqual(["sheet", "fab"]);
    expect(hiddenForForm(screen.root, "android").map((node) => node.id)).toEqual(["line"]);
    expect(hiddenForForm(adaptive.root, "ios")).toHaveLength(12);
    expect(hiddenForForm(adaptive.root, "android")).toHaveLength(7);
    expect(hiddenForForm(null, "ios")).toEqual([]);
  });

  it("layers_badges_platform_nodes", async () => {
    await show("iphone-15", [lay("title"), lay("line", { platform: "ios" })]);
    expect(find("layer-platform-line")!.textContent).toBe("iOS");
    expect(find("layer-platform-title")).toBeNull();
    await show("pixel-8", [lay("title"), lay("sheet", { platform: "android", children: [lay("grip")] }), lay("fab", { platform: "android" })]);
    expect(find("layer-platform-sheet")!.textContent).toBe("Android");
    expect(find("layer-platform-grip")).toBeNull();
  });

  it("shows only the nodes of this device in the tree, beside the ones a person hid", async () => {
    await show("iphone-15", [lay("title"), lay("line", { platform: "ios" })]);
    expect([...host.querySelectorAll("[data-layer-id]")].map((row) => row.getAttribute("data-layer-id"))).toEqual(["root", "title", "line", "ghost"]);
  });

  it("layers_counts_hidden_nodes", async () => {
    await show("iphone-15", [lay("title"), lay("line", { platform: "ios" })]);
    const row = find("layers-platform-hidden")!;
    expect(row.textContent).toBe("2 nodes for Android are hidden on this device");
    expect(row.getAttribute("aria-expanded")).toBe("false");
    expect(host.querySelector(".platform-inactive")).toBeNull();
    await act(() => row.click());
    expect([...host.querySelectorAll(".platform-inactive")].map((item) => item.textContent)).toEqual(["sheetframe", "Add button fabicon"]);
    await show("pixel-8", [lay("title")]);
    expect(find("layers-platform-hidden")!.textContent).toBe("1 node for iOS is hidden on this device");
  });

  it("counts the nodes of the state that is shown", async () => {
    await show("iphone-15", [lay("title")], "busy");
    await act(() => find("layers-platform-hidden")!.click());
    expect([...host.querySelectorAll("[data-hidden-id]")].map((item) => item.getAttribute("data-hidden-id"))).toEqual(["sheet", "spinner"]);
  });

  it("says nothing on a screen without platform nodes", async () => {
    project.value = { ...project.value!, files: { "screens/home.json": { id: "home", root: { id: "root", type: "frame", children: [] } } } };
    await show("iphone-15", []);
    expect(find("layers-platform-hidden")).toBeNull();
  });

  it("opens a hidden node on a device of its platform", async () => {
    await show("iphone-15", [lay("title")]);
    await act(() => find("layers-platform-hidden")!.click());
    await act(() => host.querySelector<HTMLElement>('[data-hidden-id="fab"]')!.click());
    expect(selection.value).toMatchObject({ screen: "home", device: "acme", node: "fab" });
  });
});

describe("the platform switch", () => {
  const mount = (patch: Parameters<typeof select>[0]) =>
    act(() => {
      select({ screen: "home", ...patch });
      render(h(PlatformSwitch, {}), host);
    });

  it("shows the previewed platform and changes the device, not the file", async () => {
    await mount({ device: null, node: "title" });
    expect(find("platform-ios")!.getAttribute("aria-pressed")).toBe("true");
    expect(find("platform-android")!.getAttribute("aria-pressed")).toBe("false");
    await act(() => find("platform-android")!.click());
    expect(selection.value).toMatchObject({ device: "acme", node: "title" });
    expect(find("platform-android")!.getAttribute("aria-pressed")).toBe("true");
    await act(() => find("platform-ios")!.click());
    expect(selection.value.device).toBeNull();
  });

  it("keeps a device the person chose when its platform is chosen again", async () => {
    await mount({ device: "galaxy-s24" });
    await act(() => find("platform-android")!.click());
    expect(selection.value.device).toBe("galaxy-s24");
  });

  it("is off beside a component, whose preview has no device", async () => {
    await mount({ device: null });
    await act(() => openComponent("button"));
    expect((find("platform-android") as HTMLButtonElement).disabled).toBe(true);
    await act(() => openScreen("home"));
    expect((find("platform-android") as HTMLButtonElement).disabled).toBe(false);
  });

  it("is off without a screen", async () => {
    await mount({ screen: null });
    expect((find("platform-ios") as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("a per-platform value as text", () => {
  it("reads back exactly what it shows", () => {
    for (const value of [48, true, null, "arrow-left", "48", "true", "", "{color.surface}", [0, 4, 0, 4], { fontSize: 22 }]) {
      expect(readPlatformValue(platformValueText(value))).toEqual(value);
    }
    expect(platformValueText("arrow-left")).toBe("arrow-left");
    expect(platformValueText("48")).toBe('"48"');
    expect(platformValueText([0, 4])).toBe("[0,4]");
  });
});
