import { readFileSync } from "node:fs";
import { join } from "node:path";
import { h, render } from "preact";
import { describe, expect, it, vi } from "vitest";
import { planEdit, removeField, resetField, setField, unsetField, type EditTarget } from "../../src/edit-target";
import { COMPARE_TOLERANCES, EDGES, ROLES, SCROLL_AXES, TEXT_DECORATIONS } from "../../src/panels/properties/choices";
import { OFFSCREEN_TITLE, OffscreenBadge } from "../../src/panels/OffscreenBadge";
import { send, sendPlan } from "../../src/ops";
import { planView } from "./ops-mock";
import { batchAt, choose, click, commitText, control, exists, frameRaw, installHarness, key, labelAt, layoutNode, mount, root, sent, setOp, toggle, type, unsetOp, wait } from "./panel-harness";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const target: EditTarget = { screen: "login", node: "title", state: null };

function modelSource(file: string): string {
  return readFileSync(join(process.cwd(), "..", "crates", "protodactyl-model", "src", file), "utf8");
}

function enumValues(name: string): string[] {
  const source = modelSource("node.rs");
  const match = new RegExp(`#\\[serde\\(rename_all = "([a-z-]+)"\\)\\]\\s*pub enum ${name} \\{([^}]*)\\}`).exec(source);
  if (!match) throw new Error(`no enum ${name}`);
  const names = match[2].split(",").map((entry) => entry.trim()).filter(Boolean);
  return names.map((variant) => (match[1] === "kebab-case" ? variant.replace(/([a-z])([A-Z])/g, "$1-$2").toLowerCase() : variant.toLowerCase()));
}

function compareKeys(): string[] {
  const source = modelSource("node.rs");
  const match = /pub struct CompareOpts \{([\s\S]*?)\n\}/.exec(source);
  if (!match) throw new Error("no CompareOpts");
  return [...match[1].matchAll(/pub (\w+): Option<f64>/g)].map((entry) => entry[1].replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase()));
}

describe("the choices follow the model", () => {
  it("lists every Role value of node.rs", () => {
    expect(ROLES.map(([value]) => value)).toEqual(enumValues("Role"));
    expect(ROLES).toHaveLength(11);
  });

  it("lists every TextDecoration value of node.rs", () => {
    expect(TEXT_DECORATIONS.map(([value]) => value)).toEqual(enumValues("TextDecoration"));
  });

  it("lists every ScrollAxis value of node.rs", () => {
    expect(SCROLL_AXES.map(([value]) => value)).toEqual(enumValues("ScrollAxis"));
  });

  it("lists every Edge value of node.rs in the canonical order", () => {
    expect(EDGES.map(([value]) => value)).toEqual(enumValues("Edge"));
  });

  it("offers a field for every tolerance of CompareOpts", () => {
    expect(COMPARE_TOLERANCES.map(([value]) => value)).toEqual(compareKeys().filter((name) => name !== "ignore"));
  });
});

