import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { InlineText } from "../../src/panels/InlineText";

let host: HTMLElement;

beforeEach(() => {
  host = document.createElement("div");
  document.body.appendChild(host);
});

afterEach(() => {
  render(null, host);
  host.remove();
});

describe("the text box on the canvas", () => {
  it("has the focus and its text selected as soon as it is on the page, so the first key typed lands in it", () => {
    render(h(InlineText, { left: 0, top: 0, width: 40, height: 20, fontSize: 14, initial: "Welcome", testid: "inline", onCommit: vi.fn(), onCancel: vi.fn() }), host);
    const box = host.querySelector('[data-testid="inline"]');
    expect(box).not.toBeNull();
    expect(document.activeElement).toBe(box);
    expect(window.getSelection()?.toString()).toBe("Welcome");
  });
});
