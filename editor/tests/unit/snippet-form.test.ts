import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SnippetForm } from "../../src/panels/SnippetForm";
import { choicesOf, listSnippets, type SnippetInfo } from "../../src/tools/instance";

const paramDefs = {
  category: { kind: "choice", default: "food", choices: ["food", "travel"], description: "What the photos show" },
  platform: { kind: "choice", default: "adaptive", choices: ["adaptive", "ios", "android"], description: "Which platform it looks like" },
  title: { kind: "string", default: "Hi", description: "The title" },
};
const snippet: SnippetInfo = { name: "card", description: "A card", params: Object.keys(paramDefs), choices: choicesOf(paramDefs) };

let host: HTMLElement;
const onInsert = vi.fn();
const onBack = vi.fn();
const onClose = vi.fn();
const find = <T extends HTMLElement = HTMLElement>(testid: string) => host.querySelector<T>(`[data-testid="${testid}"]`)!;

async function pick(testid: string, value: string): Promise<void> {
  await act(() => {
    find<HTMLSelectElement>(testid).value = value;
    find(testid).dispatchEvent(new Event("change", { bubbles: true }));
  });
}

beforeEach(async () => {
  vi.clearAllMocks();
  host = document.createElement("div");
  document.body.appendChild(host);
  await act(() => {
    render(h(SnippetForm, { snippet, onInsert, onBack, onClose }), host);
  });
});

afterEach(() => {
  render(null, host);
  host.remove();
  vi.unstubAllGlobals();
});

describe("the options of a snippet", () => {
  it("offers its choices with their defaults and what each means", () => {
    expect([...host.querySelectorAll("select")].map((select) => select.value)).toEqual(["food", "adaptive"]);
    expect([...find<HTMLSelectElement>("snippet-param-platform").options].map((option) => option.textContent?.trim())).toEqual(["Adaptive", "iOS", "Android"]);
    expect(find("snippet-about-platform").textContent).toBe("Which platform it looks like");
    expect(find("snippet-param-title")).toBeNull();
    expect(document.activeElement).toBe(find("snippet-param-category"));
  });

  it("sends only what differs from the defaults", async () => {
    await act(() => find("snippet-form-insert").click());
    expect(onInsert).toHaveBeenLastCalledWith({});
    await pick("snippet-param-platform", "android");
    await act(() => find("snippet-form-insert").click());
    expect(onInsert).toHaveBeenLastCalledWith({ platform: "android" });
    await pick("snippet-param-platform", "adaptive");
    await act(() => find("snippet-form-insert").click());
    expect(onInsert).toHaveBeenLastCalledWith({});
  });

  it("goes back to the list, and closes on Escape without reaching the canvas", async () => {
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    await act(() => find("snippet-form-back").click());
    expect(onBack).toHaveBeenCalledOnce();
    await act(() => {
      find("snippet-param-platform").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(onClose).toHaveBeenCalledOnce();
    expect(outside).not.toHaveBeenCalled();
    window.removeEventListener("keydown", outside);
  });

  it("holds the focus on its own text and turns Tab around at both ends", async () => {
    const form = find("snippet-form");
    expect(form.getAttribute("tabindex")).toBe("-1");
    const tab = (shiftKey: boolean) =>
      act(() => {
        document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", shiftKey, bubbles: true, cancelable: true }));
      });
    find("snippet-form-back").focus();
    await tab(false);
    expect(document.activeElement).toBe(find("snippet-param-category"));
    await tab(true);
    expect(document.activeElement).toBe(find("snippet-form-back"));
    form.focus();
    await tab(true);
    expect(document.activeElement).toBe(find("snippet-form-back"));
  });

  it("reads the choices from the server's list, and none from an older one", async () => {
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify([{ name: "card", description: "A card", params: ["category"], paramDefs }, { name: "old", params: [] }]), { status: 200 }));
    const [card, old] = await listSnippets();
    expect(card.choices.map((choice) => choice.name)).toEqual(["category", "platform"]);
    expect(old.choices).toEqual([]);
  });
});