describe("edit-target for the identity, scroll, safe area and compare fields", () => {
  it("writes a name, a role and notes as one node.set each and resets them with node.unset", () => {
    expect(setField(target, "name", "Hero title")).toEqual({
      batch: [setOp("title", { name: "Hero title" })],
      label: "change name of title",
    });
    expect(setField(target, "role", "heading").label).toBe("change role of title");
    expect(setField(target, "notes", "line one\nline two").label).toBe("change notes of title");
    expect(unsetField(target, "role")).toEqual({ batch: [unsetOp("title", ["role"])], label: "reset role of title" });
    expect(unsetField(target, "notes").label).toBe("reset notes of title");
    expect(setField(target, "textDecoration", "underline").label).toBe("change text decoration of title");
  });

  it("writes a scroll object whole, its axis and offsets by key, and resets an offset to zero", () => {
    expect(setField(target, "scroll", { axis: "y" })).toEqual({ batch: [setOp("title", { scroll: { axis: "y" } })], label: "change scroll of title" });
    expect(setField(target, "scroll.axis", "both").label).toBe("change scroll axis of title");
    expect(setField(target, "scroll.y", 120).label).toBe("change scroll y of title");
    expect(resetField(target, "scroll.x")).toEqual({ batch: [setOp("title", { "scroll.x": 0 })], label: "reset scroll x of title" });
    expect(removeField(target, "scroll")).toEqual({ batch: [unsetOp("title", ["scroll"])], label: "remove scroll of title" });
  });

  it("writes the safe area list and removes it whole", () => {
    expect(setField(target, "safeArea", ["top", "bottom"])).toEqual({
      batch: [setOp("title", { safeArea: ["top", "bottom"] })],
      label: "change safe area of title",
    });
    expect(removeField(target, "safeArea")).toEqual({ batch: [unsetOp("title", ["safeArea"])], label: "remove safe area of title" });
  });

  it("writes compare fields and the imported mark, with a label given by the caller", () => {
    expect(setField(target, "compare", { ignore: true }).label).toBe("change compare options of title");
    expect(setField(target, "compare.size", 4).label).toBe("change size tolerance of title");
    expect(setField(target, "compare.colorDeltaE", 2).label).toBe("change color tolerance of title");
    expect(removeField(target, "compare").label).toBe("remove compare options of title");
    const plan = planEdit(target, [{ kind: "unset", field: "imported", verb: "remove" }], "mark title as reviewed");
    expect(plan).toEqual({ batch: [unsetOp("title", ["imported"])], label: "mark title as reviewed" });
  });

  it("keeps every new label short and never starting with undo or redo", () => {
    for (const field of ["name", "role", "notes", "textDecoration", "scroll", "scroll.axis", "scroll.x", "scroll.y", "safeArea", "compare", "compare.ignore", "compare.position", "compare.fontSize", "imported"]) {
      const label = setField(target, field, 1).label;
      expect(label).not.toMatch(/^(undo|redo) /);
      expect(label.length).toBeLessThanOrEqual(80);
    }
  });
});

