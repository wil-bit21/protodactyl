import type { Op } from "../api";
import { newLinkPlan } from "../flow-links";
import type { Plan } from "../ops";

export interface CommandArg {
  name: string;
  required: boolean;
  kind: "positional" | "flag";
  help: string;
  values?: string[];
}

export interface CliCommand {
  name: string;
  about: string;
  usage: string;
  args: CommandArg[];
  writes: boolean;
}

export type FieldInput = "text" | "textarea" | "select" | "checkbox";

export interface FormField {
  name: string;
  label: string;
  required: boolean;
  input: FieldInput;
  values?: string[];
  help: string;
  positional: boolean;
  trim: boolean;
  placeholder?: string;
}

export type FormValues = Record<string, string | boolean>;

export type Run =
  | { kind: "send"; batch: Op[]; label: string }
  | { kind: "plan"; plan: Plan; label: string }
  | { kind: "history"; way: "undo" | "redo"; steps: number };

export type Prepared = { ok: true; run: Run } | { ok: false; errors: Record<string, string> };

export type Behaviour = "form" | "history" | "terminal" | "editor";

export const LABEL_LIMIT = 80;

export const NODE_TYPES = ["frame", "text", "rect", "ellipse", "line", "vector", "image", "icon", "instance", "group"];
export const TOKEN_TYPES = ["color", "dimension", "number", "typography", "fontFamily", "fontWeight", "duration", "shadow"];
const TRANSITION_TYPES = ["instant", "push", "slide", "dissolve"];

export const BOOLEAN_FLAGS = new Set([
  "all",
  "frame",
  "no-system-ui",
  "dry-run",
  "full",
  "as-is",
  "strict",
  "harness",
  "structural",
  "open",
  "no-open",
  "replace",
  "cascade",
  "force",
  "wire",
  "maven-local",
  "from-adb",
]);

export const TERMINAL_WRITES: Record<string, string> = {
  sketch: "it reads a sketch file or what you type in the terminal",
  "component pull": "it reads another project folder on disk",
  init: "it creates a new project in the folder you run it in",
  migrate: "it rewrites project files from an older schema, which an editor undo cannot bring back",
  "import compose": "it reads a screenshot and an element dump from a capture folder on disk",
  "import flutter": "it reads a screenshot and an element dump from a capture folder on disk",
  "import rn": "it reads a screenshot and an element dump from a capture folder on disk",
  "import web": "it reads a screenshot and an element dump from a capture folder on disk",
  "scaffold web": "it checks the screen against your page and prints the tagging steps for your app",
};

export const EDITOR_COMMANDS: Record<string, string> = {
  history: "open-activity",
  validate: "open-problems",
};

export const COMMAND_NOTES: Record<string, string> = {
  "device add": "To read the profile from a connected phone, run: protodactyl device add --from-adb",
};

export const EXCLUDED_ARGS: Record<string, Record<string, string>> = {
  "*": {
    "dry-run": "a form makes the change at once as one undo step you can reverse; to see the diff first, run the same command with --dry-run in a terminal",
    "expect-rev": "the editor sends the file revisions it loaded with every change, so a revision is never typed",
  },
  undo: { steps: "the palette undoes one step each time; choose it again to go further back" },
  redo: { steps: "the palette redoes one step each time; choose it again to go further forward" },
  "device add": {
    "from-adb": "it reads the profile from a connected phone, which only a terminal can do",
    id: "it names the profile read from a phone with --from-adb, which only a terminal can do",
    serial: "it picks which phone --from-adb reads, which only a terminal can do",
  },
};

export const REFUSAL_FIELDS: Record<string, Record<string, string>> = {
  "token set": { INVALID_VALUE: "value" },
};

export const CONTENT_FIELDS: Record<string, string[]> = {
  "annotation add": ["text"],
  "flow link": ["url"],
  "screen add": ["name"],
  "token set": ["value"],
};

function isContent(command: string, arg: string): boolean {
  return (CONTENT_FIELDS[command] ?? []).includes(arg);
}

function isExcluded(command: string, arg: string): boolean {
  return arg in EXCLUDED_ARGS["*"] || arg in (EXCLUDED_ARGS[command] ?? {});
}

