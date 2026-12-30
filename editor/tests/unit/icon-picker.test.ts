import { readFileSync } from "node:fs";
import { join } from "node:path";
import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { IconHit } from "../../src/api";
import { COMMON_ICONS, ICON_DEBOUNCE_MS, ICON_TIMEOUT_MS, IconPicker } from "../../src/panels/IconPicker";
import { send } from "../../src/ops";
import { batchAt, control, exists, installHarness, layoutNode, mount, sent, setOp } from "./panel-harness";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const hit = (name: string, extra: Partial<IconHit> = {}): IconHit => ({ name, tags: [], ...extra });

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

const until = (check: () => void) => vi.waitFor(check, { timeout: 4000, interval: 5 });

async function pick(button: string, name: string): Promise<void> {
  control<HTMLButtonElement>(button).click();
  const option = () => document.querySelector<HTMLElement>(`[data-testid="icon-option"][data-icon="${name}"]`);
  await until(() => expect(option()).not.toBeNull());
  option()!.click();
  await until(() => expect(exists("icon-picker")).toBe(false));
}

async function settle(ms = 0): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

describe("the icon picker", () => {
  let host: HTMLElement;
  let scrolled: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    vi.useFakeTimers();
    host = document.createElement("div");
    document.body.appendChild(host);
    scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled as unknown as typeof Element.prototype.scrollIntoView;
  });

  afterEach(() => {
    render(null, host);
    host.remove();
    vi.useRealTimers();
  });

  const input = () => host.querySelector('[data-testid="icon-filter"]') as HTMLInputElement;
  const options = () => [...host.querySelectorAll('[data-testid="icon-option"]')] as HTMLElement[];
  const names = () => options().map((option) => option.dataset.icon);
  const status = () => host.querySelector('[data-testid="icon-status"]')?.textContent ?? "";
  const active = () => options().findIndex((option) => option.getAttribute("aria-selected") === "true");

  async function open(search: (query: string, limit: number, signal: AbortSignal) => Promise<IconHit[]>, current: string | null = null) {
    const onPick = vi.fn();
    const onClose = vi.fn();
    await act(async () => {
      render(h(IconPicker, { current, onPick, onClose, search }), host);
    });
    return { onPick, onClose };
  }

  async function typeIn(text: string): Promise<void> {
    await act(async () => {
      input().value = text;
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
  }

  function press(key: string, init: KeyboardEventInit = {}, target: Element = input()): KeyboardEvent {
    const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
    act(() => {
      target.dispatchEvent(event);
    });
    return event;
  }

  it("shows a first page of common icons for an empty query without asking the server", async () => {
    const search = vi.fn();
    await open(search);
    expect(search).not.toHaveBeenCalled();
    expect(names()).toEqual(COMMON_ICONS);
    expect(names()[0]).toBe("house");
    expect(status()).toContain("Common icons");
    expect(document.activeElement).toBe(input());
    expect(input().getAttribute("aria-activedescendant")).toBe(options()[0].id);
  });

  it("asks the server once after the typing pauses and shows name, tags and how it matched", async () => {
    const search = vi.fn(async () => [hit("bell", { tags: ["alarm", "notification"] }), hit("bell-ring", { via: "synonym" }), hit("alarm-clock", { via: "alias" })]);
    await open(search);
    await typeIn("b");
    await settle(100);
    await typeIn("be");
    await settle(100);
    await typeIn("bel");
    expect(search).not.toHaveBeenCalled();
    expect(status()).toContain("Searching");
    expect(options()).toHaveLength(0);
    await settle(ICON_DEBOUNCE_MS);
    expect(search).toHaveBeenCalledTimes(1);
    expect(search.mock.calls[0].slice(0, 2)).toEqual(["bel", 40]);
    expect(names()).toEqual(["bell", "bell-ring", "alarm-clock"]);
    expect(options()[0].textContent).toContain("alarm, notification");
    expect(options()[1].textContent).toContain("via synonym");
    expect(options()[2].textContent).toContain("via alias");
    expect(status()).toBe("3 icons");
  });

  it("the latest answer wins when an older request answers later", async () => {
    const first = deferred<IconHit[]>();
    const second = deferred<IconHit[]>();
    const search = vi.fn().mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    await open(search);
    await typeIn("ab");
    await settle(ICON_DEBOUNCE_MS);
    await typeIn("abc");
    await settle(ICON_DEBOUNCE_MS);
    expect(search).toHaveBeenCalledTimes(2);
    expect((search.mock.calls[0][2] as AbortSignal).aborted).toBe(true);
    second.resolve([hit("abacus")]);
    await settle();
    expect(names()).toEqual(["abacus"]);
    first.resolve([hit("arrow-up"), hit("arrow-down")]);
    await settle();
    expect(names()).toEqual(["abacus"]);
  });

  it("an old answer never shows after the query was cleared", async () => {
    const pending = deferred<IconHit[]>();
    const search = vi.fn().mockReturnValueOnce(pending.promise);
    await open(search);
    await typeIn("star");
    await settle(ICON_DEBOUNCE_MS);
    await typeIn("");
    pending.resolve([hit("star")]);
    await settle();
    expect(names()).toEqual(COMMON_ICONS);
  });

  it("a failed request shows a short message and never an old list", async () => {
    const search = vi.fn().mockResolvedValueOnce([hit("bell")]).mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce([hit("star")]);
    await open(search);
    await typeIn("bell");
    await settle(ICON_DEBOUNCE_MS);
    expect(names()).toEqual(["bell"]);
    await typeIn("belt");
    await settle(ICON_DEBOUNCE_MS);
    expect(options()).toHaveLength(0);
    expect(status()).toBe("Could not load icons. Try again.");
    expect(host.querySelector('[data-testid="icon-status"]')?.getAttribute("role")).toBe("status");
    await typeIn("star");
    await settle(ICON_DEBOUNCE_MS);
    expect(names()).toEqual(["star"]);
  });

  it("a request that takes too long is aborted and says so", async () => {
    const search = vi.fn((_query: string, _limit: number, signal: AbortSignal) => new Promise<IconHit[]>((_resolve, reject) => signal.addEventListener("abort", () => reject(new Error("aborted")))));
    await open(search);
    await typeIn("star");
    await settle(ICON_DEBOUNCE_MS);
    expect(status()).toContain("Searching");
    await settle(ICON_TIMEOUT_MS);
    expect(options()).toHaveLength(0);
    expect(status()).toBe("The icon search took too long. Try again.");
  });

  it("an empty result says so and suggests a simpler word", async () => {
    await open(vi.fn(async () => []));
    await typeIn("zzzz");
    await settle(ICON_DEBOUNCE_MS);
    expect(options()).toHaveLength(0);
    expect(status()).toContain('No icon matches "zzzz"');
  });

  it("moves with the arrow keys, scrolls the highlight into view and picks with Enter", async () => {
    const { onPick } = await open(vi.fn(async () => [hit("bell"), hit("bell-ring"), hit("bell-off")]));
    await typeIn("bell");
    await settle(ICON_DEBOUNCE_MS);
    scrolled.mockClear();
    expect(active()).toBe(0);
    press("ArrowDown");
    await settle();
    expect(active()).toBe(1);
    expect(input().getAttribute("aria-activedescendant")).toBe(options()[1].id);
    expect(scrolled).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(scrolled.mock.contexts.at(-1)).toBe(options()[1]);
    press("ArrowDown");
    press("ArrowDown");
    await settle();
    expect(active()).toBe(2);
    press("ArrowUp");
    await settle();
    expect(active()).toBe(1);
    press("End");
    await settle();
    expect(active()).toBe(2);
    expect(scrolled.mock.contexts.at(-1)).toBe(options()[2]);
    press("Home");
    await settle();
    expect(active()).toBe(0);
    press("ArrowDown");
    await settle();
    const event = press("Enter");
    expect(event.defaultPrevented).toBe(true);
    expect(onPick).toHaveBeenCalledTimes(1);
    expect(onPick).toHaveBeenCalledWith("bell-ring");
  });

  it("picks the first page's highlighted icon with Enter and a click picks too", async () => {
    const { onPick } = await open(vi.fn());
    press("Enter");
    expect(onPick).toHaveBeenLastCalledWith("house");
    options()[3].click();
    expect(onPick).toHaveBeenLastCalledWith("settings");
  });

  it("closes with Escape and traps focus between the filter and the close button", async () => {
    const { onClose } = await open(vi.fn());
    const close = host.querySelector('[data-testid="icon-close"]') as HTMLButtonElement;
    close.focus();
    const forward = press("Tab", {}, close);
    expect(forward.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(input());
    const backward = press("Tab", { shiftKey: true });
    expect(backward.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(close);
    const escape = press("Escape");
    expect(escape.defaultPrevented).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("marks the current icon and has labels a screen reader can use", async () => {
    await open(vi.fn(), "heart");
    expect(options().find((option) => option.dataset.icon === "heart")?.classList.contains("current")).toBe(true);
    expect(host.querySelector('[role="dialog"]')?.getAttribute("aria-label")).toBe("Choose an icon");
    expect(input().getAttribute("role")).toBe("combobox");
    expect(input().getAttribute("aria-label")).toBe("Search icons");
    expect(host.querySelector('[role="listbox"]')?.getAttribute("aria-label")).toBe("Icons");
  });

  it("names only icons that exist in the bundled set", () => {
    const rows = readFileSync(join(process.cwd(), "..", "crates", "protodactyl-icons", "data", "lucide.tsv"), "utf8").split("\n");
    const known = new Set(rows.map((row) => row.split("\t")[0]));
    expect(COMMON_ICONS.filter((name) => !known.has(name))).toEqual([]);
  });
});

describe("the icon picker from the panel", () => {
  installHarness();

  const iconNode = () => mount({ node: layoutNode("card", "icon"), raw: { id: "card", type: "icon", src: "search" } });

  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn() as unknown as typeof Element.prototype.scrollIntoView;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  function stubIcons(results: IconHit[]) {
    const fetcher = vi.fn(async (_url: string) => ({ ok: true, status: 200, json: async () => ({ query: "", results }) }) as unknown as Response);
    vi.stubGlobal("fetch", fetcher);
    return fetcher;
  }

  it("picks with the keyboard alone, writes src once and returns focus to the button", async () => {
    const fetcher = stubIcons([hit("bell"), hit("bell-ring", { via: "synonym" })]);
    iconNode();
    const button = control<HTMLButtonElement>("icon-button-src");
    button.focus();
    button.click();
    await until(() => expect(document.activeElement).toBe(control("icon-filter")));
    expect(button.getAttribute("aria-expanded")).toBe("true");
    const filter = control<HTMLInputElement>("icon-filter");
    const shown = () => [...document.querySelectorAll<HTMLElement>('[data-testid="icon-option"]')].map((option) => option.dataset.icon);
    filter.value = "bell";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    await until(() => expect(shown()).toEqual(["bell", "bell-ring"]));
    const searches = fetcher.mock.calls.map((call) => String(call[0])).filter((url) => url.includes("q="));
    expect(searches).toEqual(["/api/icons?q=bell&limit=40"]);
    filter.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    await until(() => expect(document.querySelector<HTMLElement>('[data-testid="icon-option"][aria-selected="true"]')?.dataset.icon).toBe("bell-ring"));
    filter.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await until(() => expect(exists("icon-picker")).toBe(false));
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([setOp("card", { src: "bell-ring" })]);
    await until(() => expect(document.activeElement).toBe(button));
  });

  it("draws the found icons and the current one on its button", async () => {
    const svg = (name: string) => `<svg data-name="${name}"></svg>`;
    stubIcons([hit("anchor", { svg: svg("anchor") })]);
    mount({ node: layoutNode("card", "icon"), raw: { id: "card", type: "icon", src: "anchor" } });
    const button = control<HTMLButtonElement>("icon-button-src");
    await until(() => expect(button.querySelector('[data-name="anchor"]')).not.toBeNull());
    button.click();
    await until(() => expect(exists("icon-filter")).toBe(true));
    const filter = control<HTMLInputElement>("icon-filter");
    filter.value = "anchor";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    await until(() => expect(document.querySelector('[data-icon="anchor"] [data-name="anchor"]')).not.toBeNull());
  });

  it("closes with Escape, writes nothing and returns focus to the button", async () => {
    stubIcons([]);
    iconNode();
    const button = control<HTMLButtonElement>("icon-button-src");
    button.click();
    await until(() => expect(exists("icon-filter")).toBe(true));
    control("icon-filter").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await until(() => expect(exists("icon-picker")).toBe(false));
    await until(() => expect(document.activeElement).toBe(button));
    expect(send).not.toHaveBeenCalled();
  });

  it("writes nothing when the picked icon is the one already set", async () => {
    stubIcons([]);
    iconNode();
    await pick("icon-button-src", "search");
    expect(send).not.toHaveBeenCalled();
  });

  it("an icon prop of a component has the picker and writes props.<name>", async () => {
    stubIcons([]);
    mount({
      node: layoutNode("card", "instance"),
      raw: { id: "card", type: "instance", component: "list-row", props: { leading: "star" } },
      component: { props: { leading: { type: "icon", default: "house" } } },
    });
    expect(control<HTMLInputElement>("input-props.leading").value).toBe("star");
    await pick("icon-button-props.leading", "heart");
    expect(batchAt(0)).toEqual([setOp("card", { "props.leading": "heart" })]);
  });
});

describe("an icon pick against an agent's change", () => {
  installHarness();

  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn() as unknown as typeof Element.prototype.scrollIntoView;
    vi.stubGlobal("fetch", vi.fn(async () => ({ ok: true, status: 200, json: async () => ({ query: "", results: [] }) }) as unknown as Response));
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("writes the person's pick over an agent's change to the same src, since both set the same key and the later one stands", async () => {
    mount({ node: layoutNode("card", "icon"), raw: { id: "card", type: "icon", src: "search" }, view: { id: "card", type: "icon", src: "star" } });
    await pick("icon-button-src", "heart");
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([setOp("card", { src: "heart" })]);
  });

  it("writes only src when an agent changed another field of the node", async () => {
    mount({ node: layoutNode("card", "icon"), raw: { id: "card", type: "icon", src: "search" }, view: { id: "card", type: "icon", src: "search", name: "Magnifier", opacity: 0.5 } });
    await pick("icon-button-src", "heart");
    expect(batchAt(0)).toEqual([setOp("card", { src: "heart" })]);
  });

  it("writes only the one prop when an agent changed another prop of the instance", async () => {
    mount({
      node: layoutNode("card", "instance"),
      raw: { id: "card", type: "instance", component: "list-row", props: { leading: "star" } },
      view: { id: "card", type: "instance", component: "list-row", props: { leading: "star", label: "Inbox" } },
      component: { props: { leading: { type: "icon", default: "house" } } },
    });
    await pick("icon-button-props.leading", "heart");
    expect(batchAt(0)).toEqual([setOp("card", { "props.leading": "heart" })]);
  });
});