describe("the Identity block", () => {
  installHarness();
  const mountText = (extra: Record<string, unknown> = {}) =>
    mount({ key: "title", node: layoutNode("title", "text"), raw: { id: "title", type: "text", text: "Hi", ...extra }, target: { screen: "login", node: "title", state: null } });

  it("is the first section of the panel for every kind of node", () => {
    mount();
    expect([...root().querySelectorAll(".props-section h3")][0].textContent).toBe("Identity");
    mountText();
    expect([...root().querySelectorAll(".props-section h3")][0].textContent).toBe("Identity");
    mount({ key: "submit", node: layoutNode("submit", "frame"), raw: { id: "submit", type: "instance", component: "button" }, target: { screen: "login", node: "submit", state: null } });
    expect([...root().querySelectorAll(".props-section h3")][0].textContent).toBe("Identity");
  });

  it("writes a name on Enter and removes it when the field is emptied", async () => {
    mount({ raw: { ...frameRaw, name: "Card" } });
    expect(control("input-name").value).toBe("Card");
    await commitText("input-name", "Login card");
    expect(batchAt(0)).toEqual([setOp("card", { name: "Login card" })]);
    expect(labelAt(0)).toBe("change name of card");
    await commitText("input-name", "");
    expect(batchAt(1)).toEqual([unsetOp("card", ["name"])]);
    expect(labelAt(1)).toBe("reset name of card");
  });

  it("sends nothing for an empty name on a node that has none", async () => {
    mount();
    await commitText("input-name", "");
    expect(send).not.toHaveBeenCalled();
  });

  it("resets a name with its own control", async () => {
    mount({ raw: { ...frameRaw, name: "Card" } });
    await click("reset-name");
    expect(batchAt(0)).toEqual([unsetOp("card", ["name"])]);
    expect(labelAt(0)).toBe("reset name of card");
  });

  it("offers not set and the eleven roles and writes the one chosen", async () => {
    mount();
    const select = control<HTMLSelectElement>("select-role");
    expect([...select.options].map((option) => option.value)).toEqual(["", ...ROLES.map(([value]) => value)]);
    expect(select.options[0].textContent).toBe("Not set");
    expect(select.value).toBe("");
    await choose("select-role", "heading");
    expect(batchAt(0)).toEqual([setOp("card", { role: "heading" })]);
    expect(labelAt(0)).toBe("change role of card");
  });

  it("removes the role when not set is chosen and with the reset control", async () => {
    mount({ raw: { ...frameRaw, role: "button" } });
    expect(control<HTMLSelectElement>("select-role").value).toBe("button");
    await choose("select-role", "");
    expect(batchAt(0)).toEqual([unsetOp("card", ["role"])]);
    expect(labelAt(0)).toBe("reset role of card");
    await click("reset-role");
    expect(batchAt(1)).toEqual([unsetOp("card", ["role"])]);
  });

  it("keeps the Enter key for a new line in the notes and sends with Ctrl+Enter", async () => {
    mount();
    const notes = control<HTMLTextAreaElement>("input-notes");
    expect(notes.tagName).toBe("TEXTAREA");
    notes.focus();
    notes.value = "first line";
    notes.dispatchEvent(new Event("input", { bubbles: true }));
    const plain = await key(notes, "Enter");
    expect(plain.defaultPrevented).toBe(false);
    expect(send).not.toHaveBeenCalled();
    notes.value = "first line\nsecond line";
    notes.dispatchEvent(new Event("input", { bubbles: true }));
    const withCtrl = await key(notes, "Enter", { ctrlKey: true });
    expect(withCtrl.defaultPrevented).toBe(true);
    expect(batchAt(0)).toEqual([setOp("card", { notes: "first line\nsecond line" })]);
    expect(labelAt(0)).toBe("change notes of card");
  });

  it("sends the notes on blur, cancels them with Escape and removes them when emptied", async () => {
    mount({ raw: { ...frameRaw, notes: "keep" } });
    const notes = await type("input-notes", "changed");
    notes.dispatchEvent(new FocusEvent("blur"));
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { notes: "changed" })]);
    mount({ key: "other", raw: { ...frameRaw, id: "other", notes: "keep" }, target: { screen: "login", node: "other", state: null } });
    await wait();
    const next = await type("input-notes", "abandon");
    await key(next, "Escape");
    expect(control<HTMLTextAreaElement>("input-notes").value).toBe("keep");
    expect(sent()).toHaveLength(1);
    const clear = await type("input-notes", "");
    await key(clear, "Enter", { ctrlKey: true });
    expect(batchAt(1)).toEqual([unsetOp("other", ["notes"])]);
    expect(labelAt(1)).toBe("reset notes of other");
  });

  it("marks a select and a checkbox invalid and points them at the refusal", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, code: "validation", message: "refused", hint: null, details: null } as never);
    mount();
    await choose("select-role", "button");
    await wait();
    const select = control<HTMLSelectElement>("select-role");
    expect(select.getAttribute("aria-invalid")).toBe("true");
    const described = select.getAttribute("aria-describedby");
    expect(described).toBeTruthy();
    expect(root().querySelector(`#${CSS.escape(described!)}`)?.getAttribute("role")).toBe("alert");
    await toggle("check-clip", true);
    await wait();
    const check = control("check-clip");
    expect(check.getAttribute("aria-invalid")).toBe("true");
    expect(root().querySelector(`#${CSS.escape(check.getAttribute("aria-describedby")!)}`)?.getAttribute("role")).toBe("alert");
  });

  it("is not marked invalid when nothing was refused", () => {
    mount();
    expect(control("select-role").getAttribute("aria-invalid")).toBeNull();
    expect(control("select-role").getAttribute("aria-describedby")).toBeNull();
  });
});

describe("text decoration", () => {
  installHarness();
  const mountText = (extra: Record<string, unknown> = {}) =>
    mount({ key: "title", node: layoutNode("title", "text"), raw: { id: "title", type: "text", text: "Hi", ...extra }, target: { screen: "login", node: "title", state: null } });

  it("offers not set and the model's decorations and writes the one chosen", async () => {
    mountText();
    const select = control<HTMLSelectElement>("select-textDecoration");
    expect([...select.options].map((option) => option.value)).toEqual(["", "underline", "line-through"]);
    expect(select.options[0].textContent).toBe("Not set");
    await choose("select-textDecoration", "line-through");
    expect(batchAt(0)).toEqual([setOp("title", { textDecoration: "line-through" })]);
    expect(labelAt(0)).toBe("change text decoration of title");
  });

  it("removes the decoration with not set and with the reset control", async () => {
    mountText({ textDecoration: "underline" });
    expect(control<HTMLSelectElement>("select-textDecoration").value).toBe("underline");
    await choose("select-textDecoration", "");
    expect(batchAt(0)).toEqual([unsetOp("title", ["textDecoration"])]);
    expect(labelAt(0)).toBe("reset text decoration of title");
    await click("reset-textDecoration");
    expect(batchAt(1)).toEqual([unsetOp("title", ["textDecoration"])]);
  });

  it("is only in the Text section of a text node", () => {
    mount();
    expect(exists("select-textDecoration")).toBe(false);
  });
});

