import { describe, expect, it } from "vitest";
import raw from "./fixtures/commands.json";
import type { View } from "../../src/ops";
import {
  behaviourOf,
  commandLine,
  CONTENT_FIELDS,
  EXCLUDED_ARGS,
  fieldsFor,
  keywordsOf,
  MAPPED_COMMANDS,
  prepare,
  TERMINAL_WRITES,
  unreadFields,
  type CliCommand,
  type Run,
} from "../../src/palette/commands";

const commands = raw as CliCommand[];
const cmd = (name: string): CliCommand => {
  const found = commands.find((entry) => entry.name === name);
  if (!found) throw new Error(`no command ${name}`);
  return found;
};

const noView: View = { file: () => null, node: () => null };

function viewOf(files: Record<string, unknown>): View {
  return { file: (path) => files[path] ?? null, node: () => null };
}

function sent(name: string, values: Record<string, string | boolean>, view: View = noView): { batch: unknown[]; label: string } {
  const result = prepare(cmd(name), values);
  if (!result.ok) throw new Error(`refused: ${JSON.stringify(result.errors)}`);
  return resolve(result.run, view);
}

function resolve(run: Run, view: View): { batch: unknown[]; label: string } {
  if (run.kind === "send") return { batch: run.batch, label: run.label };
  if (run.kind === "plan") {
    const outcome = run.plan(view);
    if ("refused" in outcome) throw new Error(`plan refused: ${outcome.refused}`);
    return outcome;
  }
  throw new Error("not an op batch");
}

function errorsOf(name: string, values: Record<string, string | boolean>): Record<string, string> {
  const result = prepare(cmd(name), values);
  if (result.ok) throw new Error("expected errors");
  return result.errors;
}

describe("the command list the palette maps", () => {
  it("covers every command that writes: an op mapping, history, or the terminal list", () => {
    const writers = commands.filter((entry) => entry.writes).map((entry) => entry.name);
    expect(writers.length).toBeGreaterThan(30);
    const missing = writers.filter((name) => !(MAPPED_COMMANDS.includes(name) || name in TERMINAL_WRITES || name === "undo" || name === "redo"));
    expect(missing).toEqual([]);
  });

  it("keeps the terminal list and the mappings free of names the CLI does not have", () => {
    const names = new Set(commands.map((entry) => entry.name));
    expect([...MAPPED_COMMANDS, ...Object.keys(TERMINAL_WRITES)].filter((name) => !names.has(name))).toEqual([]);
  });

  it("gives every terminal command a reason", () => {
    for (const reason of Object.values(TERMINAL_WRITES)) expect(reason.length).toBeGreaterThan(10);
  });

  it("sorts commands into forms, history and terminal lines", () => {
    expect(behaviourOf(cmd("node set"))).toBe("form");
    expect(behaviourOf(cmd("undo"))).toBe("history");
    expect(behaviourOf(cmd("redo"))).toBe("history");
    expect(behaviourOf(cmd("compare"))).toBe("terminal");
    expect(behaviourOf(cmd("import web"))).toBe("terminal");
    expect(behaviourOf(cmd("history"))).toBe("editor");
  });
});

describe("the fields of a form", () => {
  it("come from the arguments, without the dry-run and expect-rev flags", () => {
    const names = fieldsFor(cmd("node set")).map((field) => field.name);
    expect(names).toEqual(["node", "pairs"]);
    expect(fieldsFor(cmd("node set")).every((field) => field.required)).toBe(true);
  });

  it("make a checkbox of a boolean flag and a select of a flag with values", () => {
    const fields = fieldsFor(cmd("flow link"));
    expect(fields.find((field) => field.name === "on")).toMatchObject({ input: "select", required: true });
    expect(fields.find((field) => field.name === "on")?.values).toContain("long-press");
    expect(fieldsFor(cmd("node rm")).find((field) => field.name === "cascade")?.input).toBe("checkbox");
    expect(fieldsFor(cmd("node add")).find((field) => field.name === "type")?.values).toContain("frame");
  });

  it("use a text area for the content of a file", () => {
    expect(fieldsFor(cmd("screen put")).find((field) => field.name === "source")?.input).toBe("textarea");
    expect(fieldsFor(cmd("apply")).find((field) => field.name === "source")?.input).toBe("textarea");
  });
});

