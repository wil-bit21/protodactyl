import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Plan, SendResult, View } from "../../src/ops";
import { cancelPreview, preview, send, sendPlan, view } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { rendererRev } from "../../src/session";
import { openTokens, resetStore, select, viewDir } from "../../src/store";
import { TokenGroups, Tokens } from "../../src/panels/Tokens";
import {
  aliasOf,
  cellEditText,
  layerCount,
  parseCell,
  planAddLayer,
  planAddToken,
  planCell,
  readTokens,
  removeBatch,
  renameBatch,
  setCell,
} from "../../src/panels/tokens-model";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const shadowLayer = { color: "#00000033", offsetX: 0, offsetY: 4, blur: 8, spread: 0 };

function fileOf(): Record<string, any> {
  return {
    $modes: ["light", "dark"],
    color: {
      $type: "color",
      primary: { $value: { light: "#2563EB", dark: "#60A5FA" } },
      surface: { $value: "#FFFFFF" },
      brand: { $value: "{color.primary}" },
    },
    space: {
      md: { $type: "dimension", $value: 16 },
      lg: { $type: "dimension", $value: { light: 24, dark: 28 } },
    },
    type: {
      body: { $type: "typography", $value: { fontFamily: "Inter", fontSize: 16, fontWeight: 400, lineHeight: 24 } },
    },
    elevation: {
      md: { $type: "shadow", $value: [shadowLayer, { ...shadowLayer, offsetY: 8 }] },
      sm: { $type: "shadow", $value: shadowLayer },
    },
  };
}

function viewOf(file: unknown): View {
  return { file: (path) => (path === "tokens.json" ? file : null), node: () => null };
}

describe("reading tokens", () => {
  it("lists every token with its kind, one value per mode, and marks a single value", () => {
    const table = readTokens(fileOf());
    expect(table.modes).toEqual(["light", "dark"]);
    const rows = Object.fromEntries(table.rows.map((row) => [row.path, row]));
    expect(Object.keys(rows)).toEqual(["color.primary", "color.surface", "color.brand", "space.md", "space.lg", "type.body", "elevation.md", "elevation.sm"]);
    expect(rows["color.primary"]).toMatchObject({ kind: "color", single: false, values: { light: "#2563EB", dark: "#60A5FA" }, group: "color", name: "primary" });
    expect(rows["color.surface"]).toMatchObject({ kind: "color", single: true, values: { light: "#FFFFFF", dark: "#FFFFFF" } });
    expect(rows["space.md"].values).toEqual({ light: 16, dark: 16 });
    expect(rows["space.lg"].values).toEqual({ light: 24, dark: 28 });
  });

  it("reads a project with no modes as one column", () => {
    const table = readTokens({ $modes: [], space: { md: { $type: "dimension", $value: 16 } } });
    expect(table.modes).toEqual([]);
    expect(table.rows[0].values).toEqual({ "": 16 });
  });

  it("builds the group tree with counts", () => {
    const groups = readTokens(fileOf()).groups;
    expect(groups.map((group) => [group.path, group.count])).toEqual([
      ["color", 3],
      ["space", 2],
      ["type", 1],
      ["elevation", 2],
    ]);
  });

  it("knows an alias and the token it names", () => {
    expect(aliasOf("{color.primary}")).toBe("color.primary");
    expect(aliasOf("#FFFFFF")).toBeNull();
    expect(aliasOf(16)).toBeNull();
  });

  it("counts shadow layers", () => {
    expect(layerCount(shadowLayer)).toBe(1);
    expect(layerCount([shadowLayer, shadowLayer])).toBe(2);
    expect(layerCount("{elevation.md}")).toBe(0);
  });

  it("edits a number as text, a colour as text and an object as JSON", () => {
    expect(cellEditText("dimension", 16)).toBe("16");
    expect(cellEditText("color", "#FFFFFF")).toBe("#FFFFFF");
    expect(cellEditText("shadow", shadowLayer)).toBe(JSON.stringify(shadowLayer, null, 2));
  });
});