describe("the Scroll section", () => {
  installHarness();

  it("shows for a frame and for no other kind of node", () => {
    mount();
    expect(exists("props-scroll")).toBe(true);
    mount({ key: "title", node: layoutNode("title", "text"), raw: { id: "title", type: "text", text: "Hi" }, target: { screen: "login", node: "title", state: null } });
    expect(exists("props-scroll")).toBe(false);
    mount({ key: "g", node: layoutNode("g", "group"), raw: { id: "g", type: "group" }, target: { screen: "login", node: "g", state: null } });
    expect(exists("props-scroll")).toBe(false);
    mount({ key: "i", node: layoutNode("i", "frame"), raw: { id: "i", type: "instance", component: "button" }, target: { screen: "login", node: "i", state: null } });
    expect(exists("props-scroll")).toBe(false);
  });

  it("creates the whole scroll object on the first choice of an axis and shows no offsets before", async () => {
    mount();
    expect(control<HTMLSelectElement>("select-scroll.axis").value).toBe("");
    expect(exists("input-scroll.y")).toBe(false);
    await choose("select-scroll.axis", "y");
    expect(batchAt(0)).toEqual([setOp("card", { scroll: { axis: "y" } })]);
    expect(labelAt(0)).toBe("change scroll of card");
  });

  it("writes the axis by key when a scroll exists and removes the whole object for no scroll", async () => {
    mount({ raw: { ...frameRaw, scroll: { axis: "y", y: 40 } } });
    expect([...control<HTMLSelectElement>("select-scroll.axis").options].map((option) => option.value)).toEqual(["", "x", "y", "both"]);
    await choose("select-scroll.axis", "both");
    expect(batchAt(0)).toEqual([setOp("card", { "scroll.axis": "both" })]);
    expect(labelAt(0)).toBe("change scroll axis of card");
    await choose("select-scroll.axis", "");
    expect(batchAt(1)).toEqual([unsetOp("card", ["scroll"])]);
    expect(labelAt(1)).toBe("remove scroll of card");
  });

  it("shows the offset of the axis that scrolls and both offsets for both", () => {
    mount({ raw: { ...frameRaw, scroll: { axis: "y" } } });
    expect(exists("input-scroll.y")).toBe(true);
    expect(exists("input-scroll.x")).toBe(false);
    mount({ raw: { ...frameRaw, scroll: { axis: "x" } } });
    expect(exists("input-scroll.x")).toBe(true);
    expect(exists("input-scroll.y")).toBe(false);
    mount({ raw: { ...frameRaw, scroll: { axis: "both" } } });
    expect(exists("input-scroll.x")).toBe(true);
    expect(exists("input-scroll.y")).toBe(true);
  });

  it("writes an offset as a number and resets it by writing zero", async () => {
    mount({ raw: { ...frameRaw, scroll: { axis: "both", x: 10, y: 20 } } });
    await commitText("input-scroll.y", "400");
    expect(batchAt(0)).toEqual([setOp("card", { "scroll.y": 400 })]);
    expect(labelAt(0)).toBe("change scroll y of card");
    await click("reset-scroll.x");
    expect(batchAt(1)).toEqual([setOp("card", { "scroll.x": 0 })]);
    expect(labelAt(1)).toBe("reset scroll x of card");
    await commitText("input-scroll.y", "-5");
    expect(sent()).toHaveLength(2);
    expect(root().querySelector('[data-testid="error-scroll.y"]')).not.toBeNull();
  });

  it("says requested and shown when the layout clamped the offset and only the number when it did not", () => {
    const clamped = layoutNode("card", "frame", { scroll: { axis: "y", x: 0, y: 312, contentW: 200, contentH: 412, requestedY: 400 } });
    mount({ node: clamped, raw: { ...frameRaw, scroll: { axis: "y", y: 400 } } });
    expect(control("input-scroll.y").value).toBe("400");
    expect(control<HTMLElement>("scroll-note-y").textContent).toBe("requested 400, shown 312");
    const agreed = layoutNode("card", "frame", { scroll: { axis: "y", x: 0, y: 40, contentW: 200, contentH: 412 } });
    mount({ node: agreed, raw: { ...frameRaw, scroll: { axis: "y", y: 40 } } });
    expect(control("input-scroll.y").value).toBe("40");
    expect(exists("scroll-note-y")).toBe(false);
  });

  it("names both numbers for the horizontal offset too", () => {
    const clamped = layoutNode("card", "frame", { scroll: { axis: "x", x: 80, y: 0, contentW: 280, contentH: 100, requestedX: 90.5 } });
    mount({ node: clamped, raw: { ...frameRaw, scroll: { axis: "x", x: 90.5 } } });
    expect(control<HTMLElement>("scroll-note-x").textContent).toBe("requested 90.5, shown 80");
  });
});