describe("checks the CLI makes before it writes", () => {
  it("name every required argument that is missing", () => {
    expect(errorsOf("node set", { node: "", pairs: "" })).toEqual({
      node: expect.stringContaining("required"),
      pairs: expect.stringContaining("required"),
    });
    expect(errorsOf("flow link", { from: "login/cta", on: "", action: "" })).toMatchObject({
      on: expect.stringContaining("required"),
      action: expect.stringContaining("required"),
    });
  });

  it("refuse a value that is not one of the choices", () => {
    expect(errorsOf("flow link", { from: "login/cta", on: "double-tap", action: "navigate" })).toEqual({
      on: expect.stringContaining("tap, long-press"),
    });
    expect(errorsOf("node add", { screen: "login", parent: "root", type: "button", id: "x" })).toEqual({
      type: expect.stringContaining("frame"),
    });
  });

  it("refuse a node address that is not screen/node", () => {
    expect(errorsOf("node set", { node: "title", pairs: "text=x" }).node).toContain("screen/node");
    expect(errorsOf("node set", { node: "Login/title", pairs: "text=x" }).node).toContain("invalid node address");
  });

  it("refuse a pair without an equals sign", () => {
    expect(errorsOf("node set", { node: "login/title", pairs: "text" }).pairs).toContain("key=value");
  });

  it("refuse a parent on another screen", () => {
    expect(errorsOf("node mv", { node: "login/email", parent: "home/root" }).parent).toContain("another screen");
  });

  it("refuse an index that is not a whole number", () => {
    expect(errorsOf("node mv", { node: "login/email", parent: "root", index: "-1" }).index).toContain("whole number");
  });
});

