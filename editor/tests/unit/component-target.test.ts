import { describe, expect, it } from "vitest";
import { editable, nodeFor, planOf, previewBatch, routeFor, type EditTarget, type FieldChange } from "../../src/edit-target";
import type { View } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { componentRoute, indexPathOf } from "../../src/component-target";

const card = {
  schema: "protodactyl/1",
  id: "card",
  base: {
    id: "card",
    type: "frame",
    radius: 8,
    children: [
      { id: "title", type: "text", text: "Hi", fill: "{color.primary}" },
      {
        id: "row",
        type: "frame",
        children: [
          { id: "icon", type: "icon", src: "star" },
          {
            id: "tag",
            type: "frame",
            stroke: { color: "#000000", width: 1, align: "center", dash: [2, 2] },
            effects: [{ type: "drop-shadow" }],
            safeArea: ["top"],
            position: { x: 0, y: 0, absolute: true },
            scroll: { axis: "y", y: 5 },
            compare: { ignore: true },
            fill: { type: "placeholder", seed: "a", style: "avatar" },
          },
        ],
      },
      { id: "inst", type: "instance", component: "button", variant: { kind: "secondary", size: "l" }, props: { label: "x" } },
    ],
  },
};

function viewOf(file: unknown): View {
  return { file: (path) => (path === "components/card.json" ? file : null), node: () => null };
}

const target = (node: string): EditTarget => ({ screen: "", node, state: null, component: "card" });
const set = (field: string, value: unknown): FieldChange[] => [{ kind: "set", field, value }];
const unset = (field: string): FieldChange[] => [{ kind: "unset", field }];
const run = (node: string, changes: FieldChange[], file: unknown = card) => planOf(target(node), changes, undefined, changes[0]?.field)(viewOf(file));

describe("component route", () => {
  it("is registered when the module is imported and claims component targets only", () => {
    expect(routeFor(target("card"))).toBe(componentRoute);
    expect(routeFor({ screen: "login", node: "a", state: null })).toBeNull();
    expect(editable(target("card"))).toBe(true);
  });

  it("writes the base root as base.<field>", () => {
    expect(run("card", set("radius", 12))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.radius": 12 } }],
      label: "change radius of card",
    });
  });

  it("writes a child by its index path", () => {
    expect(run("title", set("fill", "{color.surface}"))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.children.0.fill": "{color.surface}" } }],
      label: "change fill of title",
    });
  });

  it("writes a nested child by its index path", () => {
    expect(run("tag", set("radius", 4))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.children.1.children.1.radius": 4 } }],
      label: "change radius of tag",
    });
  });

  it("computes the path from the view, not from the panel's copy", () => {
    const plan = planOf(target("title"), set("fill", "#111111"));
    const first = plan(viewOf(card)) as unknown as { batch: { set: Record<string, unknown> }[] };
    expect(Object.keys(first.batch[0].set)).toEqual(["base.children.0.fill"]);
    const inserted = {
      ...card,
      base: { ...card.base, children: [{ id: "banner", type: "frame" }, ...card.base.children] },
    };
    const second = plan(viewOf(inserted)) as unknown as { batch: { set: Record<string, unknown> }[] };
    expect(Object.keys(second.batch[0].set)).toEqual(["base.children.1.fill"]);
  });

  it("refuses when the node is gone", () => {
    const without = { ...card, base: { ...card.base, children: [] } };
    expect(run("title", set("fill", "#111111"), without)).toEqual({ refused: CHANGED_BY_ANOTHER, label: "change fill of title" });
    expect(run("title", set("fill", "#111111"), null)).toEqual({ refused: CHANGED_BY_ANOTHER, label: "change fill of title" });
  });

  it("writes an unset of an optional field as null", () => {
    expect(run("title", unset("fill"))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.children.0.fill": null } }],
      label: "reset fill of title",
    });
  });

  it("writes an unset of a field that refuses null as that field's default", () => {
    const cases: [string, string, unknown][] = [
      ["tag", "stroke.align", "inside"],
      ["tag", "stroke.dash", []],
      ["tag", "effects", []],
      ["tag", "safeArea", []],
      ["tag", "position.absolute", false],
      ["tag", "scroll.y", 0],
      ["tag", "compare.ignore", false],
      ["tag", "fill.style", "photo"],
    ];
    for (const [node, field, value] of cases) {
      const outcome = run(node, unset(field)) as unknown as { batch: { set: Record<string, unknown> }[] };
      expect(outcome.batch[0].set, field).toEqual({ [`base.children.1.children.1.${field}`]: value });
    }
  });

  it("removes one entry of a variant or prop map from the view, and clears the map with its last entry", () => {
    expect(run("inst", unset("variant.kind"))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.children.2.variant": { size: "l" } } }],
      label: "reset kind variant of inst",
    });
    expect(run("inst", unset("props.label"))).toEqual({
      batch: [{ op: "component.set", id: "card", set: { "base.children.2.props": {} } }],
      label: "reset label prop of inst",
    });
  });

  it("does nothing when an unset field is already absent", () => {
    expect(run("title", unset("stroke"))).toEqual({ batch: [], label: "reset stroke of title" });
    expect(run("title", unset("effects"))).toEqual({ batch: [], label: "reset effects of title" });
  });

  it("puts several changes of one gesture in one op", () => {
    const outcome = run("title", [...set("fill", "#111111"), ...unset("stroke.width")]) as { batch: unknown[] };
    expect(outcome.batch).toHaveLength(1);
  });

  it("finds the node itself and previews through the same plan", () => {
    expect(nodeFor(viewOf(card), target("tag"))).toBe(card.base.children[1].children![1]);
    expect(nodeFor(viewOf(card), target("card"))).toBe(card.base);
    expect(nodeFor(viewOf(card), target("nope"))).toBeNull();
    expect(previewBatch(viewOf(card), target("title"), set("fill", "#222222"))).toEqual([
      { op: "component.set", id: "card", set: { "base.children.0.fill": "#222222" } },
    ]);
    expect(previewBatch(viewOf(null), target("title"), set("fill", "#222222"))).toEqual([]);
  });

  it("labels a gesture like a screen edit, with no prefix", () => {
    const outcome = run("title", set("radius", 1)) as { label: string };
    expect(outcome.label).toBe("change radius of title");
    expect(/^(undo|redo) /.test(outcome.label)).toBe(false);
  });
});

describe("indexPathOf", () => {
  it("returns base, a child path, a nested path, and null for a missing id", () => {
    expect(indexPathOf(card.base, "card")).toBe("base");
    expect(indexPathOf(card.base, "title")).toBe("base.children.0");
    expect(indexPathOf(card.base, "icon")).toBe("base.children.1.children.0");
    expect(indexPathOf(card.base, "nope")).toBeNull();
    expect(indexPathOf(null, "card")).toBeNull();
  });
});
