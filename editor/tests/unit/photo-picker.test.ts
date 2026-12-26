import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PhotoPage } from "../../src/api";
import { photos } from "../../src/api";
import { setAssetPath } from "../../src/edit-target";
import { PHOTO_DEBOUNCE_MS, PhotoPicker } from "../../src/panels/PhotoPicker";
import { describePhoto, photoKeyOf, replaceWithPhoto, unknownPhoto } from "../../src/panels/photo-model";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { problemsState, resetProblems } from "../../src/shell/problems";
import { planAddPhoto } from "../../src/tools/photo";
import { batchAt, choose, click, commitText, control, exists, frameRaw, installHarness, layoutNode, mount, sent, setOp } from "./panel-harness";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());
vi.mock("../../src/renderer", () => ({ renderer: { ready: () => false, refreshAsset: vi.fn(async () => {}) } }));

const hit = (id: string, title: string, author = "Ocdp") => ({
  id,
  category: id.split("-")[0],
  title,
  tags: ["bowl"],
  src: `photo:${id}`,
  url: `/api/files/.protodactyl/photos/${id}.webp`,
  author,
  licence: "CC0 1.0 Universal",
});

const PAGE: PhotoPage = {
  categories: [
    { name: "food", count: 2 },
    { name: "nature", count: 1 },
  ],
  results: [hit("food-01", "Bowl of shio ramen"), hit("food-02", "Miso ramen", "Andy Li"), hit("nature-01", "Lake")],
};

type Load = (query: { q: string; category: string }, signal: AbortSignal) => Promise<PhotoPage>;