describe("one exact batch per command", () => {
  it("node set: pairs are JSON when they parse and text when they do not, with a token reference kept as text", () => {
    expect(
      sent("node set", {
        node: "login/title",
        pairs: 'text=Hello world\nfill={color.primary}\nsize.w=120\nopacity=0.5\nvisible=false\nmeta={"a":[1,2]}\nname="42"',
      }),
    ).toEqual({
      batch: [
        {
          op: "node.set",
          screen: "login",
          id: "title",
          set: { text: "Hello world", fill: "{color.primary}", "size.w": 120, opacity: 0.5, visible: false, meta: { a: [1, 2] }, name: "42" },
        },
      ],
      label: "node set login/title",
    });
  });

  it("node set: a value that holds an equals sign keeps everything after the first one", () => {
    const { batch } = sent("node set", { node: "login/title", pairs: "src=https://x.test/a?b=c" });
    expect(batch).toEqual([{ op: "node.set", screen: "login", id: "title", set: { src: "https://x.test/a?b=c" } }]);
  });

  it("node unset takes words, newlines or both", () => {
    expect(sent("node unset", { node: "login/title", keys: "fill  radius\nlayout.gap" }).batch).toEqual([
      { op: "node.unset", screen: "login", id: "title", keys: ["fill", "radius", "layout.gap"] },
    ]);
  });

  it("token set --mode writes one op for that mode, and the type when given", () => {
    const view = viewOf({ "tokens.json": { $modes: ["light", "dark"] } });
    expect(sent("token set", { path: "color.primary", value: "#112233", mode: "dark", type: "color" }, view)).toEqual({
      batch: [{ op: "token.set", path: "color.primary", value: "#112233", mode: "dark", type: "color" }],
      label: "token set color.primary",
    });
  });

  it("token set with one value per mode writes one op per mode, in the project's mode order", () => {
    const view = viewOf({ "tokens.json": { $modes: ["light", "dark"] } });
    expect(sent("token set", { path: "color.accent", value: '{"dark":"#000","light":"#fff"}' }, view).batch).toEqual([
      { op: "token.set", path: "color.accent", value: "#fff", mode: "light" },
      { op: "token.set", path: "color.accent", value: "#000", mode: "dark" },
    ]);
  });

  it("token set with an object that is not one value per mode stays one value", () => {
    const view = viewOf({ "tokens.json": { $modes: ["light", "dark"] } });
    expect(sent("token set", { path: "type.body", value: '{"size":16}' }, view).batch).toEqual([
      { op: "token.set", path: "type.body", value: { size: 16 } },
    ]);
  });

  it("token rm and token rename", () => {
    expect(sent("token rm", { path: "color.old" }).batch).toEqual([{ op: "token.rm", path: "color.old" }]);
    expect(sent("token rename", { from: "color.a", to: "color.b" })).toEqual({
      batch: [{ op: "token.rename", from: "color.a", to: "color.b" }],
      label: "token rename color.a",
    });
  });

  it("state add", () => {
    expect(sent("state add", { screen: "login", state: "loading" })).toEqual({
      batch: [{ op: "state.add", screen: "login", state: "loading" }],
      label: "state add login",
    });
  });

  it("state rm with cascade", () => {
    expect(sent("state rm", { screen: "login", state: "loading", cascade: true }).batch).toEqual([
      { op: "state.rm", screen: "login", state: "loading", cascade: true },
    ]);
    expect(sent("state rm", { screen: "login", state: "loading", cascade: false }).batch).toEqual([
      { op: "state.rm", screen: "login", state: "loading" },
    ]);
  });

  it("state override sends the one op that the command and the canvas send, whatever the state holds", () => {
    const expected = [{ op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { text: "B", fill: "{color.primary}" } } }];
    const states = [{}, { loading: { overrides: [] } }, { loading: { overrides: [{ target: "title", set: { text: "A", opacity: 1 } }] } }];
    for (const held of states) {
      const view = viewOf({ "screens/login.json": { states: held } });
      expect(sent("state override", { screen: "login", state: "loading", node: "title", pairs: "text=B\nfill={color.primary}" }, view)).toEqual({ batch: expected, label: "state override login" });
    }
  });

  it("flow link writes the delay of an after-delay link and refuses it elsewhere", () => {
    expect(fieldsFor(cmd("flow link")).map((field) => field.name)).toContain("delay");
    const started = viewOf({ "flows.json": { start: "home", links: [] } });
    expect(sent("flow link", { from: "login/cta", on: "after-delay", action: "navigate", to: "home", delay: "1500" }, started)).toEqual({
      batch: [{ op: "flow.link", from: "login/cta", on: "after-delay", action: "navigate", to: "home", delay: 1500 }],
      label: "flow link login/cta",
    });
    expect(sent("flow link", { from: "login/cta", on: "after-delay", action: "back", delay: "" }).batch).toEqual([
      { op: "flow.link", from: "login/cta", on: "after-delay", action: "back" },
      { op: "flow.start", screen: "login" },
    ]);
    expect(errorsOf("flow link", { from: "login/cta", on: "tap", action: "back", delay: "1500" }).delay).toContain("after-delay");
    expect(errorsOf("flow link", { from: "login/cta", on: "after-delay", action: "back", delay: "soon" }).delay).toContain("milliseconds");
  });

  it("state add-node, remove-node and replace-node write structural overrides", () => {
    expect(sent("state add-node", { screen: "login", state: "loading", parent: "root", index: "1", node: '{"id":"skeleton","type":"rect"}' }).batch).toEqual([
      { op: "state.override", screen: "login", state: "loading", override: { op: "add", target: "root", index: 1, node: { id: "skeleton", type: "rect" } } },
    ]);
    expect(sent("state remove-node", { screen: "login", state: "loading", node: "title" }).batch).toEqual([
      { op: "state.override", screen: "login", state: "loading", override: { op: "remove", target: "title" } },
    ]);
    expect(sent("state replace-node", { screen: "login", state: "loading", node: "title", with: '{"id":"title","type":"rect"}' }).batch).toEqual([
      { op: "state.override", screen: "login", state: "loading", override: { op: "replace", target: "title", node: { id: "title", type: "rect" } } },
    ]);
  });

  it("node mv --index", () => {
    expect(sent("node mv", { node: "login/email", parent: "root", index: "2" })).toEqual({
      batch: [{ op: "node.mv", screen: "login", id: "email", parent: "root", index: 2 }],
      label: "node mv login/email",
    });
    expect(sent("node mv", { node: "login/email", parent: "login/form" }).batch).toEqual([
      { op: "node.mv", screen: "login", id: "email", parent: "form" },
    ]);
  });

  it("node add: one op, or the add and a set when pairs are given", () => {
    expect(sent("node add", { screen: "login", parent: "root", type: "text", id: "note" }).batch).toEqual([
      { op: "node.add", screen: "login", parent: "root", node: { id: "note", type: "text" } },
    ]);
    expect(sent("node add", { screen: "login", parent: "login/root", type: "text", id: "note", index: "0", set: "text=Hi\nlayout.gap=4" }).batch).toEqual([
      { op: "node.add", screen: "login", parent: "root", node: { id: "note", type: "text" }, index: 0 },
      { op: "node.set", screen: "login", id: "note", set: { text: "Hi", "layout.gap": 4 } },
    ]);
  });

  it("node rm, node dup and annotations", () => {
    expect(sent("node rm", { node: "login/title", cascade: true }).batch).toEqual([{ op: "node.rm", screen: "login", id: "title", cascade: true }]);
    expect(sent("node rm", { node: "login/title" }).batch).toEqual([{ op: "node.rm", screen: "login", id: "title" }]);
    expect(sent("node dup", { node: "login/title", new_id: "title-copy" }).batch).toEqual([
      { op: "node.dup", screen: "login", id: "title", newId: "title-copy" },
    ]);
    expect(sent("annotation add", { node: "login/title", text: "Disabled until valid" }).batch).toEqual([
      { op: "annotation.add", screen: "login", target: "title", text: "Disabled until valid" },
    ]);
    expect(sent("annotation rm", { node: "login/title" }).batch).toEqual([{ op: "annotation.rm", screen: "login", target: "title" }]);
  });

  it("screen add, rename, rm and set", () => {
    expect(sent("screen add", { id: "promo", device: "pixel-8", name: "Promo", from: "home" }).batch).toEqual([
      { op: "screen.add", id: "promo", device: "pixel-8", name: "Promo", from: "home" },
    ]);
    expect(sent("screen add", { id: "promo" }).batch).toEqual([{ op: "screen.add", id: "promo" }]);
    expect(sent("screen rename", { id: "promo", to: "offer" }).batch).toEqual([{ op: "screen.rename", id: "promo", to: "offer" }]);
    expect(sent("screen rm", { id: "promo", cascade: true }).batch).toEqual([{ op: "screen.rm", id: "promo", cascade: true }]);
    expect(sent("screen set", { id: "login", pairs: "name=Sign in\nmode=dark" }).batch).toEqual([
      { op: "screen.set", screen: "login", set: { name: "Sign in", mode: "dark" } },
    ]);
  });

  it("screen put takes the screen as JSON and labels the id", () => {
    const screen = { schema: "protodactyl/1", id: "promo", root: { id: "root", type: "frame" } };
    expect(sent("screen put", { source: JSON.stringify(screen) })).toEqual({
      batch: [{ op: "screen.put", screen }],
      label: "screen put promo",
    });
    expect(errorsOf("screen put", { source: "{" }).source).toContain("not valid JSON");
    expect(errorsOf("screen put", { source: "[]" }).source).toContain("object");
    expect(errorsOf("screen put", { source: "{}" }).source).toContain('"id"');
  });

  it("component add, put, set, rm", () => {
    const component = { schema: "protodactyl/1", id: "chip", props: {}, base: { id: "chip", type: "frame" } };
    expect(sent("component add", { source: JSON.stringify(component) })).toEqual({
      batch: [{ op: "component.add", component }],
      label: "component add chip",
    });
    expect(sent("component put", { source: JSON.stringify(component) }).batch).toEqual([{ op: "component.put", component }]);
    expect(sent("component rm", { id: "chip" }).batch).toEqual([{ op: "component.rm", id: "chip" }]);
    expect(sent("component set", { id: "chip", pairs: "base.radius=8" }).batch).toEqual([
      { op: "component.set", id: "chip", set: { "base.radius": 8 } },
    ]);
  });

  it("component set --node finds the node's place in the base from the current file", () => {
    const view = viewOf({
      "components/chip.json": { id: "chip", base: { id: "chip", children: [{ id: "icon" }, { id: "row", children: [{ id: "label" }] }] } },
    });
    expect(sent("component set", { id: "chip", node: "label", pairs: "text=Hi" }, view).batch).toEqual([
      { op: "component.set", id: "chip", set: { "base.children.1.children.0.text": "Hi" } },
    ]);
    const plan = prepare(cmd("component set"), { id: "chip", node: "nope", pairs: "text=Hi" });
    if (!plan.ok || plan.run.kind !== "plan") throw new Error("expected a plan");
    expect(plan.run.plan(view)).toMatchObject({ refused: expect.stringContaining('has no node "nope"') });
    expect(plan.run.plan(viewOf({}))).toMatchObject({ refused: expect.stringContaining("not found") });
  });

  it("config set", () => {
    expect(sent("config set", { pairs: "defaultDevice=pixel-8\ncapture.web.login=http://localhost:3000" }).batch).toEqual([
      { op: "manifest.set", set: { defaultDevice: "pixel-8", "capture.web.login": "http://localhost:3000" } },
    ]);
  });

  it("flow link, unlink and start", () => {
    const started = viewOf({ "flows.json": { start: "home", links: [] } });
    expect(
      sent("flow link", { from: "login/cta", on: "tap", action: "navigate", to: "home", transition: "push:250", position: "", url: "", state: "" }, started),
    ).toEqual({
      batch: [{ op: "flow.link", from: "login/cta", on: "tap", action: "navigate", to: "home", transition: { type: "push", duration: 250 } }],
      label: "flow link login/cta",
    });
    expect(sent("flow link", { from: "login/cta", on: "tap", action: "overlay", to: "sheet", position: "bottom" }, started).batch).toEqual([
      { op: "flow.link", from: "login/cta", on: "tap", action: "overlay", to: "sheet", position: "bottom" },
    ]);
    expect(sent("flow unlink", { from: "login/cta", on: "tap" }).batch).toEqual([{ op: "flow.unlink", from: "login/cta", on: "tap" }]);
    expect(sent("flow start", { screen: "login" }).batch).toEqual([{ op: "flow.start", screen: "login" }]);
    expect(errorsOf("flow link", { from: "login/cta", on: "tap", action: "navigate", transition: "push" }).transition).toContain("push:250");
    expect(errorsOf("flow link", { from: "login/cta", on: "tap", action: "navigate", transition: "wipe:250" }).transition).toContain("instant");
  });

  it("snippet insert names the snippet's id after the snippet when no id is given", () => {
    expect(sent("snippet insert", { screen: "login", name: "app-bar", parent: "root" })).toEqual({
      batch: [{ op: "snippet.insert", screen: "login", parent: "root", snippet: "app-bar", id: "app-bar" }],
      label: "snippet insert login",
    });
    expect(sent("snippet insert", { screen: "login", name: "card", parent: "login/root", id: "promo", index: "1", set: "title=Hi" }).batch).toEqual([
      { op: "snippet.insert", screen: "login", parent: "root", snippet: "card", id: "promo", index: 1, params: { title: "Hi" } },
    ]);
  });

  it("apply sends the ops of a two-op file as they are, in one batch", () => {
    const ops = [
      { op: "node.set", screen: "login", id: "title", set: { text: "A" } },
      { op: "node.set", screen: "login", id: "cta", set: { text: "B" } },
    ];
    expect(sent("apply", { source: JSON.stringify(ops, null, 2) })).toEqual({ batch: ops, label: "apply 2 ops" });
    expect(errorsOf("apply", { source: '{"op":"node.set"}' }).source).toContain("array of ops");
    expect(errorsOf("apply", { source: '[{"screen":"login"}]' }).source).toContain('"op"');
    expect(errorsOf("apply", { source: "[]" }).source).toContain("at least one");
  });

  it("device add from JSON", () => {
    const device = { id: "my-phone", name: "My phone", platform: "android", width: 360, height: 800, density: 3 };
    expect(sent("device add", { source: JSON.stringify(device) })).toEqual({
      batch: [{ op: "device.add", device }],
      label: "device add my-phone",
    });
    expect(errorsOf("device add", { source: "" }).source).toContain("--from-adb");
  });

  it("undo and redo go to the history, one step unless asked", () => {
    expect(prepare(cmd("undo"), {})).toEqual({ ok: true, run: { kind: "history", way: "undo", steps: 1 } });
    expect(prepare(cmd("redo"), { steps: "3" })).toEqual({ ok: true, run: { kind: "history", way: "redo", steps: 3 } });
    expect(prepare(cmd("undo"), { steps: "0" })).toMatchObject({ ok: false });
  });

  it("never gives a label that starts with undo or redo", () => {
    for (const result of [prepare(cmd("node set"), { node: "login/title", pairs: "a=b" })]) {
      if (result.ok && result.run.kind === "send") expect(result.run.label).not.toMatch(/^(undo|redo) /);
    }
  });

  it("cuts the label at 80 characters", () => {
    const label = sent("annotation add", { node: `login/${"a".repeat(120)}`, text: "x" }).label;
    expect(Array.from(label).length).toBe(80);
  });
});