describe("the safe area toggles", () => {
  installHarness();
  const insets = [59, 0, 34, 0];

  it("writes the edge list in the model's order whatever order the file has", async () => {
    mount();
    await toggle("check-safeArea.top", true);
    expect(batchAt(0)).toEqual([setOp("card", { safeArea: ["top"] })]);
    expect(labelAt(0)).toBe("change safe area of card");
    mount({ key: "again", raw: { ...frameRaw, safeArea: ["bottom", "top"] }, target: { screen: "login", node: "again", state: null } });
    await toggle("check-safeArea.left", true);
    expect(batchAt(1)).toEqual([setOp("again", { safeArea: ["top", "bottom", "left"] })]);
    mount({ key: "third", raw: { ...frameRaw, safeArea: ["top", "bottom", "left"] }, target: { screen: "login", node: "third", state: null } });
    await toggle("check-safeArea.right", true);
    expect(batchAt(2)).toEqual([setOp("third", { safeArea: ["top", "right", "bottom", "left"] })]);
  });

  it("builds the list from what the sender sees, so an edge another writer added is kept", async () => {
    mount({ raw: { ...frameRaw, safeArea: ["top"] } });
    planView.raw = { ...frameRaw, safeArea: ["top", "left"] };
    await toggle("check-safeArea.bottom", true);
    expect(batchAt(0)).toEqual([setOp("card", { safeArea: ["top", "bottom", "left"] })]);
  });


  it("shows an edge ticked in the sender's view before the file has any trace of it", () => {
    mount({ raw: frameRaw, view: { ...frameRaw, safeArea: ["top"] } });
    expect(control("check-safeArea.top").checked).toBe(true);
    expect(control("check-safeArea.bottom").checked).toBe(false);
  });

  it("takes an edge back to off when the server refuses the change", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, code: "validation", message: "refused", hint: null, details: null } as never);
    mount();
    await toggle("check-safeArea.top", true);
    await wait();
    expect(control("check-safeArea.top").checked).toBe(false);
  });

  it("removes the field when the last edge is turned off", async () => {
    mount({ raw: { ...frameRaw, safeArea: ["top"] } });
    expect(control("check-safeArea.top").checked).toBe(true);
    expect(control("check-safeArea.bottom").checked).toBe(false);
    await toggle("check-safeArea.top", false);
    expect(batchAt(0)).toEqual([unsetOp("card", ["safeArea"])]);
    expect(labelAt(0)).toBe("remove safe area of card");
  });

  it("labels each toggle with its edge", () => {
    mount();
    for (const [edge, label] of EDGES) {
      const box = control(`check-safeArea.${edge}`);
      expect(root().querySelector(`label[for="${box.id}"]`)?.textContent).toBe(label);
    }
  });

  it("shows the effective inset beside the padding of an edge that is on", () => {
    const node = layoutNode("card", "frame", { safeArea: ["top", "bottom"], resolved: { layout: { mode: "column", padding: [8, 0, 16, 0] } } });
    mount({ node, insets, raw: { ...frameRaw, safeArea: ["top", "bottom"], layout: { mode: "column", padding: [8, 0, 16, 0] } } });
    expect(control<HTMLElement>("safe-inset-top").textContent).toBe("Top: padding 8 + safe area 59");
    expect(control<HTMLElement>("safe-inset-bottom").textContent).toBe("Bottom: padding 16 + safe area 34");
    expect(exists("safe-inset-left")).toBe(false);
  });

  it("shows the toggles alone when the layout data has no inset for the node", () => {
    mount({ raw: { ...frameRaw, safeArea: ["top"] } });
    expect(exists("safe-insets")).toBe(false);
    expect(control("check-safeArea.top").checked).toBe(true);
  });

  it("says when the toggles are ignored for want of a layout", () => {
    mount({ raw: { id: "card", type: "frame", safeArea: ["top"] } });
    expect(exists("safe-area-ignored")).toBe(true);
    mount({ raw: { ...frameRaw, safeArea: ["top"] } });
    expect(exists("safe-area-ignored")).toBe(false);
  });

  it("is offered for a frame and not for a group", () => {
    mount();
    expect(exists("check-safeArea.top")).toBe(true);
    mount({ key: "g", node: layoutNode("g", "group"), raw: { id: "g", type: "group" }, target: { screen: "login", node: "g", state: null } });
    expect(exists("check-safeArea.top")).toBe(false);
  });
});

