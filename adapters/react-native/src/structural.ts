import fs from "fs";
import path from "path";
import normalizeColor from "@react-native/normalize-colors";
import { Dimensions, PixelRatio, StyleSheet } from "react-native";
import type { StyleProp, TextStyle, ViewStyle } from "react-native";

type JsonNode = {
  type: string;
  props: Record<string, unknown>;
  children: Array<JsonNode | string> | null;
};

type Rendered = { toJSON(): JsonNode | JsonNode[] | string | null };

export interface CaptureStructureOptions {
  screen: string;
  state: string;
  device: string;
  out: string;
  viewport?: Viewport;
}

export interface Viewport {
  width: number;
  height: number;
  density: number;
}

export interface CapturedStyle {
  background?: string;
  color?: string;
  borderColor?: string;
  fontSize?: number;
  lineHeight?: number;
  radius?: number;
  borderWidth?: number;
  opacity?: number;
  fontWeight?: number;
  fontFamily?: string;
  padding?: [number, number, number, number];
  gap?: number;
}

export interface CapturedElement {
  id: string | null;
  nativeType: string;
  role: string;
  bounds: [number, number, number, number] | null;
  text: string | null;
  style: CapturedStyle;
  styleSource: "exact";
  visible?: boolean;
  children: CapturedElement[];
}

export interface Capture {
  schema: "protodactyl.capture/1";
  source: "rn-structural";
  adapter: { name: string; version: string; frameworkVersion?: string };
  screen: string;
  state: string;
  device: string;
  viewport: Viewport;
  image: null;
  systemUi: "excluded";
  elements: CapturedElement[];
}

function hex2(n: number): string {
  return Math.max(0, Math.min(255, Math.round(n)))
    .toString(16)
    .padStart(2, "0")
    .toUpperCase();
}

function toHex(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  let packed: number | null | undefined;
  try {
    packed = normalizeColor(value.trim());
  } catch {
    return undefined;
  }
  if (typeof packed !== "number") return undefined;
  const rgba = packed >>> 0;
  const alpha = rgba & 0xff;
  const out =
    "#" + hex2(rgba >>> 24) + hex2((rgba >>> 16) & 0xff) + hex2((rgba >>> 8) & 0xff);
  return alpha < 255 ? out + hex2(alpha) : out;
}