describe("parsing a typed value", () => {
  it("reads numbers for dimension, number and duration, and passes an alias through", () => {
    expect(parseCell("dimension", "24")).toEqual({ value: 24 });
    expect(parseCell("number", " 1.5 ")).toEqual({ value: 1.5 });
    expect(parseCell("duration", "200")).toEqual({ value: 200 });
    expect(parseCell("dimension", "{space.md}")).toEqual({ value: "{space.md}" });
    expect(parseCell("dimension", "abc")).toEqual({ error: "Enter a number or a reference like {space.md}." });
    expect(parseCell("dimension", "")).toEqual({ error: "Enter a value." });
  });

  it("keeps text for colours and font families, a number or text for a weight", () => {
    expect(parseCell("color", "#112233")).toEqual({ value: "#112233" });
    expect(parseCell("fontFamily", "Inter")).toEqual({ value: "Inter" });
    expect(parseCell("fontWeight", "700")).toEqual({ value: 700 });
    expect(parseCell("fontWeight", "bold")).toEqual({ value: "bold" });
  });

  it("reads JSON for typography and shadow, and an alias for either", () => {
    expect(parseCell("shadow", JSON.stringify(shadowLayer))).toEqual({ value: shadowLayer });
    expect(parseCell("shadow", "[1]")).toEqual({ value: [1] });
    expect(parseCell("typography", "{elevation.md}")).toEqual({ value: "{elevation.md}" });
    expect(parseCell("shadow", "{oops")).toEqual({ error: "This is not valid JSON." });
  });
});

describe("token gestures that are deltas", () => {
  it("changes one mode of one token", () => {
    expect(setCell("color.primary", "dark", "#112233")).toEqual({
      batch: [{ op: "token.set", path: "color.primary", value: "#112233", mode: "dark" }],
      label: "change color.primary in dark",
    });
  });

  it("changes a token of a project with no modes without a mode", () => {
    expect(setCell("space.md", "", 20)).toEqual({
      batch: [{ op: "token.set", path: "space.md", value: 20 }],
      label: "change space.md",
    });
  });

  it("renames and removes", () => {
    expect(renameBatch("color.primary", "color.brand-blue")).toEqual({
      batch: [{ op: "token.rename", from: "color.primary", to: "color.brand-blue" }],
      label: "rename token color.primary to color.brand-blue",
    });
    expect(removeBatch("space.md")).toEqual({
      batch: [{ op: "token.rm", path: "space.md" }],
      label: "remove token space.md",
    });
  });
});

describe("token plans", () => {
  it("adds a token with its type, whole, in no mode", () => {
    expect(planAddToken("space.xl", "dimension", 32)(viewOf(fileOf()))).toEqual({
      batch: [{ op: "token.set", path: "space.xl", value: 32, type: "dimension" }],
      label: "add token space.xl",
    });
  });

  it("refuses to add over a token that is already there, in the person's words", () => {
    expect(planAddToken("space.md", "dimension", 32)(viewOf(fileOf()))).toEqual({
      refused: "A token named space.md already exists.",
      label: "add token space.md",
    });
  });

  it("refuses with the standard sentence when the token appeared after the person looked", () => {
    const plan = planAddToken("space.xl", "dimension", 32);
    expect("batch" in plan(viewOf(fileOf()))).toBe(true);
    const later = fileOf();
    later.space.xl = { $type: "dimension", $value: 99 };
    expect(plan(viewOf(later))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "add token space.xl" });
  });

  it("adds a group's first token", () => {
    const outcome = planAddToken("motion.fast", "duration", 120)(viewOf(fileOf()));
    expect("batch" in outcome && outcome.batch[0]).toEqual({ op: "token.set", path: "motion.fast", value: 120, type: "duration" });
  });

  it("adds a shadow layer to the value as it is now", () => {
    const outcome = planAddLayer("elevation.md", "light")(viewOf(fileOf()));
    expect(outcome).toEqual({
      batch: [
        {
          op: "token.set",
          path: "elevation.md",
          mode: "light",
          value: [shadowLayer, { ...shadowLayer, offsetY: 8 }, shadowLayer],
        },
      ],
      label: "add shadow layer to elevation.md",
    });
  });

  it("turns a single-layer shadow into a list when a layer is added", () => {
    const outcome = planAddLayer("elevation.sm", "light")(viewOf(fileOf()));
    expect("batch" in outcome && outcome.batch[0].value).toEqual([shadowLayer, shadowLayer]);
  });

  it("refuses to add a layer when the shadow changed after the person looked, or is gone", () => {
    const plan = planAddLayer("elevation.md", "light");
    expect("batch" in plan(viewOf(fileOf()))).toBe(true);
    const changed = fileOf();
    changed.elevation.md.$value = [shadowLayer];
    expect(plan(viewOf(changed))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "add shadow layer to elevation.md" });
    expect(planAddLayer("elevation.nope", "light")(viewOf(fileOf()))).toEqual({
      refused: CHANGED_BY_ANOTHER,
      label: "add shadow layer to elevation.nope",
    });
  });
});