describe("the photo picker", () => {
  let host: HTMLElement;
  let picked: string[];
  let closed: number;
  let load: ReturnType<typeof vi.fn<Load>>;
  const find = <T extends HTMLElement = HTMLElement>(testid: string) => host.querySelector(`[data-testid="${testid}"]`) as T | null;
  const tiles = () => [...host.querySelectorAll<HTMLElement>('[data-testid^="photo-tile-"]')].map((tile) => tile.dataset.testid);
  const press = (element: Element, key: string) => {
    const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
    return act(() => {
      element.dispatchEvent(event);
    });
  };
  const flush = (ms = 0) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });

  beforeEach(async () => {
    vi.useFakeTimers();
    picked = [];
    closed = 0;
    load = vi.fn<Load>(async ({ q, category }) => ({
      ...PAGE,
      results: PAGE.results.filter((entry) => (!category || entry.category === category) && entry.title.toLowerCase().includes(q)),
    }));
    host = document.createElement("div");
    document.body.appendChild(host);
    await act(() => {
      render(h(PhotoPicker, { current: "food-02", onPick: (src: string) => picked.push(src), onClose: () => (closed += 1), load }), host);
    });
    await flush();
  });

  afterEach(() => {
    render(null, host);
    host.remove();
    vi.useRealTimers();
  });

  it("photo_picker_returns_pinned_src", async () => {
    await act(() => find("photo-tile-food-01")!.click());
    expect(picked).toEqual(["photo:food-01"]);
  });

  it("is a titled modal dialog with counted categories, no bare category choice, and titled thumbnails", () => {
    const dialog = find("photo-picker")!;
    expect(dialog.getAttribute("role")).toBe("dialog");
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.textContent).toContain("Choose a photo");
    const options = [...find<HTMLSelectElement>("photo-picker-category")!.options].map((option) => [option.value, option.textContent]);
    expect(options).toEqual([
      ["", "All categories (3)"],
      ["food", "Food (2)"],
      ["nature", "Nature (1)"],
    ]);
    const image = find("photo-tile-food-01")!.querySelector("img")!;
    expect(image.getAttribute("alt")).toBe("Bowl of shio ramen");
    expect(image.getAttribute("src")).toBe("/api/files/.protodactyl/photos/food-01.webp");
    expect(find("photo-tile-food-02")!.getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(find("photo-picker-search"));
  });

  it("names the author and licence of the photo under the pointer or the focus, and always the public domain line", async () => {
    const credit = () => find("photo-picker-credit")!.textContent;
    expect(find("photo-picker-licence")!.textContent).toBe("All photos are public domain (CC0)");
    await act(() => {
      find("photo-tile-food-02")!.dispatchEvent(new PointerEvent("pointerenter"));
    });
    expect(credit()).toBe("Miso ramen \u00b7 Andy Li \u00b7 CC0 1.0 Universal");
    await act(() => find("photo-tile-food-01")!.focus());
    expect(credit()).toBe("Bowl of shio ramen \u00b7 Ocdp \u00b7 CC0 1.0 Universal");
  });

  it("filters by category at once and by words after a pause, in one request", async () => {
    const select = find<HTMLSelectElement>("photo-picker-category")!;
    await act(() => {
      select.value = "nature";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await flush();
    expect(tiles()).toEqual(["photo-tile-nature-01"]);
    const calls = load.mock.calls.length;
    const search = find<HTMLInputElement>("photo-picker-search")!;
    for (const text of ["l", "la", "zebra"]) {
      await act(() => {
        search.value = text;
        search.dispatchEvent(new Event("input", { bubbles: true }));
      });
    }
    expect(load.mock.calls.length).toBe(calls);
    await flush(PHOTO_DEBOUNCE_MS);
    await flush();
    expect(load.mock.calls.length).toBe(calls + 1);
    expect(load.mock.calls[calls][0]).toEqual({ q: "zebra", category: "nature" });
    expect(tiles()).toEqual([]);
    expect(find("photo-picker-status")!.textContent).toContain('No photo matches "zebra"');
  });

  it("moves through the grid with the arrow keys from the search box and closes on Escape", async () => {
    await press(find("photo-picker-search")!, "ArrowDown");
    expect(document.activeElement).toBe(find("photo-tile-food-01"));
    await press(document.activeElement!, "ArrowRight");
    expect(document.activeElement).toBe(find("photo-tile-food-02"));
    await press(document.activeElement!, "End");
    expect(document.activeElement).toBe(find("photo-tile-nature-01"));
    await press(document.activeElement!, "Home");
    await press(document.activeElement!, "ArrowUp");
    expect(document.activeElement).toBe(find("photo-picker-search"));
    await press(find("photo-picker-search")!, "Escape");
    expect(closed).toBe(1);
  });

  it("keeps its keys and its wheel from the canvas under it", async () => {
    const seen: string[] = [];
    const record = (event: Event) => seen.push(event.type);
    for (const type of ["keydown", "wheel", "pointerdown", "click"]) document.body.addEventListener(type, record);
    await press(find("photo-tile-food-01")!, "r");
    find("photo-tile-food-01")!.dispatchEvent(new WheelEvent("wheel", { bubbles: true }));
    find("photo-picker")!.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    find("photo-picker")!.dispatchEvent(new Event("click", { bubbles: true }));
    for (const type of ["keydown", "wheel", "pointerdown", "click"]) document.body.removeEventListener(type, record);
    expect(seen).toEqual([]);
    expect(closed).toBe(0);
    await act(() => find("photo-picker-scrim")!.click());
    expect(closed).toBe(1);
  });

  it("says when the photos cannot be loaded", async () => {
    load.mockRejectedValueOnce(new Error("down"));
    const select = find<HTMLSelectElement>("photo-picker-category")!;
    await act(() => {
      select.value = "food";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await flush();
    expect(find("photo-picker-status")!.textContent).toContain("Could not load photos.");
    const calls = load.mock.calls.length;
    await act(() => find("photo-picker-retry")!.click());
    await flush();
    expect(load.mock.calls.length).toBe(calls + 1);
    expect(tiles()).toEqual(["photo-tile-food-01", "photo-tile-food-02"]);
    expect(find("photo-picker-retry")).toBeNull();
    expect(find("photo-picker")!.contains(document.activeElement)).toBe(true);
  });

  it("waits 200 ms after the last letter before it searches", async () => {
    const calls = load.mock.calls.length;
    const search = find<HTMLInputElement>("photo-picker-search")!;
    const type = (value: string) =>
      act(() => {
        search.value = value;
        search.dispatchEvent(new Event("input", { bubbles: true }));
      });
    await type("mi");
    await flush(150);
    await type("miso");
    await flush(190);
    expect(load.mock.calls.length).toBe(calls);
    await flush(20);
    expect(load.mock.calls.length).toBe(calls + 1);
    expect(load.mock.calls[calls][0].q).toBe("miso");
  });

  it("names the category when no photo in it matches", async () => {
    const select = find<HTMLSelectElement>("photo-picker-category")!;
    const search = find<HTMLInputElement>("photo-picker-search")!;
    await act(() => {
      select.value = "nature";
      select.dispatchEvent(new Event("change", { bubbles: true }));
      search.value = "ramen";
      search.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await flush(PHOTO_DEBOUNCE_MS);
    await flush();
    expect(find("photo-picker-status")!.textContent).toContain('No photo matches "ramen" in Nature. Choose all categories');
  });

  it("keeps the focus when the focused photo leaves the list, and when its own text is clicked", async () => {
    const dialog = find("photo-picker")!;
    expect(dialog.getAttribute("tabindex")).toBe("-1");
    const search = find<HTMLInputElement>("photo-picker-search")!;
    await act(() => {
      search.value = "lake";
      search.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(() => find("photo-tile-food-01")!.focus());
    await flush(PHOTO_DEBOUNCE_MS);
    await flush();
    expect(tiles()).toEqual(["photo-tile-nature-01"]);
    expect(dialog.contains(document.activeElement)).toBe(true);
    await press(document.activeElement!, "Escape");
    expect(closed).toBe(1);
  });

  it("does not let Shift+Tab leave from the dialog itself", async () => {
    const dialog = find("photo-picker")!;
    dialog.focus();
    const event = new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true });
    await act(() => {
      dialog.dispatchEvent(event);
    });
    expect(event.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(find("photo-tile-nature-01"));
  });
});

describe("the photo list from the server", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("asks for the words and the category and refuses an answer without a list", async () => {
    const fetchMock = vi.fn(async (_url: string) => ({ ok: true, json: async () => PAGE }));
    vi.stubGlobal("fetch", fetchMock);
    expect(await photos({ q: "miso ramen", category: "food" })).toEqual(PAGE);
    expect(fetchMock.mock.calls[0][0]).toBe("/api/photos?q=miso+ramen&category=food&limit=500");
    await photos({ q: "", category: "" });
    expect(fetchMock.mock.calls[1][0]).toBe("/api/photos?limit=500");
    fetchMock.mockResolvedValueOnce({ ok: true, json: async () => ({}) as PhotoPage });
    await expect(photos({ q: "", category: "" })).rejects.toThrow("no list");
  });
});

describe("what the panel says about a photo source", () => {
  afterEach(resetProblems);

  it("gives the id and title, and the request when it was not pinned", () => {
    const photo = { id: "food-03", request: "photo:food/ramen", category: "food", title: "Tacos on a plate" };
    expect(describePhoto("photo:food/ramen", photo)).toEqual({ id: "food-03", title: "Tacos on a plate", request: "photo:food/ramen \u2192 food-03" });
    expect(describePhoto("photo:food-03", { ...photo, request: "photo:food-03" })).toEqual({ id: "food-03", title: "Tacos on a plate", request: null });
    expect(describePhoto("photo:food-03", { ...photo, id: "food-09", request: "photo:food/other" })).toBeNull();
    expect(describePhoto("photo:zzz/ramen", undefined)).toBeNull();
    expect(photoKeyOf("photo:food-03")).toBe(".protodactyl/photos/food-03.webp");
  });

  it("finds the server's message for exactly this source in this file", () => {
    const problem = {
      severity: "error" as const,
      code: "UNKNOWN_PHOTO",
      file: "screens/login.json",
      at: "card.src",
      message: 'unknown photo source "photo:zzz/ramen"',
      hint: "write photo:<id>",
    };
    expect(unknownPhoto([problem], "screens/login.json", "photo:zzz/ramen")).toEqual(problem);
    expect(unknownPhoto([problem], "screens/home.json", "photo:zzz/ramen")).toBeNull();
    expect(unknownPhoto([problem], "screens/login.json", "photo:zzz")).toBeNull();
    expect(unknownPhoto([{ ...problem, code: "ASSET_NOT_FOUND" }], "screens/login.json", "photo:zzz/ramen")).toBeNull();
  });
});

describe("the photo source in the panel", () => {
  installHarness();
  const shown = { id: "food-03", request: "photo:food/ramen", category: "food", title: "Tacos on a plate" };
  const imageNode = (src: string, extra: Record<string, unknown> = {}, view?: string) =>
    mount({
      node: layoutNode("card", "image", extra),
      raw: { id: "card", type: "image", src },
      view: view ? { id: "card", type: "image", src: view } : undefined,
    });

  beforeEach(() => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({ ok: true, json: async () => PAGE })),
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    resetProblems();
  });
  const pick = async (id: string) => {
    await vi.waitFor(() => control(`photo-tile-${id}`));
    await click(`photo-tile-${id}`);
  };

  it("shows the title, the id and the request that chose it", () => {
    imageNode("photo:food/ramen", { photo: shown });
    const line = control<HTMLElement>("source-photo-src").textContent;
    expect(line).toContain("Tacos on a plate");
    expect(line).toContain("photo:food/ramen \u2192 food-03");
  });

  it("replaces the source with the pinned photo and closes the picker", async () => {
    imageNode("photo:food/ramen", { photo: shown });
    await click("pick-photo-src");
    await pick("food-01");
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    expect(batchAt(0)).toEqual([setOp("card", { src: "photo:food-01" })]);
    expect(exists("photo-picker")).toBe(false);
  });

  it("is offered on a placeholder and on an image fill too", async () => {
    mount({ raw: { ...frameRaw, fill: { type: "image", src: "placeholder:ramen" } } });
    await click("pick-photo-fill.src");
    await pick("nature-01");
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    expect(batchAt(0)).toEqual([setOp("card", { "fill.src": "photo:nature-01" })]);
  });

  it("does not replace a source that changed after the picker opened", async () => {
    imageNode("photo:food/ramen", { photo: shown }, "photo:food-09");
    await click("pick-photo-src");
    await pick("food-01");
    await vi.waitFor(() => expect(control<HTMLElement>("props-image").textContent).toContain("Changed by another writer"));
    expect(sent()).toHaveLength(0);
  });

  it("shows the server's message and hint for a photo that does not exist", async () => {
    problemsState.value = {
      status: "ready",
      message: null,
      items: [{ severity: "error", code: "UNKNOWN_PHOTO", file: "screens/login.json", at: "card.src", message: 'unknown photo source "photo:zzz/ramen"', hint: "write photo:<id>" }],
    };
    imageNode("photo:zzz/ramen");
    const alert = control<HTMLElement>("photo-problem-src");
    expect(alert.textContent).toContain('unknown photo source "photo:zzz/ramen"');
    expect(alert.textContent).toContain("write photo:<id>");
  });

  it("does not let an asset path replace a photo other than the one the panel showed", async () => {
    imageNode("photo:food-01", {}, "photo:food-02");
    await choose("select-src.kind", "asset");
    await commitText("input-src", "images/b.png");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("props-image").textContent).toContain("Changed by another writer");
    imageNode("photo:food-01", {}, "photo:food-01");
    await commitText("input-src", "images/c.png");
    expect(batchAt(0)).toEqual([setOp("card", { src: "images/c.png" })]);
  });
});

describe("the changes a photo makes", () => {
  it("also replaces the person's own last pick that the page does not show yet, and nothing else", () => {
    const image = { id: "card", type: "image", src: "photo:food-02" };
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-03", "photo:food-02")(image)).toEqual([{ kind: "set", field: "src", value: "photo:food-03" }]);
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-01", "photo:food-02")(image)).toEqual([{ kind: "set", field: "src", value: "photo:food-01" }]);
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-02", "photo:food-02")(image)).toEqual([]);
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-03", "photo:food-09")(image)).toEqual({ refused: CHANGED_BY_ANOTHER });
  });

  it("replaces only the source the person saw", () => {
    const image = { id: "card", type: "image", src: "photo:food-01" };
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-02")(image)).toEqual([{ kind: "set", field: "src", value: "photo:food-02" }]);
    expect(replaceWithPhoto("src", "photo:food-01", "photo:food-01")(image)).toEqual([]);
    expect(replaceWithPhoto("src", "images/a.png", "photo:food-02")(image)).toEqual({ refused: CHANGED_BY_ANOTHER });
    expect(replaceWithPhoto("fill.src", "photo:food-01", "photo:food-02")({ id: "card", fill: "#FF0000" })).toEqual({ refused: CHANGED_BY_ANOTHER });
    expect(setAssetPath("src", "images/a.png", "photo:food-01")(image)).toEqual([{ kind: "set", field: "src", value: "images/a.png" }]);
    expect(setAssetPath("src", "images/a.png", "photo:food-02")(image)).toEqual({ refused: CHANGED_BY_ANOTHER });
  });

  it("inserts a rounded 160 by 120 image with one label", () => {
    const root = { id: "root", type: "frame", layout: { mode: "column" }, children: [] };
    const view = { file: () => ({ id: "login", root }), node: () => null };
    const created = { id: null as string | null };
    expect(planAddPhoto({ screen: "login", node: "root", state: null }, { parent: "root", src: "photo:food-01", created })(view)).toEqual({
      batch: [
        {
          op: "node.add",
          screen: "login",
          parent: "root",
          node: { id: "image-1", type: "image", src: "photo:food-01", size: { w: 160, h: 120 }, radius: 12 },
        },
      ],
      label: "insert photo",
    });
    expect(created.id).toBe("image-1");
  });
});