const SYNONYMS: Record<string, string[]> = {
  rm: ["delete", "remove", "erase"],
  remove: ["delete", "rm", "erase"],
  add: ["new", "create", "insert", "make", "build"],
  insert: ["add", "place"],
  put: ["replace", "save", "overwrite"],
  dup: ["duplicate", "copy", "clone"],
  mv: ["move", "reorder", "reparent"],
  set: ["change", "edit", "update"],
  unset: ["clear", "reset", "drop"],
  rename: ["change name", "relabel"],
  link: ["connect"],
  unlink: ["disconnect"],
  override: ["change", "vary"],
  start: ["first", "begin"],
  apply: ["run", "batch"],
  node: ["layer", "element", "widget"],
  token: ["colour", "color", "design", "variable", "theme"],
  screen: ["page", "view"],
  state: ["variant", "loading", "empty"],
  component: ["reusable", "widget"],
  flow: ["navigation", "prototype"],
  annotation: ["note", "comment"],
  device: ["phone", "profile"],
  config: ["settings", "manifest", "project"],
  snippet: ["template", "reuse"],
};

const COMMAND_KEYWORDS: Record<string, string[]> = {
  "node set": [
    "colour",
    "color",
    "fill",
    "text",
    "opacity",
    "size",
    "property",
    "hide",
    "show",
    "visible",
    "visibility",
    "padding",
    "margin",
    "gap",
    "spacing",
    "layout",
    "radius",
    "stroke",
    "border",
    "shadow",
    "font",
    "width",
    "height",
    "resize",
    "align",
  ],
  "node mv": ["up", "down", "order", "position", "front", "forward", "backward"],
  "token set": ["colour", "color", "value", "new", "create", "add"],
  "flow link": ["screen", "page", "navigate", "button", "tap", "prototype"],
  "flow start": ["set", "first", "entry", "launch", "screen", "home"],
  render: ["png", "image", "screenshot", "export", "picture", "preview"],
  compare: ["diff", "screenshot", "pixel", "difference"],
  undo: ["revert", "back", "step back"],
  redo: ["again", "forward"],
  history: ["activity", "log", "recent", "edits"],
  validate: ["problems", "errors", "warnings", "check"],
};

export function keywordsOf(command: CliCommand): string[] {
  const own = command.name.split(/[\s-]+/).flatMap((word) => SYNONYMS[word] ?? []);
  return [...own, ...(COMMAND_KEYWORDS[command.name] ?? [])];
}

const JSON_FIELDS: Record<string, string[]> = {
  apply: ["source"],
  "screen put": ["source"],
  "component add": ["source"],
  "component put": ["source"],
  "device add": ["source"],
  "state add-node": ["node"],
  "state replace-node": ["with"],
};

const LINE_FIELDS = new Set(["pairs"]);
const WORD_FIELDS = new Set(["keys", "query"]);
const NODE_ID = /^[a-z0-9]+(-[a-z0-9]+)*$/;

function humanise(name: string): string {
  return name.replace(/[-_]/g, " ");
}

function selectValues(command: CliCommand, arg: CommandArg): string[] | undefined {
  if (arg.values?.length) return arg.values;
  if (command.name === "node add" && arg.name === "type") return NODE_TYPES;
  if (command.name === "token set" && arg.name === "type") return TOKEN_TYPES;
  return undefined;
}

function isRepeatedPairs(command: CliCommand, arg: CommandArg): boolean {
  return arg.name === "set" && (command.name === "node add" || command.name === "snippet insert");
}

export function fieldsFor(command: CliCommand): FormField[] {
  const terminal = behaviourOf(command) === "terminal";
  const jsonFields = JSON_FIELDS[command.name] ?? [];
  const fields: FormField[] = [];
  for (const arg of command.args) {
    if (!terminal && isExcluded(command.name, arg.name)) continue;
    const values = selectValues(command, arg);
    const positional = arg.kind === "positional";
    const base = { name: arg.name, required: arg.required, help: arg.help, positional, label: humanise(arg.name) };
    if (arg.kind === "flag" && BOOLEAN_FLAGS.has(arg.name)) {
      fields.push({ ...base, input: "checkbox", trim: false });
    } else if (values) {
      fields.push({ ...base, input: "select", values, trim: true });
    } else if (LINE_FIELDS.has(arg.name) || isRepeatedPairs(command, arg)) {
      fields.push({ ...base, label: "key=value pairs", input: "textarea", trim: false, placeholder: "text=Hello\nlayout.gap=8" });
    } else if (WORD_FIELDS.has(arg.name)) {
      fields.push({ ...base, input: "textarea", trim: false, placeholder: "fill radius" });
    } else if (jsonFields.includes(arg.name)) {
      fields.push({ ...base, label: "JSON", input: "textarea", trim: false, placeholder: "{ }" });
    } else {
      fields.push({ ...base, input: "text", trim: !isContent(command.name, arg.name), placeholder: arg.name === "transition" ? "push:250" : undefined });
    }
  }
  return fields;
}