describe("a token cell edit is a plan on that token and mode", () => {
  it("writes one key of one mode when the token is in the view", () => {
    expect(planCell("color.primary", "dark", "#112233")(viewOf(fileOf()))).toEqual({
      batch: [{ op: "token.set", path: "color.primary", value: "#112233", mode: "dark" }],
      label: "change color.primary in dark",
    });
  });

  it("applies to the token as it is now and spares an agent's change to the other mode", () => {
    const changed = fileOf();
    changed.color.primary.$value = { light: "#000000", dark: "#60A5FA" };
    expect(planCell("color.primary", "dark", "#112233")(viewOf(changed))).toEqual({
      batch: [{ op: "token.set", path: "color.primary", value: "#112233", mode: "dark" }],
      label: "change color.primary in dark",
    });
  });

  it("omits the mode in a project with no modes", () => {
    const plain = { space: { md: { $type: "dimension", $value: 16 } } };
    expect(planCell("space.md", "", 20)(viewOf(plain))).toEqual({
      batch: [{ op: "token.set", path: "space.md", value: 20 }],
      label: "change space.md",
    });
  });

  it("refuses with the standard sentence when the token was renamed", () => {
    const renamed = fileOf();
    renamed.space.sm = renamed.space.md;
    delete renamed.space.md;
    expect(planCell("space.md", "light", 20)(viewOf(renamed))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "change space.md in light" });
  });

  it("refuses with the standard sentence when the token was deleted", () => {
    const deleted = fileOf();
    delete deleted.space.md;
    expect(planCell("space.md", "light", 20)(viewOf(deleted))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "change space.md in light" });
  });
});