function num(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function weight(value: unknown): number | undefined {
  if (value === "normal") return 400;
  if (value === "bold") return 700;
  if (typeof value === "number") return value;
  if (typeof value === "string" && /^\d+$/.test(value)) return Number(value);
  return undefined;
}

function family(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  const first = value.split(",")[0].trim().replace(/^['"]|['"]$/g, "");
  return first || undefined;
}

function pick(...values: unknown[]): number | undefined {
  for (const v of values) {
    const n = num(v);
    if (n !== undefined) return n;
  }
  return undefined;
}

function mapStyle(raw: unknown): CapturedStyle {
  const s = (StyleSheet.flatten(raw as StyleProp<ViewStyle & TextStyle>) ?? {}) as Record<string, unknown>;
  const out: CapturedStyle = {};
  const set = <K extends keyof CapturedStyle>(k: K, v: CapturedStyle[K]) => {
    if (v !== undefined) out[k] = v;
  };
  set("background", toHex(s.backgroundColor));
  set("color", toHex(s.color));
  set("borderColor", toHex(s.borderColor));
  set("fontSize", num(s.fontSize));
  set("lineHeight", num(s.lineHeight));
  set("radius", pick(s.borderTopLeftRadius, s.borderTopStartRadius, s.borderRadius));
  set("borderWidth", num(s.borderWidth));
  set("opacity", num(s.opacity));
  set("fontWeight", weight(s.fontWeight));
  set("fontFamily", family(s.fontFamily));
  set("gap", num(s.gap));
  const top = pick(s.paddingTop, s.paddingVertical, s.padding);
  const right = pick(s.paddingRight, s.paddingEnd, s.paddingHorizontal, s.padding);
  const bottom = pick(s.paddingBottom, s.paddingVertical, s.padding);
  const left = pick(s.paddingLeft, s.paddingStart, s.paddingHorizontal, s.padding);
  if ([top, right, bottom, left].some((v) => v !== undefined)) {
    out.padding = [top ?? 0, right ?? 0, bottom ?? 0, left ?? 0];
  }
  return out;
}

const INTERACTIVE_ROLES = new Set([
  "button",
  "link",
  "checkbox",
  "radio",
  "switch",
  "tab",
  "menuitem",
  "adjustable",
  "spinbutton",
  "search",
  "combobox",
]);

const INTERACTIVE_TYPES = new Set([
  "TextInput",
  "RCTSinglelineTextInputView",
  "RCTMultilineTextInputView",
  "RCTSwitch",
  "Switch",
]);

const HANDLERS = ["onPress", "onPressIn", "onPressOut", "onLongPress", "onClick"];

function isTextHost(node: JsonNode): boolean {
  return node.type === "Text";
}

function rawRole(props: Record<string, unknown>): string | undefined {
  const role = props.role ?? props.accessibilityRole;
  return typeof role === "string" && role ? role.toLowerCase() : undefined;
}

function roleOf(node: JsonNode): string {
  const explicit = rawRole(node.props);
  if (explicit) return explicit;
  if (node.type === "TextInput" || node.type.endsWith("TextInputView")) {
    return "textfield";
  }
  if (node.type === "RCTSwitch" || node.type === "Switch") return "switch";
  return "none";
}

function isInteractive(node: JsonNode): boolean {
  if (INTERACTIVE_TYPES.has(node.type)) return true;
  const role = rawRole(node.props);
  if (role && INTERACTIVE_ROLES.has(role)) return true;
  return HANDLERS.some((h) => typeof node.props[h] === "function");
}

function idOf(node: JsonNode): string | null {
  const id = node.props.testID;
  return typeof id === "string" && id !== "" ? id : null;
}

function plainText(node: JsonNode | string): string {
  if (typeof node === "string") return node;
  return (node.children ?? []).map(plainText).join("");
}

function hasTaggedDescendant(node: JsonNode | string): boolean {
  if (typeof node === "string") return false;
  return (node.children ?? []).some(
    (c) => typeof c !== "string" && (idOf(c) !== null || hasTaggedDescendant(c)),
  );
}

function squash(text: string): string | null {
  const t = text.replace(/\s+/g, " ").trim();
  return t.length ? t : null;
}

function absorbable(node: JsonNode): boolean {
  return (
    isTextHost(node) &&
    idOf(node) === null &&
    !isInteractive(node) &&
    !hasTaggedDescendant(node)
  );
}

function isHost(node: JsonNode): boolean {
  if (isTextHost(node)) return false;
  if (node.type === "RCTSwitch" || node.type === "Switch") return true;
  const role = rawRole(node.props);
  if (role === "button" || role === "link") return true;
  return HANDLERS.some((h) => typeof node.props[h] === "function");
}

function isHidden(node: JsonNode): boolean {
  const flat = flatStyle(node.props.style);
  return flat.display === "none" || flat.opacity === 0;
}

const TEXT_KEYS = ["color", "fontSize", "lineHeight", "fontWeight", "fontFamily"] as const;

function ownText(
  node: JsonNode,
  hidden: boolean,
): { text: string | null; absorbed: Set<JsonNode>; inherit: JsonNode | null } {
  const parts: string[] = [];
  const absorbed = new Set<JsonNode>();
  let inherit: JsonNode | null = null;
  if (isTextHost(node)) {
    for (const child of node.children ?? []) {
      if (typeof child === "string") {
        parts.push(child);
      } else if (!hidden && absorbable(child) && !isHidden(child)) {
        absorbed.add(child);
        parts.push(plainText(child));
      }
    }
    return { text: squash(parts.join("")), absorbed, inherit };
  }
  for (const child of node.children ?? []) {
    if (typeof child === "string") parts.push(child);
  }
  if (isHost(node) && !hidden) {
    const candidates = (node.children ?? []).filter(
      (c): c is JsonNode =>
        typeof c !== "string" && absorbable(c) && !isHidden(c),
    );
    if (candidates.length === 1) {
      inherit = candidates[0];
      absorbed.add(inherit);
      parts.push(plainText(inherit));
    }
  }
  return { text: squash(parts.join(" ")), absorbed, inherit };
}

function flatStyle(raw: unknown): Record<string, unknown> {
  return (StyleSheet.flatten(raw as StyleProp<ViewStyle & TextStyle>) ??
    {}) as Record<string, unknown>;
}

function walk(
  node: JsonNode | string | null,
  into: CapturedElement[],
  ancestorHidden: boolean,
): void {
  if (node === null || typeof node === "string") return;
  const flat = flatStyle(node.props.style);
  const hidden =
    ancestorHidden || flat.display === "none" || flat.opacity === 0;
  const { text, absorbed, inherit } = ownText(node, hidden);
  const children: CapturedElement[] = [];
  for (const child of node.children ?? []) {
    if (typeof child !== "string" && !absorbed.has(child)) {
      walk(child, children, hidden);
    }
  }
  const id = idOf(node);
  const keep = id !== null || (!hidden && (text !== null || isInteractive(node)));
  if (!keep) {
    into.push(...children);
    return;
  }
  const element: CapturedElement = {
    id,
    nativeType: node.type,
    role: roleOf(node),
    bounds: null,
    text,
    style: mapStyle(node.props.style),
    styleSource: "exact",
    children,
  };
  if (inherit) {
    const inherited = mapStyle(inherit.props.style);
    for (const key of TEXT_KEYS) {
      if (element.style[key] === undefined && inherited[key] !== undefined) {
        Object.assign(element.style, { [key]: inherited[key] });
      }
    }
  }
  if (hidden) element.visible = false;
  into.push(element);
}

function adapterVersion(): string {
  return require("../package.json").version;
}

function frameworkVersion(): string {
  return require("react-native/package.json").version;
}

export function buildCapture(
  result: Rendered,
  opts: Omit<CaptureStructureOptions, "out">,
): Capture {
  const json = result.toJSON();
  const roots = json === null ? [] : Array.isArray(json) ? json : [json];
  const elements: CapturedElement[] = [];
  for (const root of roots) walk(root, elements, false);
  const window = Dimensions.get("window");
  const adapter: Capture["adapter"] = {
    name: "@protodactyl/react-native",
    version: adapterVersion(),
    frameworkVersion: frameworkVersion(),
  };
  return {
    schema: "protodactyl.capture/1",
    source: "rn-structural",
    adapter,
    screen: opts.screen,
    state: opts.state,
    device: opts.device,
    viewport: opts.viewport ?? {
      width: window.width,
      height: window.height,
      density: PixelRatio.get(),
    },
    image: null,
    systemUi: "excluded",
    elements,
  };
}

export function captureStructure(
  result: Rendered,
  opts: CaptureStructureOptions,
): Capture {
  const capture = buildCapture(result, opts);
  fs.mkdirSync(path.dirname(path.resolve(opts.out)), { recursive: true });
  fs.writeFileSync(opts.out, JSON.stringify(capture, null, 2) + "\n");
  return capture;
}