describe("the exact command line of a terminal command", () => {
  it("lists the positional arguments, then the flags, in the CLI's own order", () => {
    expect(commandLine(cmd("compare"), { screen: "login", target: "web", format: "html", strict: true })).toBe(
      "protodactyl compare login --target web --format html --strict",
    );
  });

  it("quotes what a shell would split", () => {
    expect(commandLine(cmd("render"), { screen: "login", out: "my shots/login.png" })).toBe('protodactyl render login --out "my shots/login.png"');
  });

  it("shows a missing required argument as a placeholder", () => {
    expect(commandLine(cmd("capture web"), { url: "http://localhost:3000" })).toBe("protodactyl capture web <screen> --url http://localhost:3000");
  });

  it("leaves out empty and false values", () => {
    expect(commandLine(cmd("render"), { screen: "", all: false, out: "" })).toBe("protodactyl render");
  });

  it("is the whole command for a command with nothing to fill", () => {
    expect(commandLine(cmd("validate"), {})).toBe("protodactyl validate");
    expect(commandLine(cmd("screen list"), {})).toBe("protodactyl screen list");
  });

  it("splits one pair per line for a command that takes pairs", () => {
    expect(commandLine(cmd("node set"), { node: "login/title", pairs: "text=Hello world\nopacity=0.5" })).toBe(
      'protodactyl node set login/title "text=Hello world" opacity=0.5',
    );
  });

  it("covers a command that writes outside the editor", () => {
    expect(commandLine(cmd("import web"), { screen: "login", capture: "captures/login" })).toBe("protodactyl import web login --capture captures/login");
    expect(commandLine(cmd("device add"), { "from-adb": true })).toBe("protodactyl device add --from-adb");
  });
});