describe("the tokens panel", () => {
  let host: HTMLElement;
  let file = fileOf();

  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const ok: SendResult = { ok: true, projectRev: "p", changed: [], fileRevs: {}, entry: null };
  const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
  const get = (testid: string) => {
    const found = find(testid);
    if (!found) throw new Error(`no ${testid}`);
    return found;
  };
  async function typeInto(testid: string, value: string) {
    const input = get(testid) as HTMLInputElement;
    input.focus();
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    return input;
  }
  async function press(element: Element, key: string) {
    element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    await wait();
  }
  async function click(testid: string) {
    get(testid).click();
    await wait();
  }

  beforeEach(() => {
    resetStore();
    file = fileOf();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(send).mockResolvedValue(ok);
    vi.mocked(view).mockImplementation(() => viewOf(file));
    vi.mocked(sendPlan).mockReset();
    vi.mocked(sendPlan).mockImplementation(async (plan: Plan): Promise<SendResult> => {
      const outcome = plan(viewOf(file));
      if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
      return (send as unknown as (batch: unknown, label: string) => Promise<SendResult>)(outcome.batch, outcome.label);
    });
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    rendererRev.value = "r1";
    render(h(Tokens, {}), host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("shows a column per mode and the same single value in each", () => {
    expect(get("token-head-light").textContent).toBe("light");
    expect(get("token-head-dark").textContent).toBe("dark");
    expect(get("token-cell-color.surface-light").textContent).toContain("#FFFFFF");
    expect(get("token-cell-color.surface-dark").textContent).toContain("#FFFFFF");
    expect(get("token-cell-color.primary-dark").textContent).toContain("#60A5FA");
  });

  it("draws a colour as a 12 px square with a border, and an alias as a chip", () => {
    const swatch = get("token-cell-color.primary-light").querySelector(".token-swatch") as HTMLElement;
    expect(swatch.style.background).not.toBe("");
    const chip = get("token-alias-color.brand-light");
    expect(chip.textContent).toBe("{color.primary}");
  });

  it("edits one mode with Enter, and sends a single token.set with that mode", async () => {
    await click("token-cell-color.primary-dark");
    const input = get("token-input-color.primary-dark") as HTMLInputElement;
    expect(input.value).toBe("#60A5FA");
    await typeInto("token-input-color.primary-dark", "#112233");
    await press(input, "Enter");
    expect(vi.mocked(send).mock.calls).toEqual([
      [[{ op: "token.set", path: "color.primary", value: "#112233", mode: "dark" }], "change color.primary in dark"],
    ]);
    expect(find("token-input-color.primary-dark")).toBeNull();
  });

  it("cancels an edit with Escape and sends nothing", async () => {
    await click("token-cell-color.primary-dark");
    const input = await typeInto("token-input-color.primary-dark", "#112233");
    await press(input, "Escape");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    expect(find("token-input-color.primary-dark")).toBeNull();
    expect(get("token-cell-color.primary-dark").textContent).toContain("#60A5FA");
  });

  it("sends nothing when the value did not change", async () => {
    await click("token-cell-space.md-light");
    const input = get("token-input-space.md-light");
    await press(input, "Enter");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
  });

  it("is reachable and editable from the keyboard alone", async () => {
    const cell = get("token-cell-space.md-light");
    cell.focus();
    expect(document.activeElement).toBe(cell);
    await press(cell, "Enter");
    const input = get("token-input-space.md-light") as HTMLInputElement;
    expect(document.activeElement).toBe(input);
    await typeInto("token-input-space.md-light", "20");
    await press(input, "Enter");
    expect(vi.mocked(send).mock.calls[0]).toEqual([[{ op: "token.set", path: "space.md", value: 20, mode: "light" }], "change space.md in light"]);
  });

  it("shows a number error under the cell and sends nothing", async () => {
    await click("token-cell-space.md-light");
    const input = await typeInto("token-input-space.md-light", "abc");
    await press(input, "Enter");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    expect(get("token-alert-space.md-light").textContent).toContain("Enter a number or a reference like {space.md}.");
    expect(get("token-alert-space.md-light").getAttribute("role")).toBe("alert");
  });

  it("shows the server's message and hint under the cell, and clears them at the next typed character", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message: "invalid value", code: "INVALID_VALUE", hint: "use a hex colour", details: null });
    await click("token-cell-color.primary-dark");
    const input = await typeInto("token-input-color.primary-dark", "nope");
    await press(input, "Enter");
    const alert = get("token-alert-color.primary-dark");
    expect(alert.textContent).toContain("invalid value");
    expect(alert.textContent).toContain("use a hex colour");
    expect(alert.getAttribute("role")).toBe("alert");
    await typeInto("token-input-color.primary-dark", "nopee");
    expect(find("token-alert-color.primary-dark")).toBeNull();
  });

  it("refuses the edit of a token an agent renamed, under the cell, and writes nothing", async () => {
    await click("token-cell-space.md-light");
    const input = await typeInto("token-input-space.md-light", "20");
    file.space.sm = file.space.md;
    delete file.space.md;
    await press(input, "Enter");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    const alert = get("token-alert-space.sm-light");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain(CHANGED_BY_ANOTHER);
    expect(find("token-row-space.md")).toBeNull();
    expect(find("token-table-alert")).toBeNull();
  });

  it("puts the sentence on the row the renamed token now has, with no second row for the old name", async () => {
    await click("token-cell-space.md-light");
    const input = await typeInto("token-input-space.md-light", "20");
    file.space.xs = file.space.md;
    delete file.space.md;
    await press(input, "Enter");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    expect(get("token-alert-space.xs-light").textContent).toContain(CHANGED_BY_ANOTHER);
    expect(find("token-row-space.md")).toBeNull();
    expect(host.querySelectorAll('[data-testid^="token-row-space."]')).toHaveLength(Object.keys(file.space).length);
  });

  it("refuses the edit of a token an agent deleted, under the cell, and writes nothing", async () => {
    await click("token-cell-color.primary-dark");
    const input = await typeInto("token-input-color.primary-dark", "#112233");
    delete file.color.primary;
    await press(input, "Enter");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    const alert = get("token-table-alert");
    expect(alert.textContent).toContain(CHANGED_BY_ANOTHER);
    expect(alert.getAttribute("role")).toBe("alert");
    expect(find("token-row-color.primary")).toBeNull();
    expect(host.querySelector('[data-testid="tokens-table"] thead')!.compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it.each([
    ["refused because the token is gone", { ok: false, conflict: true, currentRev: null, message: CHANGED_BY_ANOTHER }],
    ["accepted", { ok: true, projectRev: null, changed: [], fileRevs: {}, entry: null }],
  ])("leaves a second cell open when the first one's late reply is %s", async (_, reply) => {
    let answer: (result: SendResult) => void = () => undefined;
    vi.mocked(send).mockImplementationOnce(() => new Promise<SendResult>((resolve) => (answer = resolve)));
    await click("token-cell-color.primary-dark");
    await press(await typeInto("token-input-color.primary-dark", "#112233"), "Enter");
    await click("token-cell-space.md-light");
    await typeInto("token-input-space.md-light", "20");
    if (!reply.ok) delete file.color.primary;
    answer(reply as SendResult);
    await wait();
    rendererRev.value = "after the late reply";
    await wait();
    expect((get("token-input-space.md-light") as HTMLInputElement).value).toBe("20");
    expect(document.activeElement).toBe(get("token-input-space.md-light"));
  });

  it("gives every cell the whole value as its title", () => {
    expect(get("token-cell-color.primary-dark").getAttribute("title")).toBe("#60A5FA");
    expect(get("token-cell-type.body-light").getAttribute("title")).toContain("Inter");
    expect(get("token-cell-type.body-light").getAttribute("title")).toContain("lineHeight");
  });

  it("keeps an alert when focus moves and clears it when the selection changes", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message: "bad", code: "INVALID_VALUE", hint: null, details: null });
    await click("token-cell-color.primary-dark");
    const input = await typeInto("token-input-color.primary-dark", "nope");
    await press(input, "Enter");
    get("token-cell-space.md-light").focus();
    await wait();
    expect(find("token-alert-color.primary-dark")).not.toBeNull();
    select({ screen: "login", node: "title" });
    await wait();
    expect(find("token-alert-color.primary-dark")).toBeNull();
  });

  it("renames a token and sends token.rename", async () => {
    await click("token-rename-color.primary");
    const input = get("token-rename-input-color.primary") as HTMLInputElement;
    expect(input.value).toBe("color.primary");
    await typeInto("token-rename-input-color.primary", "color.brand-blue");
    await press(input, "Enter");
    expect(vi.mocked(send).mock.calls).toEqual([
      [[{ op: "token.rename", from: "color.primary", to: "color.brand-blue" }], "rename token color.primary to color.brand-blue"],
    ]);
  });

  it("deletes a token and sends token.rm", async () => {
    await click("token-delete-space.md");
    expect(vi.mocked(send).mock.calls).toEqual([[[{ op: "token.rm", path: "space.md" }], "remove token space.md"]]);
  });

  it("lists the references in a popover when the server refuses a delete as REFERENCED", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: 'token "color.primary" is still referenced',
      code: "REFERENCED",
      hint: "change or remove the references first",
      details: { references: ["screens/login.json: submit.fill", "components/button.json: base.fill"] },
    });
    await click("token-delete-color.primary");
    const popover = get("token-refs");
    expect(popover.getAttribute("role")).toBe("alert");
    expect(popover.textContent).toContain('The token "color.primary" is still used by:');
    expect(popover.textContent).not.toContain("--");
    expect([...popover.querySelectorAll("li .ref-words")].map((item) => item.textContent)).toEqual(['Screen login: node "submit", fill', 'Component button: node "base", fill']);
  });

  it("adds a token through the form with its type and value", async () => {
    await typeInto("token-add-path", "space.xl");
    const type = get("token-add-type") as HTMLSelectElement;
    type.value = "dimension";
    type.dispatchEvent(new Event("change", { bubbles: true }));
    await typeInto("token-add-value", "32");
    await click("token-add-submit");
    expect(vi.mocked(send).mock.calls).toEqual([[[{ op: "token.set", path: "space.xl", value: 32, type: "dimension" }], "add token space.xl"]]);
  });

  it("refuses to add a token that already exists and says so at the form", async () => {
    await typeInto("token-add-path", "space.md");
    const type = get("token-add-type") as HTMLSelectElement;
    type.value = "dimension";
    type.dispatchEvent(new Event("change", { bubbles: true }));
    await typeInto("token-add-value", "32");
    await click("token-add-submit");
    expect(vi.mocked(send)).not.toHaveBeenCalled();
    expect(get("token-add-alert").textContent).toContain("A token named space.md already exists.");
  });

  it("shows the layer count of a shadow and adds a layer", async () => {
    expect(get("token-layers-elevation.md-light").textContent).toBe("2 layers");
    expect(get("token-layers-elevation.sm-light").textContent).toBe("1 layer");
    await click("token-add-layer-elevation.md-light");
    expect(vi.mocked(send).mock.calls[0][1]).toBe("add shadow layer to elevation.md");
  });

  it("edits a shadow as JSON and sends it whole for that mode", async () => {
    await click("token-cell-elevation.sm-dark");
    const input = get("token-input-elevation.sm-dark") as HTMLTextAreaElement;
    expect(JSON.parse(input.value)).toEqual(shadowLayer);
    await typeInto("token-input-elevation.sm-dark", JSON.stringify({ ...shadowLayer, blur: 16 }));
    await press(input, "Enter");
    expect(vi.mocked(send).mock.calls).toEqual([
      [[{ op: "token.set", path: "elevation.sm", value: { ...shadowLayer, blur: 16 }, mode: "dark" }], "change elevation.sm in dark"],
    ]);
  });

  it("follows the project when the file changes under it", async () => {
    file.color.primary.$value.dark = "#000001";
    rendererRev.value = "r2";
    await wait();
    expect(get("token-cell-color.primary-dark").textContent).toContain("#000001");
  });

  it("marks the token the view points at", async () => {
    openTokens("space.md");
    await wait();
    expect(viewDir.value).toBe("space.md");
    expect(get("token-row-space.md").getAttribute("aria-current")).toBe("true");
    expect(get("token-row-space.lg").getAttribute("aria-current")).toBeNull();
  });
});

describe("the group tree", () => {
  let host: HTMLElement;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(view).mockImplementation(() => viewOf(fileOf()));
    rendererRev.value = "r1";
    render(h(TokenGroups, {}), host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("lists the groups and opens the table at the chosen one", async () => {
    const rows = [...host.querySelectorAll('[data-testid^="token-group-"]')].map((row) => row.getAttribute("data-testid"));
    expect(rows).toEqual(["token-group-color", "token-group-space", "token-group-type", "token-group-elevation"]);
    (host.querySelector('[data-testid="token-group-space"]') as HTMLElement).click();
    await wait();
    expect(viewDir.value).toBe("space");
  });
});