export function behaviourOf(command: CliCommand): Behaviour {
  if (command.name === "undo" || command.name === "redo") return "history";
  if (command.name in EDITOR_COMMANDS) return "editor";
  if (MAPPED_COMMANDS.includes(command.name)) return "form";
  return "terminal";
}

function textOf(values: FormValues, name: string, trim = true): string {
  const value = values[name];
  if (typeof value !== "string") return "";
  return trim ? value.trim() : value;
}

function lines(text: string): string[] {
  return text.split(/\r?\n/).filter((line) => line.trim().length > 0);
}

function words(text: string): string[] {
  return text.split(/\s+/).filter((word) => word.length > 0);
}

function quote(value: string): string {
  if (/^[A-Za-z0-9_@%+=:,./-]+$/.test(value)) return value;
  return `"${value.replace(/(["\\])/g, "\\$1")}"`;
}

export function commandLine(command: CliCommand, values: FormValues): string {
  const parts = ["protodactyl", ...command.name.split(" ")];
  for (const arg of command.args) {
    if (arg.kind !== "positional") continue;
    const raw = textOf(values, arg.name, false);
    if (LINE_FIELDS.has(arg.name)) parts.push(...lines(raw).map(quote));
    else if (WORD_FIELDS.has(arg.name)) parts.push(...words(raw).map(quote));
    else if (raw.trim()) parts.push(quote(raw.trim()));
    else if (arg.required) parts.push(`<${arg.name}>`);
  }
  for (const arg of command.args) {
    if (arg.kind !== "flag") continue;
    const flag = `--${arg.name}`;
    if (BOOLEAN_FLAGS.has(arg.name)) {
      if (values[arg.name] === true) parts.push(flag);
      continue;
    }
    const raw = textOf(values, arg.name, false);
    if (isRepeatedPairs(command, arg)) {
      for (const pair of lines(raw)) parts.push(flag, quote(pair));
    } else if (raw.trim()) {
      parts.push(flag, quote(raw.trim()));
    } else if (arg.required) {
      parts.push(flag, `<${arg.name}>`);
    }
  }
  return parts.join(" ");
}

export function parseCliValue(raw: string): unknown {
  try {
    return JSON.parse(raw);
  } catch {
    return raw;
  }
}

function cut(label: string): string {
  return Array.from(label).slice(0, LABEL_LIMIT).join("");
}

class Form {
  errors: Record<string, string> = {};
  touched = new Set<string>();

  constructor(
    readonly command: CliCommand,
    readonly values: FormValues,
  ) {}

  str(name: string): string {
    this.touched.add(name);
    return textOf(this.values, name);
  }

  raw(name: string): string {
    this.touched.add(name);
    return textOf(this.values, name, false);
  }

  bool(name: string): boolean {
    this.touched.add(name);
    return this.values[name] === true;
  }

  fail(name: string, message: string): void {
    if (!(name in this.errors)) this.errors[name] = message;
  }

  failed(name: string): boolean {
    return name in this.errors;
  }

  address(name: string): { screen: string; id: string } | null {
    const text = this.str(name);
    if (!text || this.failed(name)) return null;
    const at = text.indexOf("/");
    const screen = at === -1 ? "" : text.slice(0, at);
    const id = at === -1 ? "" : text.slice(at + 1);
    if (!NODE_ID.test(screen) || !NODE_ID.test(id)) {
      this.fail(name, `invalid node address "${text}". Node addresses look like "screen/node", e.g. "home/card-burger"`);
      return null;
    }
    return { screen, id };
  }

  parent(name: string, screen: string): string | null {
    const text = this.str(name);
    if (!text || this.failed(name)) return null;
    if (!text.includes("/")) return text;
    const address = this.address(name);
    if (!address) return null;
    if (address.screen !== screen) {
      this.fail(name, `parent "${text}" is on another screen. Use a node id on the same screen, for example root or ${screen}/root`);
      return null;
    }
    return address.id;
  }