describe("pair lines are read the way the CLI reads key=value", () => {
  const set = (pairs: string) => (sent("node set", { node: "login/title", pairs }).batch[0] as { set: Record<string, unknown> }).set;

  it("keeps leading and trailing spaces in a value", () => {
    expect(set("text= padded ")).toEqual({ text: " padded " });
    expect(set("text=  two  ")).toEqual({ text: "  two  " });
  });

  it("keeps inner spaces, an equals sign inside the value, and an empty value", () => {
    expect(set("text=a  b")).toEqual({ text: "a  b" });
    expect(set("src=x=y=z")).toEqual({ src: "x=y=z" });
    expect(set("text=")).toEqual({ text: "" });
  });

  it("reads a value that is JSON as JSON, spaces around it included, and anything else as the raw text", () => {
    expect(set("meta= {\"a\": 1} ")).toEqual({ meta: { a: 1 } });
    expect(set("opacity=0.5")).toEqual({ opacity: 0.5 });
    expect(set("text=\"quoted\"")).toEqual({ text: "quoted" });
    expect(set("text=not json ")).toEqual({ text: "not json " });
  });

  it("takes the key as typed up to the first equals sign, with no trimming", () => {
    expect(Object.keys(set("a.b=1"))).toEqual(["a.b"]);
    expect(Object.keys(set(" text=1"))).toEqual([" text"]);
  });

  it("skips blank lines, strips a carriage return, and a later line for a key replaces an earlier one", () => {
    expect(set("text=a\r\n\r\n   \nfill=b\r\ntext=c ")).toEqual({ text: "c ", fill: "b" });
  });

  it("refuses a line with no equals sign or an empty key", () => {
    expect(errorsOf("node set", { node: "login/title", pairs: "text" }).pairs).toContain("key=value");
    expect(errorsOf("node set", { node: "login/title", pairs: "=x" }).pairs).toContain("missing key");
  });

  it("is the same for every command that takes pairs", () => {
    const padded = " padded ";
    expect(sent("screen set", { id: "login", pairs: `name=${padded}` }).batch).toEqual([{ op: "screen.set", screen: "login", set: { name: padded } }]);
    expect(sent("config set", { pairs: `name=${padded}` }).batch).toEqual([{ op: "manifest.set", set: { name: padded } }]);
    expect(
      sent("node add", { screen: "login", parent: "root", type: "text", id: "t1", set: `text=${padded}` }).batch[1],
    ).toEqual({ op: "node.set", screen: "login", id: "t1", set: { text: padded } });
    expect(sent("snippet insert", { screen: "login", name: "card", parent: "root", set: `title=${padded}` }).batch[0]).toMatchObject({
      params: { title: padded },
    });
    const view = viewOf({ "screens/login.json": { states: {} } });
    expect(sent("state override", { screen: "login", state: "empty", node: "title", pairs: `text=${padded}` }, view).batch).toEqual([
      { op: "state.override", screen: "login", state: "empty", override: { target: "title", set: { text: padded } } },
    ]);
    expect(sent("component set", { id: "card", pairs: `base.text=${padded}` }).batch).toEqual([
      { op: "component.set", id: "card", set: { "base.text": padded } },
    ]);
  });

  it("puts a padded pair on the command line to copy the way the shell would take it", () => {
    expect(commandLine(cmd("node set"), { node: "login/title", pairs: "text= padded " })).toBe('protodactyl node set login/title "text= padded "');
  });
});