describe("the Compare block", () => {
  installHarness();

  it("is the last section of the panel", () => {
    mount();
    const titles = [...root().querySelectorAll(".props-section h3")].map((node) => node.textContent);
    expect(titles[titles.length - 1]).toBe("Compare");
    mount({ key: "i", node: layoutNode("i", "frame"), raw: { id: "i", type: "instance", component: "button" }, target: { screen: "login", node: "i", state: null } });
    const instance = [...root().querySelectorAll(".props-section h3")].map((node) => node.textContent);
    expect(instance[instance.length - 1]).toBe("Compare");
  });

  it("writes the ignore key by its dotted path whether or not the object exists", async () => {
    mount();
    expect(root().querySelector('label[for="' + control("check-compare.ignore").id + '"]')?.textContent).toBe("Ignore when comparing a build");
    await toggle("check-compare.ignore", true);
    expect(batchAt(0)).toEqual([setOp("card", { "compare.ignore": true })]);
    expect(labelAt(0)).toBe("change compare setting of card");
    mount({ raw: { ...frameRaw, compare: { size: 3 } } });
    await toggle("check-compare.ignore", true);
    expect(batchAt(1)).toEqual([setOp("card", { "compare.ignore": true })]);
  });

  it("removes the compare object in the same send when ignore is the last field turned off", async () => {
    mount({ raw: { ...frameRaw, compare: { ignore: true } } });
    await toggle("check-compare.ignore", false);
    expect(batchAt(0)).toEqual([unsetOp("card", ["compare"])]);
    expect(labelAt(0)).toBe("remove compare options of card");
    mount({ raw: { ...frameRaw, compare: { ignore: true, size: 3 } } });
    await toggle("check-compare.ignore", false);
    expect(batchAt(1)).toEqual([unsetOp("card", ["compare.ignore"])]);
  });

  it("offers a number field for every tolerance and writes it by its dotted path", async () => {
    mount();
    for (const [key] of COMPARE_TOLERANCES) expect(exists(`input-compare.${key}`)).toBe(true);
    await commitText("input-compare.colorDeltaE", "5");
    expect(batchAt(0)).toEqual([setOp("card", { "compare.colorDeltaE": 5 })]);
    expect(labelAt(0)).toBe("change color tolerance of card");
    mount({ raw: { ...frameRaw, compare: { colorDeltaE: 5 } } });
    await commitText("input-compare.position", "1.5");
    expect(batchAt(1)).toEqual([setOp("card", { "compare.position": 1.5 })]);
    expect(labelAt(1)).toBe("change position tolerance of card");
  });

  it("removes only the key when other fields remain and the whole object when it was the last", async () => {
    mount({ raw: { ...frameRaw, compare: { size: 3, fontSize: 1 } } });
    await commitText("input-compare.size", "");
    expect(batchAt(0)).toEqual([unsetOp("card", ["compare.size"])]);
    expect(labelAt(0)).toBe("reset size tolerance of card");
    mount({ raw: { ...frameRaw, compare: { fontSize: 1 } } });
    await commitText("input-compare.fontSize", "");
    expect(batchAt(1)).toEqual([unsetOp("card", ["compare"])]);
    expect(labelAt(1)).toBe("remove compare options of card");
    mount({ raw: { ...frameRaw, compare: { ignore: false, size: 3 } } });
    await commitText("input-compare.size", "");
    expect(batchAt(2)).toEqual([unsetOp("card", ["compare"])]);
    mount({ raw: { ...frameRaw, compare: { ignore: true, size: 3 } } });
    await click("reset-compare.size");
    expect(batchAt(3)).toEqual([unsetOp("card", ["compare.size"])]);
  });

  it("refuses a negative tolerance in the form", async () => {
    mount();
    await commitText("input-compare.size", "-1");
    expect(send).not.toHaveBeenCalled();
    expect(exists("error-compare.size")).toBe(true);
  });

  it("shows the imported mark and removes it with one op and the label of a review", async () => {
    mount({ raw: { ...frameRaw, imported: "sampled" } });
    expect(exists("imported-note")).toBe(true);
    expect(control<HTMLElement>("imported-note").textContent).toMatch(/imported from sampled values/i);
    expect(control<HTMLElement>("mark-reviewed").textContent).toBe("Mark as reviewed");
    await click("mark-reviewed");
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([unsetOp("card", ["imported"])]);
    expect(labelAt(0)).toBe("mark card as reviewed");
  });

  it("shows nothing about the mark on a node that is not imported", () => {
    mount();
    expect(exists("imported-note")).toBe(false);
    expect(exists("mark-reviewed")).toBe(false);
  });

  it("keeps the words of the review in step with the validator warning", () => {
    const source = modelSource("validate.rs");
    expect(source).toContain("was imported from sampled values");
    expect(source).toContain("check the node against the running app, then remove \\\"imported\\\"");
    mount({ raw: { ...frameRaw, imported: "sampled" } });
    const note = control<HTMLElement>("imported-note").textContent!.toLowerCase();
    expect(note).toContain("imported from sampled values");
    expect(note).toContain("against the running app");
    expect(note).toContain("reviewed");
  });
});

