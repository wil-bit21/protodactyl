import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { view as opsView } from "../../src/ops";
import { rendererRev } from "../../src/session";
import { openComponent, openScreen, openTokens, project, resetStore, view as viewSignal } from "../../src/store";
import { chooseTab, LeftTabs, leftTab } from "../../src/panels/LeftTabs";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

describe("the left tabs follow the view", () => {
  let host: HTMLElement;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const selected = () => [...host.querySelectorAll('[role="tab"]')].filter((tab) => tab.getAttribute("aria-selected") === "true").map((tab) => tab.getAttribute("data-testid"));

  beforeEach(() => {
    resetStore();
    leftTab.value = "layers";
    project.value = { files: {}, tokens: { $modes: [] }, components: {} } as never;
    vi.mocked(opsView).mockImplementation(() => ({ file: () => null, node: () => null }));
    rendererRev.value = "r1";
    host = document.createElement("div");
    document.body.appendChild(host);
    render(h(LeftTabs, {}), host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("shows Tokens when the centre shows the tokens, and Layers when it goes back to a screen", async () => {
    openTokens(null);
    await wait();
    expect(selected()).toEqual(["left-tab-tokens"]);
    openScreen("login");
    await wait();
    expect(selected()).toEqual(["left-tab-layers"]);
  });

  it("shows Components for a component and Layers when a screen is opened", async () => {
    openComponent("button");
    await wait();
    expect(selected()).toEqual(["left-tab-components"]);
    openScreen("login");
    await wait();
    expect(selected()).toEqual(["left-tab-layers"]);
  });

  it("lets a person look at the component list while a screen is open", async () => {
    chooseTab("components");
    await wait();
    expect(selected()).toEqual(["left-tab-components"]);
    expect(viewSignal.value).toBe("screen");
  });
});