  index(name: string): number | undefined {
    const text = this.str(name);
    if (!text) return undefined;
    if (!/^\d+$/.test(text)) {
      this.fail(name, `index must be a whole number, 0 or more, got "${text}"`);
      return undefined;
    }
    return Number(text);
  }

  pairs(name: string): Record<string, unknown> | null {
    const items = lines(this.raw(name));
    if (!items.length || this.failed(name)) return null;
    const out: Record<string, unknown> = {};
    for (const item of items) {
      const at = item.indexOf("=");
      if (at === -1) {
        this.fail(name, `expected key=value, got "${item}". Write each pair as key=value on its own line, for example text=Hello`);
        return null;
      }
      if (at === 0) {
        this.fail(name, `missing key in "${item}". Write each pair as key=value on its own line, for example text=Hello`);
        return null;
      }
      out[item.slice(0, at)] = parseCliValue(item.slice(at + 1));
    }
    return out;
  }

  json(name: string): unknown {
    const text = this.raw(name).trim();
    if (!text || this.failed(name)) return undefined;
    try {
      return JSON.parse(text);
    } catch (error) {
      this.fail(name, `not valid JSON: ${error instanceof Error ? error.message : String(error)}`);
      return undefined;
    }
  }

  object(name: string, what: string, idRequired: boolean): Record<string, unknown> | null {
    const parsed = this.json(name);
    if (parsed === undefined) return null;
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      this.fail(name, `the ${what} must be a JSON object`);
      return null;
    }
    const record = parsed as Record<string, unknown>;
    if (idRequired && (typeof record.id !== "string" || !record.id)) {
      this.fail(name, `the ${what} needs an "id"`);
      return null;
    }
    return record;
  }
}

function send(command: string, first: string, batch: Op[]): Run {
  return { kind: "send", batch, label: cut(first ? `${command} ${first}` : command) };
}

function firstPositional(form: Form): string {
  for (const arg of form.command.args) {
    if (arg.kind !== "positional") continue;
    const value = form.raw(arg.name).trim();
    if (!value) continue;
    if (LINE_FIELDS.has(arg.name)) return lines(value)[0] ?? "";
    if (WORD_FIELDS.has(arg.name)) return words(value)[0] ?? "";
    return value;
  }
  return "";
}

type Mapper = (form: Form) => Run | null;

const withOptional = (op: Op, entries: Record<string, unknown>): Op => {
  for (const [key, value] of Object.entries(entries)) {
    if (value !== undefined && value !== "") op[key] = value;
  }
  return op;
};