const SAMPLE: Record<string, Record<string, string | boolean>> = {
  "annotation add": { node: "login/title", text: "note" },
  "annotation rm": { node: "login/title" },
  apply: { source: '[{"op":"node.set","screen":"login","id":"title","set":{"text":"x"}}]' },
  "component add": { source: '{"id":"card"}' },
  "component put": { source: '{"id":"card"}' },
  "component rm": { id: "card" },
  "component set": { id: "card", node: "title", pairs: "text=x" },
  "config set": { pairs: "name=x" },
  "device add": { source: '{"id":"pocket"}' },
  "flow link": { from: "login/cta", on: "tap", action: "navigate", to: "home", url: "https://x.test", state: "s", transition: "push:250", position: "center" },
  "flow start": { screen: "login" },
  "flow unlink": { from: "login/cta", on: "tap" },
  "node add": { screen: "login", parent: "root", type: "text", id: "t1", index: "0", set: "text=x" },
  "node dup": { node: "login/title", new_id: "title2" },
  "node mv": { node: "login/title", parent: "root", index: "0" },
  "node rm": { node: "login/title", cascade: true },
  "node set": { node: "login/title", pairs: "text=x" },
  "node unset": { node: "login/title", keys: "fill" },
  "screen add": { id: "s1", device: "pixel-8", name: "S", from: "login" },
  "screen put": { source: '{"id":"s1"}' },
  "screen rename": { id: "login", to: "signin" },
  "screen rm": { id: "login", cascade: true },
  "screen set": { id: "login", pairs: "name=x" },
  "snippet insert": { screen: "login", name: "card", parent: "root", id: "c1", index: "0", set: "title=x" },
  "state add": { screen: "login", state: "empty" },
  "state add-node": { screen: "login", state: "empty", parent: "root", index: "0", node: '{"id":"n1","type":"text"}' },
  "state override": { screen: "login", state: "empty", node: "title", pairs: "text=x" },
  "state remove-node": { screen: "login", state: "empty", node: "title" },
  "state replace-node": { screen: "login", state: "empty", node: "title", with: '{"id":"n1","type":"text"}' },
  "state rm": { screen: "login", state: "empty", cascade: true },
  "token rename": { from: "color.a", to: "color.b" },
  "token rm": { path: "color.a" },
  "token set": { path: "color.a", value: "#fff", mode: "dark", type: "color" },
};

