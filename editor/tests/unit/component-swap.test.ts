import { describe, expect, it } from "vitest";
import { swapComponent } from "../../src/component-swap";
import "../../src/component-target";
import { planOf, setField, type EditTarget } from "../../src/edit-target";
import type { View } from "../../src/ops";
import "../../src/state-target";

type Raw = Record<string, any>;

const components: Record<string, Raw> = {
  button: { variants: { kind: ["primary", "quiet"], loading: [false, true] }, props: { label: { type: "text" }, count: { type: "number" } } },
  link: { variants: { kind: ["primary", "plain"] }, props: { label: { type: "text" }, count: { type: "text" } } },
};

const submit = { id: "submit", type: "instance", component: "button", variant: { kind: "primary", loading: true }, props: { label: "Sign in", count: 3 } };

function viewOf(node: Raw, state?: Raw): View {
  const file = { id: "login", root: { id: "root", type: "frame", children: [node] }, states: state ? { busy: state } : undefined };
  return { file: (path) => (path === "screens/login.json" ? file : null), node: (_screen, id) => (id === node.id ? node : null) };
}

const at = (state: string | null): EditTarget => ({ screen: "login", node: "submit", state });
const spec = (id: string) => swapComponent(id, (wanted) => components[wanted] ?? null);

describe("component swap", () => {
  it("keeps what the new component also declares and drops the rest, in one change", () => {
    expect(planOf(at(null), spec("link"), "swap")(viewOf(submit))).toEqual({
      batch: [
        { op: "node.set", screen: "login", id: "submit", set: { component: "link" } },
        { op: "node.unset", screen: "login", id: "submit", keys: ["variant.loading", "props.count"] },
      ],
      label: "swap",
    });
  });

  it("reads the node from the view, so an agent's new variant is handled too", () => {
    const seen = { ...submit, variant: { kind: "quiet" }, props: { label: "Agent" } };
    const outcome = planOf(at(null), spec("link"), "swap")(viewOf(seen));
    expect(outcome).toMatchObject({ batch: [{ set: { component: "link" } }, { keys: ["variant.kind"] }] });
  });

  it("writes an override in a state", () => {
    expect(planOf(at("busy"), spec("link"), "swap")(viewOf(submit, { overrides: [] }))).toMatchObject({
      batch: [{ op: "state.override", state: "busy", override: { target: "submit", set: { component: "link", "variant.loading": null, "props.count": null } } }],
    });
  });

  it("does nothing for the same component and refuses one that is gone", () => {
    expect(planOf(at(null), spec("button"), "swap")(viewOf(submit))).toMatchObject({ batch: [] });
    expect(planOf(at(null), spec("ghost"), "swap")(viewOf(submit))).toMatchObject({ refused: 'The component "ghost" is no longer in this project.' });
  });
});

describe("slot in a component base", () => {
  it("is written at the node's place in the base", () => {
    const file = { base: { id: "card", type: "frame", children: [{ id: "badge", type: "text", text: "New" }] } };
    const view: View = { file: (path) => (path === "components/card.json" ? file : null), node: () => null };
    const target: EditTarget = { screen: "", node: "badge", state: null, component: "card" };
    expect(planOf(target, [{ kind: "set", field: "slot", value: "leading" }], "slot")(view)).toMatchObject({
      batch: [{ op: "component.set", id: "card", set: { "base.children.0.slot": "leading" } }],
    });
    expect(setField(at(null), "slot", "x").batch).toHaveLength(1);
  });
});