const MAPPERS: Record<string, Mapper> = {
  "annotation add": (form) => {
    const node = form.address("node");
    const text = form.raw("text");
    if (!node) return null;
    return send(form.command.name, form.str("node"), [{ op: "annotation.add", screen: node.screen, target: node.id, text }]);
  },
  "annotation rm": (form) => {
    const node = form.address("node");
    if (!node) return null;
    return send(form.command.name, form.str("node"), [{ op: "annotation.rm", screen: node.screen, target: node.id }]);
  },
  apply: (form) => {
    const parsed = form.json("source");
    if (parsed === undefined) return null;
    if (!Array.isArray(parsed)) {
      form.fail("source", "expected a JSON array of ops, for example [{\"op\": \"node.set\", ...}]");
      return null;
    }
    if (!parsed.length) {
      form.fail("source", "the array holds no ops: add at least one");
      return null;
    }
    for (let index = 0; index < parsed.length; index += 1) {
      const item = parsed[index] as Record<string, unknown> | null;
      if (typeof item !== "object" || item === null || typeof item.op !== "string") {
        form.fail("source", `op ${index} needs an "op" field; every op looks like {"op": "node.set", ...}`);
        return null;
      }
    }
    return { kind: "send", batch: parsed as Op[], label: cut(`apply ${parsed.length} ${parsed.length === 1 ? "op" : "ops"}`) };
  },
  "component add": (form) => {
    const component = form.object("source", "component", true);
    if (!component) return null;
    return send(form.command.name, String(component.id), [{ op: "component.add", component }]);
  },
  "component put": (form) => {
    const component = form.object("source", "component", true);
    if (!component) return null;
    return send(form.command.name, String(component.id), [{ op: "component.put", component }]);
  },
  "component rm": (form) => {
    const id = form.str("id");
    return send(form.command.name, id, [{ op: "component.rm", id }]);
  },
  "component set": (form) => {
    const id = form.str("id");
    const node = form.str("node");
    const pairs = form.pairs("pairs");
    if (!pairs) return null;
    const label = cut(`component set ${id}`);
    if (!node) return { kind: "send", batch: [{ op: "component.set", id, set: pairs }], label };
    const plan: Plan = (view) => {
      const file = view.file(`components/${id}.json`);
      if (!file || typeof file !== "object") return { refused: `component "${id}" not found`, label };
      const trail = trailTo(file.base, node, ["base"]);
      if (!trail) {
        const ids = idsIn(file.base);
        return { refused: `component "${id}" has no node "${node}". The nodes in ${id} are: ${ids.join(", ")}`, label };
      }
      const prefix = trail.join(".");
      const set = Object.fromEntries(Object.entries(pairs).map(([key, value]) => [`${prefix}.${key}`, value]));
      return { batch: [{ op: "component.set", id, set }], label };
    };
    return { kind: "plan", plan, label };
  },
  "config set": (form) => {
    const pairs = form.pairs("pairs");
    if (!pairs) return null;
    return send(form.command.name, firstPositional(form), [{ op: "manifest.set", set: pairs }]);
  },
  "device add": (form) => {
    if (!form.raw("source").trim()) {
      form.fail("source", "paste a device profile as JSON. To read it from a phone, run protodactyl device add --from-adb in a terminal");
      return null;
    }
    const device = form.object("source", "device profile", true);
    if (!device) return null;
    return send(form.command.name, String(device.id), [{ op: "device.add", device }]);
  },
  "flow link": (form) => {
    const from = form.address("from");
    if (!from) return null;
    const transition = form.str("transition");
    let parsed: { type: string; duration: number } | undefined;
    if (transition) {
      const at = transition.indexOf(":");
      const kind = at === -1 ? "" : transition.slice(0, at);
      const duration = at === -1 ? "" : transition.slice(at + 1);
      if (!TRANSITION_TYPES.includes(kind) || !/^\d+$/.test(duration)) {
        form.fail("transition", `invalid transition "${transition}". Use <type>:<ms>, for example push:250, with type one of ${TRANSITION_TYPES.join(", ")}`);
        return null;
      }
      parsed = { type: kind, duration: Number(duration) };
    }
    const delay = form.str("delay");
    if (delay && form.str("on") !== "after-delay") {
      form.fail("delay", "a delay only applies when on is after-delay. Choose after-delay, or leave the delay empty");
    } else if (delay && !/^\d+$/.test(delay)) {
      form.fail("delay", `enter the delay in milliseconds as a whole number, for example 1500, got "${delay}"`);
    }
    const op = withOptional(
      { op: "flow.link", from: form.str("from"), on: form.str("on"), action: form.str("action") },
      { to: form.str("to"), transition: parsed, position: form.str("position"), url: form.raw("url"), state: form.str("state"), delay: delay ? Number(delay) : undefined },
    );
    const label = cut(`${form.command.name} ${form.str("from")}`);
    return { kind: "plan", plan: newLinkPlan(op, label), label };
  },
  "flow start": (form) => send(form.command.name, form.str("screen"), [{ op: "flow.start", screen: form.str("screen") }]),
  "flow unlink": (form) => {
    if (!form.address("from")) return null;
    return send(form.command.name, form.str("from"), [{ op: "flow.unlink", from: form.str("from"), on: form.str("on") }]);
  },
  "node add": (form) => {
    const screen = form.str("screen");
    const parent = form.parent("parent", screen);
    const id = form.str("id");
    const index = form.index("index");
    const set = form.pairs("set");
    if (!NODE_ID.test(id)) {
      form.fail("id", `invalid id "${id}". Ids are lowercase letters and digits, with single dashes between words`);
      return null;
    }
    if (parent === null || form.failed("index") || form.failed("set")) return null;
    const add: Op = { op: "node.add", screen, parent, node: { id, type: form.str("type") } };
    if (index !== undefined) add.index = index;
    const batch: Op[] = [add];
    if (set) batch.push({ op: "node.set", screen, id, set });
    return send(form.command.name, screen, batch);
  },
  "node dup": (form) => {
    const node = form.address("node");
    if (!node) return null;
    return send(form.command.name, form.str("node"), [{ op: "node.dup", screen: node.screen, id: node.id, newId: form.str("new_id") }]);
  },
  "node mv": (form) => {
    const node = form.address("node");
    if (!node) return null;
    const parent = form.parent("parent", node.screen);
    const index = form.index("index");
    if (parent === null || form.failed("index")) return null;
    const op: Op = { op: "node.mv", screen: node.screen, id: node.id, parent };
    if (index !== undefined) op.index = index;
    return send(form.command.name, form.str("node"), [op]);
  },
  "node rm": (form) => {
    const node = form.address("node");
    if (!node) return null;
    const op: Op = { op: "node.rm", screen: node.screen, id: node.id };
    if (form.bool("cascade")) op.cascade = true;
    return send(form.command.name, form.str("node"), [op]);
  },
  "node set": (form) => {
    const node = form.address("node");
    const set = form.pairs("pairs");
    if (!node || !set) return null;
    return send(form.command.name, form.str("node"), [{ op: "node.set", screen: node.screen, id: node.id, set }]);
  },
  "node unset": (form) => {
    const node = form.address("node");
    if (!node) return null;
    return send(form.command.name, form.str("node"), [{ op: "node.unset", screen: node.screen, id: node.id, keys: words(form.raw("keys")) }]);
  },
  "screen add": (form) => {
    const id = form.str("id");
    const op = withOptional({ op: "screen.add", id }, { device: form.str("device"), name: form.raw("name"), from: form.str("from") });
    return send(form.command.name, id, [op]);
  },
  "screen put": (form) => {
    const screen = form.object("source", "screen", true);
    if (!screen) return null;
    return send(form.command.name, String(screen.id), [{ op: "screen.put", screen }]);
  },
  "screen rename": (form) => send(form.command.name, form.str("id"), [{ op: "screen.rename", id: form.str("id"), to: form.str("to") }]),
  "screen rm": (form) => {
    const op: Op = { op: "screen.rm", id: form.str("id") };
    if (form.bool("cascade")) op.cascade = true;
    return send(form.command.name, form.str("id"), [op]);
  },
  "screen set": (form) => {
    const pairs = form.pairs("pairs");
    if (!pairs) return null;
    return send(form.command.name, form.str("id"), [{ op: "screen.set", screen: form.str("id"), set: pairs }]);
  },
  "snippet insert": (form) => {
    const screen = form.str("screen");
    const parent = form.parent("parent", screen);
    const index = form.index("index");
    const params = form.pairs("set");
    if (parent === null || form.failed("index") || form.failed("set")) return null;
    const name = form.str("name");
    const op: Op = { op: "snippet.insert", screen, parent, snippet: name, id: form.str("id") || name };
    if (index !== undefined) op.index = index;
    if (params) op.params = params;
    return send(form.command.name, screen, [op]);
  },
  "state add": (form) => send(form.command.name, form.str("screen"), [{ op: "state.add", screen: form.str("screen"), state: form.str("state") }]),
  "state add-node": (form) => {
    const node = structuralNode(form, "node");
    const index = form.index("index");
    if (!node || form.failed("index")) return null;
    const override: Record<string, unknown> = { op: "add", target: form.str("parent") };
    if (index !== undefined) override.index = index;
    override.node = node;
    return send(form.command.name, form.str("screen"), [{ op: "state.override", screen: form.str("screen"), state: form.str("state"), override }]);
  },
  "state override": (form) => {
    const screen = form.str("screen");
    const state = form.str("state");
    const node = form.str("node");
    const pairs = form.pairs("pairs");
    if (!pairs) return null;
    return send(form.command.name, screen, [{ op: "state.override", screen, state, override: { target: node, set: pairs } }]);
  },
  "state remove-node": (form) =>
    send(form.command.name, form.str("screen"), [
      { op: "state.override", screen: form.str("screen"), state: form.str("state"), override: { op: "remove", target: form.str("node") } },
    ]),
  "state replace-node": (form) => {
    const node = structuralNode(form, "with");
    if (!node) return null;
    return send(form.command.name, form.str("screen"), [
      { op: "state.override", screen: form.str("screen"), state: form.str("state"), override: { op: "replace", target: form.str("node"), node } },
    ]);
  },
  "state rm": (form) => {
    const op: Op = { op: "state.rm", screen: form.str("screen"), state: form.str("state") };
    if (form.bool("cascade")) op.cascade = true;
    return send(form.command.name, form.str("screen"), [op]);
  },
  "token rename": (form) => send(form.command.name, form.str("from"), [{ op: "token.rename", from: form.str("from"), to: form.str("to") }]),
  "token rm": (form) => send(form.command.name, form.str("path"), [{ op: "token.rm", path: form.str("path") }]),
  "token set": (form) => {
    const path = form.str("path");
    const value = parseCliValue(form.raw("value"));
    const mode = form.str("mode");
    const type = form.str("type");
    const label = cut(`token set ${path}`);
    const plan: Plan = (view) => {
      const doc = view.file("tokens.json");
      const listed = doc && typeof doc === "object" ? (doc as Record<string, unknown>)["$modes"] : null;
      const modes = Array.isArray(listed) ? listed.filter((entry): entry is string => typeof entry === "string") : [];
      const asObject = typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
      const exact = !mode && asObject && modes.length > 0 && Object.keys(asObject).length === modes.length && modes.every((name) => name in asObject);
      const one = (entry: unknown, forMode: string): Op => {
        const op: Op = { op: "token.set", path, value: entry };
        if (forMode) op.mode = forMode;
        if (type) op.type = type;
        return op;
      };
      const batch = exact && asObject ? modes.map((name) => one(asObject[name], name)) : [one(value, mode)];
      return { batch, label };
    };
    return { kind: "plan", plan, label };
  },
};

