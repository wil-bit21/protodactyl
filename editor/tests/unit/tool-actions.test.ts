import { beforeEach, describe, expect, it } from "vitest";
import { sourcedActions } from "../../src/palette/actions";
import { componentFocus } from "../../src/panels/components-model";
import "../../src/panels/go-to-actions";
import { project, resetStore, select, view, viewDir } from "../../src/store";
import { TOOL_ACTIONS } from "../../src/tools/tool-actions";
import { activeTool, componentPickerOpen, deviceFrame, resetTools } from "../../src/tools/tool-state";

const run = (id: string) => TOOL_ACTIONS.find((action) => action.id === id)!;

beforeEach(() => {
  resetStore();
  resetTools();
});

describe("tools in the palette", () => {
  it("offers every tool, and none without a screen", () => {
    expect(TOOL_ACTIONS.map((action) => action.id)).toEqual(["tool:select", "tool:frame", "tool:rect", "tool:ellipse", "tool:text", "tool:instance", "toggle-device-frame"]);
    expect(TOOL_ACTIONS.some((action) => action.enabled!())).toBe(false);
    select({ screen: "login" });
    expect(TOOL_ACTIONS.every((action) => action.enabled!())).toBe(true);
  });

  it("chooses the tool and shows the screen canvas", () => {
    select({ screen: "login" });
    view.value = "tokens";
    void run("tool:rect").run();
    expect(view.value).toBe("screen");
    expect(activeTool.value).toBe("rect");
    void run("tool:instance").run();
    expect(componentPickerOpen.value).toBe(true);
    void run("toggle-device-frame").run();
    expect(deviceFrame.value).toBe(false);
  });
});

describe("tokens and components in the palette", () => {
  beforeEach(() => {
    project.value = {
      files: { "tokens.json": { $modes: ["light"], color: { $type: "color", primary: { $value: "#2563EB" } } }, "components/button.json": {} },
      screens: {},
    } as unknown as typeof project.value;
  });

  it("goes to a token", () => {
    const action = sourcedActions().find((entry) => entry.id === "go:token:color.primary")!;
    void action.run();
    expect([view.value, viewDir.value]).toEqual(["tokens", "color.primary"]);
  });

  it("goes to a component and focuses its base", () => {
    const action = sourcedActions().find((entry) => entry.id === "go:component:button")!;
    void action.run();
    expect([view.value, viewDir.value]).toEqual(["component", "button"]);
    expect(componentFocus.value.component).toBe("button");
  });
});
