import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../../src/api";
import "../../src/component-target";
import { planOf } from "../../src/edit-target";
import type { View } from "../../src/ops";
import { currentLayout } from "../../src/panels/layout-state";
import { setPlatformValue, unsetPlatformValue } from "../../src/panels/platform-model";
import { project } from "../../src/store";
import { batchAt, choose, click, commitText, control, exists, installHarness, labelAt, layoutNode, mount, sent, setOp, type, unsetOp } from "./panel-harness";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const raw = {
  id: "bar",
  type: "frame",
  size: { w: "fill", h: 56 },
  platformSet: { android: { "size.h": 64, "layout.padding": [0, 4, 0, 4], name: "48" }, ios: { radius: 8 } },
};
const show = (node: Record<string, unknown> = raw, extra: Parameters<typeof mount>[0] = {}) =>
  mount({ node: layoutNode("bar", "frame"), raw: node, target: { screen: "login", node: "bar", state: null }, ...extra });

describe("the platform fields of the Visibility section", () => {
  installHarness();
  beforeEach(() => {
    project.value = { manifest: { defaultDevice: "iphone-15" }, screens: {}, files: {} } as unknown as Project;
  });
  afterEach(() => {
    currentLayout.value = null;
  });

  it("chooses where the node exists, and both platforms again removes the field", async () => {
    show();
    expect(control<HTMLElement>("props-visibility").contains(control("select-platform"))).toBe(true);
    expect(control<HTMLSelectElement>("select-platform").value).toBe("");
    expect([...control<HTMLSelectElement>("select-platform").options].map((option) => option.textContent)).toEqual(["iOS and Android", "Only iOS", "Only Android"]);
    await choose("select-platform", "android");
    expect(batchAt(0)).toEqual([setOp("bar", { platform: "android" })]);
    expect(labelAt(0)).toBe("change platform of bar");
    show({ ...raw, platform: "android" }, { key: "again" });
    await choose("select-platform", "");
    expect(batchAt(1)).toEqual([unsetOp("bar", ["platform"])]);
  });

  it("does not offer it on the root, which exists everywhere", () => {
    show(raw, { isRoot: true });
    expect(exists("select-platform")).toBe(false);
    expect(exists("properties-platform-set")).toBe(true);
  });

  it("lists every value that differs, by platform and path", () => {
    show();
    const list = control<HTMLElement>("properties-platform-set");
    expect(list.textContent).toContain("On iOS");
    expect(list.textContent).toContain("On Android");
    expect(control("input-platformSet.android.size.h").value).toBe("64");
    expect(control("input-platformSet.android.layout.padding").value).toBe("[0,4,0,4]");
    expect(control("input-platformSet.android.name").value).toBe('"48"');
    expect(control("input-platformSet.ios.radius").value).toBe("8");
  });

  it("edits one value as one key, with its type", async () => {
    show();
    await commitText("input-platformSet.android.size.h", "72");
    expect(batchAt(0)).toEqual([setOp("bar", { "platformSet.android.size.h": 72 })]);
    expect(labelAt(0)).toBe("change Android size.h of bar");
    await commitText("input-platformSet.ios.radius", "{radius.md}");
    expect(batchAt(1)).toEqual([setOp("bar", { "platformSet.ios.radius": "{radius.md}" })]);
  });

  it("removes one value, and the last one takes the field with it", async () => {
    show();
    await click("reset-platformSet.ios.radius");
    expect(batchAt(0)).toEqual([setOp("bar", { platformSet: { android: raw.platformSet.android } })]);
    show({ id: "bar", type: "frame", platformSet: { ios: { radius: 8 } } }, { key: "last" });
    await click("reset-platformSet.ios.radius");
    expect(batchAt(1)).toEqual([unsetOp("bar", ["platformSet"])]);
  });

  it("adds a value for a platform and clears the form", async () => {
    show({ id: "bar", type: "frame" });
    expect(exists("properties-platform-set")).toBe(false);
    await choose("platform-add-form", "android");
    await type("platform-add-path", "size.h");
    await type("platform-add-value", "80");
    await click("platform-add");
    expect(batchAt(0)).toEqual([setOp("bar", { "platformSet.android.size.h": 80 })]);
    await vi.waitFor(() => expect(control("platform-add-path").value).toBe(""));
  });

  it("asks for a property, refuses one that is listed, and shows the server's refusal", async () => {
    show();
    await click("platform-add");
    expect(control<HTMLElement>("error-platformSet").textContent).toContain("Enter a property such as size.h");
    await choose("platform-add-form", "android");
    await type("platform-add-path", "size.h");
    await type("platform-add-value", "80");
    await click("platform-add");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-platformSet").textContent).toContain("already has a value for Android");
    expect(control("platform-add-path").value).toBe("size.h");
  });

  it("is read-only in a state, with how to change it", () => {
    show(raw, { target: { screen: "login", node: "bar", state: "busy" } });
    expect(exists("select-platform")).toBe(false);
    expect(exists("input-platformSet.android.size.h")).toBe(false);
    expect(exists("platform-add")).toBe(false);
    const list = control<HTMLElement>("properties-platform-set");
    expect(list.textContent).toContain("size.h");
    expect(list.textContent).toContain("64");
    expect(control<HTMLElement>("props-platform").textContent).toContain("edit these with node set platformSet.<form>.<path>, or in the screen file");
  });
});

describe("the changes to a per-platform value", () => {
  it("writes the whole field in a component, where a dotted path cannot name it", () => {
    expect(setPlatformValue("android", "size.h", 72, true)(raw)).toEqual([
      { kind: "set", field: "platformSet", value: { android: { ...raw.platformSet.android, "size.h": 72 }, ios: { radius: 8 } } },
    ]);
  });

  it("removes the last value of a component node with an empty map, which is not written", () => {
    const base = { id: "card", type: "frame", children: [{ id: "bar", type: "frame", platformSet: { ios: { radius: 8 } } }] };
    const view = { file: () => ({ id: "card", base }), node: () => null };
    const target = { screen: "", node: "bar", state: null, component: "card" };
    const plan = planOf(target, unsetPlatformValue("ios", "radius"), undefined, "platformSet")(view as unknown as View);
    expect("batch" in plan && plan.batch).toEqual([{ op: "component.set", id: "card", set: { "base.children.0.platformSet": {} } }]);
  });

  it("does not take the names every object has for values", () => {
    for (const name of ["constructor", "__proto__", "toString"]) {
      expect(setPlatformValue("android", name, 1, false, true)(raw)).toEqual([{ kind: "set", field: `platformSet.android.${name}`, value: 1 }]);
      expect(unsetPlatformValue("android", name)(raw)).toEqual([]);
    }
  });

  it("does not bring back a value another writer removed", () => {
    expect(setPlatformValue("android", "size.h", 72, false)({ id: "bar" })).toHaveProperty("refused");
    expect(unsetPlatformValue("android", "size.h")({ id: "bar" })).toEqual([]);
  });
});