function structuralNode(form: Form, name: string): Record<string, unknown> | null {
  const text = form.raw(name).trim();
  if (text.startsWith("@")) {
    form.fail(name, "paste the node as JSON here; reading it from a file with @path is for the terminal");
    return null;
  }
  return form.object(name, "node", true);
}

function trailTo(node: any, id: string, trail: string[]): string[] | null {
  if (!node || typeof node !== "object") return null;
  if (node.id === id) return trail;
  const children = Array.isArray(node.children) ? node.children : [];
  for (let index = 0; index < children.length; index += 1) {
    const found = trailTo(children[index], id, [...trail, "children", String(index)]);
    if (found) return found;
  }
  return null;
}

function idsIn(node: any): string[] {
  if (!node || typeof node !== "object") return [];
  const own = typeof node.id === "string" ? [node.id] : [];
  const children = Array.isArray(node.children) ? node.children : [];
  return [...own, ...children.flatMap(idsIn)];
}

export const MAPPED_COMMANDS: string[] = Object.keys(MAPPERS);

export function unreadFields(command: CliCommand, values: FormValues): string[] {
  const mapper = MAPPERS[command.name];
  if (!mapper) return [];
  const form = new Form(command, values);
  mapper(form);
  return fieldsFor(command)
    .map((field) => field.name)
    .filter((name) => !form.touched.has(name));
}