describe("the off screen badge", () => {
  it("says what it means for comparing in its title and in text for a screen reader", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(OffscreenBadge, { testid: "badge" }), host);
    const badge = host.querySelector('[data-testid="badge"]')!;
    expect(badge.getAttribute("title")).toBe(OFFSCREEN_TITLE);
    expect(OFFSCREEN_TITLE).toBe("Scrolled out of view inside its scrolling parent at this offset. Not expected in a build when comparing.");
    expect(badge.textContent).toContain("scrolled out");
    expect(badge.textContent).not.toContain("off screen");
    expect(badge.querySelector(".sr-only")?.textContent).toBe(OFFSCREEN_TITLE);
    render(null, host);
    host.remove();
  });
});

describe("writes inferred from equal sides", () => {
  installHarness();
  const refusal = "Changed by another writer. Your edit was not applied.";
  const uneven = { ...frameRaw, layout: { ...frameRaw.layout, padding: [24, 24, 40, 24] } };

  it("padding typed into the inferred link is refused when the view has an uneven side, and the message shows under that side", async () => {
    mount({ view: uneven });
    await commitText("input-layout.padding.0", "12");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-layout.padding.0").textContent).toContain(refusal);
  });

  it("padding writes all four once the person pressed Link, whatever the view holds", async () => {
    mount({ view: uneven });
    await click("padding-link");
    await click("padding-link");
    expect(control<HTMLElement>("padding-link").getAttribute("aria-pressed")).toBe("true");
    await commitText("input-layout.padding.0", "12");
    expect(batchAt(0)).toEqual([setOp("card", { "layout.padding": [12, 12, 12, 12] })]);
  });

  it("padding writes all four while the view is still even", async () => {
    mount();
    await commitText("input-layout.padding.0", "12");
    expect(batchAt(0)).toEqual([setOp("card", { "layout.padding": [12, 12, 12, 12] })]);
  });

  it("the uniform radius is refused when the view holds uneven corners and written when it does not", async () => {
    mount({ raw: { ...frameRaw, radius: 12 }, view: { ...frameRaw, radius: [12, 12, 16, 12] } });
    await commitText("input-radius", "6");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-radius").textContent).toContain(refusal);
    mount({ key: "even", raw: { ...frameRaw, radius: 12 }, target: { screen: "login", node: "even", state: null } });
    await commitText("input-radius", "6");
    expect(batchAt(0)).toEqual([setOp("even", { radius: 6 })]);
  });
});