function gaps(list: CliCommand[]): string[] {
  const found: string[] = [];
  for (const command of list) {
    if (!(command.name in SAMPLE)) continue;
    const offered = fieldsFor(command).map((field) => field.name);
    const excluded = { ...EXCLUDED_ARGS["*"], ...EXCLUDED_ARGS[command.name] };
    for (const arg of command.args) {
      if (!offered.includes(arg.name) && !(arg.name in excluded)) found.push(`${command.name}: ${arg.name} has no field and no exclusion`);
    }
    const values = { ...SAMPLE[command.name] };
    for (const name of offered) if (!(name in values)) values[name] = "1";
    for (const name of unreadFields(command, values)) found.push(`${command.name}: ${name} is shown but never read`);
  }
  return found;
}

describe("the flags and arguments of the CLI against the forms", () => {
  it("has a sample for every mapped command", () => {
    expect(MAPPED_COMMANDS.filter((name) => !(name in SAMPLE))).toEqual([]);
  });

  it("offers every argument as a field that its mapper reads, or lists it as excluded", () => {
    expect(gaps(commands)).toEqual([]);
  });

  it("fails when the description gains a flag that no form reads", () => {
    const grown = commands.map((entry) =>
      entry.name === "node set" ? { ...entry, args: [...entry.args, { name: "made-up", required: false, kind: "flag" as const, help: "x" }] } : entry,
    );
    expect(gaps(grown)).toEqual(["node set: made-up is shown but never read"]);
  });

  it("offers an argument again once it is no longer excluded, and then names it", () => {
    const saved = EXCLUDED_ARGS["*"]["dry-run"];
    delete EXCLUDED_ARGS["*"]["dry-run"];
    try {
      expect(gaps(commands.filter((entry) => entry.name === "node set"))).toEqual(["node set: dry-run is shown but never read"]);
    } finally {
      EXCLUDED_ARGS["*"]["dry-run"] = saved;
    }
  });

  it("gives every exclusion a reason and names only arguments the command has", () => {
    for (const [name, table] of Object.entries(EXCLUDED_ARGS)) {
      for (const [arg, reason] of Object.entries(table)) {
        expect(reason.length, `${name} ${arg}`).toBeGreaterThan(15);
        if (name !== "*") expect(cmd(name).args.map((entry) => entry.name), name).toContain(arg);
      }
    }
  });

  it("lists the flags it leaves out: dry-run, expect-rev, steps on undo and redo, the phone options of device add", () => {
    expect(Object.keys(EXCLUDED_ARGS["*"]).sort()).toEqual(["dry-run", "expect-rev"]);
    expect(Object.keys(EXCLUDED_ARGS.undo)).toEqual(["steps"]);
    expect(Object.keys(EXCLUDED_ARGS.redo)).toEqual(["steps"]);
    expect(Object.keys(EXCLUDED_ARGS["device add"]).sort()).toEqual(["from-adb", "id", "serial"]);
  });
});