function missing(field: FormField): string {
  return `${field.label} is required`;
}

export function prepare(command: CliCommand, values: FormValues): Prepared {
  if (command.name === "undo" || command.name === "redo") {
    const text = textOf(values, "steps");
    const steps = text === "" ? 1 : /^\d+$/.test(text) ? Number(text) : 0;
    if (steps < 1) return { ok: false, errors: { steps: "steps must be a whole number, 1 or more" } };
    return { ok: true, run: { kind: "history", way: command.name, steps } };
  }
  const mapper = MAPPERS[command.name];
  if (!mapper) return { ok: false, errors: { _: `${command.name} runs in a terminal` } };
  const form = new Form(command, values);
  for (const field of fieldsFor(command)) {
    const value = values[field.name];
    if (field.input === "checkbox") continue;
    const text = typeof value === "string" ? value.trim() : "";
    if (!text) {
      if (field.required) form.fail(field.name, missing(field));
      continue;
    }
    if (field.values && !field.values.includes(text)) {
      form.fail(field.name, `"${text}" is not one of: ${field.values.join(", ")}`);
    }
  }
  const run = mapper(form);
  if (Object.keys(form.errors).length || !run) {
    return { ok: false, errors: Object.keys(form.errors).length ? form.errors : { _: "nothing to send" } };
  }
  return { ok: true, run };
}