describe("a refused removal of an effect", () => {
  installHarness();
  const shadow = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };

  it("shows its message where the effect is, as an alert, and clears it on the next action on that effect", async () => {
    vi.mocked(sendPlan).mockResolvedValueOnce({ ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." });
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    const alert = control<HTMLElement>("error-effects.0");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain("Changed by another writer");
    control<HTMLElement>("effect-item").dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    expect(exists("error-effects.0")).toBe(false);
  });
});

describe("a refusal anchored to its section", () => {
  installHarness();
  const refusal = { ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." } as const;
  const shadow = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };
  const gradient = { type: "linear", angle: 0, stops: [{ at: 0, color: "#000000" }, { at: 1, color: "#FFFFFF" }] };
  const refuseNext = () => vi.mocked(sendPlan).mockResolvedValueOnce(refusal);

  it("a solid colour refused after the fill became a gradient shows at the top of Fill", async () => {
    refuseNext();
    mount({ raw: { ...frameRaw, fill: "#FF0000" } });
    await commitText("input-fill", "#00FF00");
    expect(exists("error-fill")).toBe(true);
    expect(exists("section-error-fill")).toBe(false);
    mount({ raw: { ...frameRaw, fill: gradient } });
    await wait();
    expect(exists("input-fill")).toBe(false);
    const alert = control<HTMLElement>("section-error-fill");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain("Changed by another writer");
  });

  it("Add stop refused after the fill became solid shows at the top of Fill", async () => {
    refuseNext();
    mount({ raw: { ...frameRaw, fill: gradient } });
    await click("add-stop");
    mount({ raw: { ...frameRaw, fill: "#123456" } });
    await wait();
    expect(exists("add-stop")).toBe(false);
    expect(control<HTMLElement>("section-error-fill").textContent).toContain("Changed by another writer");
  });

  it("Remove effect refused after the effect was removed shows at the top of Effects", async () => {
    refuseNext();
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    mount({ raw: { ...frameRaw } });
    await wait();
    expect(exists("remove-effect-0")).toBe(false);
    expect(control<HTMLElement>("section-error-effects").textContent).toContain("Changed by another writer");
  });

  it("shows at the field while the field exists and not twice", async () => {
    refuseNext();
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    expect(exists("error-effects.0")).toBe(true);
    expect(exists("section-error-effects")).toBe(false);
  });

  it("is kept by Tab, focus moves and arrow keys, and cleared by a typed character, a commit or another selection", async () => {
    const refuseAgain = async () => {
      refuseNext();
      await click("remove-effect-0");
      mount({ raw: { ...frameRaw } });
      await wait();
      mount({ raw: { ...frameRaw, effects: [shadow] } });
      await wait();
    };
    refuseNext();
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    const field = control("input-effects.0.x");
    field.focus();
    await key(field, "Tab");
    await key(field, "ArrowRight");
    field.dispatchEvent(new Event("focusout", { bubbles: true }));
    await wait();
    expect(exists("error-effects.0")).toBe(true);
    await type("input-effects.0.x", "3");
    expect(exists("error-effects.0")).toBe(false);
    await refuseAgain();
    await click("remove-effect-0");
    expect(exists("error-effects.0")).toBe(false);
    expect(exists("section-error-effects")).toBe(false);
    refuseNext();
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    mount({ key: "other", raw: { ...frameRaw, effects: [shadow] }, target: { screen: "login", node: "other", state: null } });
    await wait();
    expect(exists("error-effects.0")).toBe(false);
    expect(exists("section-error-effects")).toBe(false);
  });
});