describe("the words a person searches with", () => {
  it("come from data: every command has keywords, and each verb and noun carries its plain words", () => {
    for (const name of [...MAPPED_COMMANDS, "undo", "redo", "history", "validate"]) expect(keywordsOf(cmd(name)).length, name).toBeGreaterThan(0);
    expect(keywordsOf(cmd("node rm"))).toEqual(expect.arrayContaining(["delete", "remove"]));
    expect(keywordsOf(cmd("screen add"))).toEqual(expect.arrayContaining(["new", "create"]));
    expect(keywordsOf(cmd("node dup"))).toEqual(expect.arrayContaining(["duplicate", "copy"]));
    expect(keywordsOf(cmd("token set"))).toEqual(expect.arrayContaining(["colour", "color"]));
    expect(keywordsOf(cmd("undo"))).toEqual(expect.arrayContaining(["revert"]));
  });
});

describe("what a form trims and what it sends as typed", () => {
  const padded = (value: string) => ` ${value} `;
  const view = viewOf({
    "tokens.json": { $modes: ["light", "dark"] },
    "components/card.json": { base: { id: "title", children: [] } },
    "screens/login.json": { states: {} },
  });

  function strings(value: unknown, into: string[] = []): string[] {
    if (typeof value === "string") into.push(value);
    else if (Array.isArray(value)) value.forEach((entry) => strings(entry, into));
    else if (value && typeof value === "object") Object.values(value).forEach((entry) => strings(entry, into));
    return into;
  }

  it("sends a content field untrimmed and every other single-line field trimmed, for every command", () => {
    for (const name of MAPPED_COMMANDS) {
      const command = cmd(name);
      const values: Record<string, string | boolean> = { ...SAMPLE[name] };
      const content: string[] = [];
      for (const field of fieldsFor(command)) {
        if (field.input !== "text" || typeof values[field.name] !== "string") continue;
        const isContent = (CONTENT_FIELDS[name] ?? []).includes(field.name);
        expect(field.trim, `${name} ${field.name}`).toBe(!isContent);
        values[field.name] = padded(values[field.name] as string);
        if (isContent) content.push(values[field.name] as string);
      }
      const batch = sent(name, values, view).batch;
      const loose = strings(batch).filter((entry) => entry !== entry.trim());
      expect(new Set(loose), name).toEqual(new Set(content));
    }
  });

  it("lists as content the free-text values the CLI takes as typed", () => {
    expect(CONTENT_FIELDS).toEqual({
      "annotation add": ["text"],
      "flow link": ["url"],
      "screen add": ["name"],
      "token set": ["value"],
    });
  });

  it("screen add writes a padded name as typed and trims the ids around it", () => {
    expect(sent("screen add", { id: " s1 ", name: "  X  ", device: " pixel-8 ", from: " login " }).batch).toEqual([
      { op: "screen.add", id: "s1", device: "pixel-8", name: "  X  ", from: "login" },
    ]);
  });

  it("flow link writes the url as typed and trims the target and the state, which are ids", () => {
    const op = sent("flow link", { from: "login/cta", on: "tap", action: "open-url", url: " https://x.test/a ", to: " home ", state: " s " }).batch[0];
    expect(op).toMatchObject({ url: " https://x.test/a ", to: "home", state: "s" });
  });

  it("trims the ids and addresses a stray space would break", () => {
    expect(sent("node dup", { node: " login/title ", new_id: " t2 " }).batch).toEqual([{ op: "node.dup", screen: "login", id: "title", newId: "t2" }]);
    expect(sent("screen rename", { id: " login ", to: " signin " }).batch).toEqual([{ op: "screen.rename", id: "login", to: "signin" }]);
    expect(sent("token rm", { path: " color.a " }).batch).toEqual([{ op: "token.rm", path: "color.a" }]);
  });

  it("says in the reason for dry-run what a person does instead", () => {
    expect(EXCLUDED_ARGS["*"]["dry-run"]).toContain("--dry-run in a terminal");
    expect(EXCLUDED_ARGS["*"]["dry-run"]).not.toContain("command line to copy");
  });
});
