import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { getContext } from "../api";
import { send } from "../ops";
import { openComponent } from "../store";
import { InstanceChildNote } from "./CanvasAlert";
import { fileRevFor, project, projectRev, selection } from "../store";
import { findNode, type LayoutNode } from "./geometry";
import { currentLayout } from "./layout-state";
import { OffscreenBadge } from "./OffscreenBadge";
import { Properties, type ComponentDoc } from "./Properties";
import { ScreenProperties, rawFor } from "./ScreenProperties";

interface RawNode {
  id?: string;
  type?: string;
  component?: string;
  variant?: Record<string, unknown>;
  props?: Record<string, unknown>;
  children?: RawNode[];
}

interface Annotation {
  target: string;
  text: string;
}

interface Tagging {
  target: string;
  pattern: string;
  alternative?: string;
}

function placeholderOf(value: unknown): { style?: string } | null {
  if (value && typeof value === "object" && "placeholder" in value) return (value as { placeholder: { style?: string } }).placeholder ?? {};
  return null;
}

function colorOf(value: unknown): string {
  const placeholder = placeholderOf(value);
  if (placeholder) return `placeholder \u00b7 ${placeholder.style ?? "photo"}`;
  if (value && typeof value === "object" && "color" in value) return String((value as { color: unknown }).color);
  return value === undefined ? "" : JSON.stringify(value);
}

function Field(props: { label: string; testid: string; children: ComponentChildren }) {
  return (
    <div class="field" data-testid={props.testid}>
      <span class="field-label label">{props.label}</span>
      <span class="field-value mono">{props.children}</span>
    </div>
  );
}

function Token(props: { name?: string }) {
  return props.name ? <span class="token"> {props.name}</span> : null;
}

function fmt(value: unknown): string {
  if (Array.isArray(value)) return value.join(" ");
  return String(value);
}

function kebab(value: string): string {
  return value.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
}

export function scrollSummary(scroll: NonNullable<LayoutNode["scroll"]>, box: LayoutNode["box"]): string {
  const x = scroll.x ?? 0;
  const y = scroll.y ?? 0;
  const maxX = Math.max(0, (scroll.contentW ?? box[2]) - box[2]);
  const maxY = Math.max(0, (scroll.contentH ?? box[3]) - box[3]);
  if (scroll.axis === "x") return `axis x · offset ${x} of ${maxX} · content ${scroll.contentW ?? box[2]}`;
  if (scroll.axis === "y") return `axis y · offset ${y} of ${maxY} · content ${scroll.contentH ?? box[3]}`;
  return `axis ${scroll.axis} · offset ${x},${y} of ${maxX},${maxY} · content ${scroll.contentW ?? box[2]}×${scroll.contentH ?? box[3]}`;
}

export function safeAreaSummary(edges: string[], insets: number[] | undefined): string {
  const order = ["top", "right", "bottom", "left"];
  return edges.map((edge) => `${edge} +${insets?.[order.indexOf(edge)] ?? 0}`).join(", ");
}

export function iconSummary(src: string): string {
  return /[:/.]/.test(src) ? src : `lucide:${src}`;
}

export function imageSummary(node: LayoutNode): string {
  const fit = node.type === "image" ? ` · ${node.fit ?? "cover"}` : "";
  if (node.src?.startsWith("photo:")) return `bundled photo ${node.src}${fit}`;
  if (node.placeholder) return `placeholder ${node.placeholder.seed ?? ""} · ${node.placeholder.style ?? "photo"}${fit}`;
  return `asset ${node.src ?? ""}${fit}`;
}

export function effectsSummary(effects: Record<string, unknown>[], tokens: Record<string, string>): string {
  const counts = new Map<string, number>();
  for (const effect of effects) {
    const kind = kebab(Object.keys(effect)[0] ?? "effect");
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  const kinds = [...counts].map(([kind, count]) => `${kind} ×${count}`).join(", ");
  const named = [
    ...new Set(
      Object.entries(tokens)
        .filter(([key]) => key.startsWith("effects["))
        .map(([, name]) => name),
    ),
  ];
  return named.length ? `${kinds} · ${named.join(", ")}` : kinds;
}

function ResolvedRows(props: { node: LayoutNode }) {
  const { node } = props;
  const resolved = node.resolved;
  const tokens = node.tokens;
  const stroke = resolved.stroke as { color?: string; width?: number } | undefined;
  const radius = resolved.radius as number[] | undefined;
  const effects = resolved.effects as Record<string, unknown>[] | undefined;
  const textStyle = resolved.textStyle as Record<string, unknown> | undefined;
  return (
    <>
      {resolved.fill && (
        <Field label="Fill" testid="inspector-fill">
          {!placeholderOf(resolved.fill) && <span class="swatch" style={{ background: colorOf(resolved.fill) }} />}
          {colorOf(resolved.fill)}
          <Token name={tokens.fill} />
        </Field>
      )}
      {stroke && (
        <Field label="Stroke" testid="inspector-stroke">
          <span class="swatch" style={{ background: colorOf(stroke) }} />
          {colorOf(stroke)} {stroke.width ?? ""}
          <Token name={tokens.stroke ?? tokens["stroke.color"]} />
        </Field>
      )}
      {radius && (
        <Field label="Radius" testid="inspector-radius">
          {radius.join(" ")}
          <Token name={tokens.radius} />
        </Field>
      )}
      {resolved.opacity !== undefined && (
        <Field label="Opacity" testid="inspector-opacity">
          {String(resolved.opacity)}
        </Field>
      )}
      {effects && effects.length > 0 && (
        <Field label="Effects" testid="inspector-effects">
          {effectsSummary(effects, tokens)}
        </Field>
      )}
      {(textStyle || node.text !== undefined) && (
        <Field label="Text" testid="inspector-text">
          {node.text !== undefined && <span class="pair">"{node.text}"</span>}
          {textStyle &&
            Object.entries(textStyle).map(([key, value]) => (
              <span class="pair" key={key}>
                {key} {fmt(value)}
              </span>
            ))}
          {node.textDecoration && <span class="pair">{node.textDecoration}</span>}
          <Token name={tokens.textStyle} />
        </Field>
      )}
    </>
  );
}

function Fields(props: { node: LayoutNode; raw: RawNode | null; parent: RawNode | null; insets?: number[] }) {
  const { node, raw, parent } = props;
  const resolved = node.resolved;
  const tokens = node.tokens;
  const layoutBlock = resolved.layout as Record<string, unknown> | undefined;
  const [x, y, w, h] = node.box;
  return (
    <>
      <Field label="Size" testid="inspector-size">
        w {fmt(node.size.w)} · h {fmt(node.size.h)}
      </Field>
      <Field label="Box" testid="inspector-box">
        {x},{y} {w}×{h}
      </Field>
      {layoutBlock && (
        <Field label="Layout" testid="inspector-layout">
          {Object.entries(layoutBlock).map(([key, value]) => (
            <span class="pair" key={key}>
              {key} {fmt(value)}
              <Token name={tokens[`layout.${key}`]} />
            </span>
          ))}
        </Field>
      )}
      {node.scroll && (
        <Field label="Scroll" testid="inspector-scroll">
          {scrollSummary(node.scroll, node.box)}
        </Field>
      )}
      {node.safeArea && node.safeArea.length > 0 && (
        <Field label="Safe area" testid="inspector-safe-area">
          {safeAreaSummary(node.safeArea, props.insets)}
        </Field>
      )}
      {node.type === "icon" && node.src && (
        <Field label="Icon" testid="inspector-icon">
          {iconSummary(node.src)}
        </Field>
      )}
      {(node.type === "image" || node.placeholder) && (
        <Field label="Image" testid="inspector-image">
          {imageSummary(node)}
        </Field>
      )}
      <ResolvedRows node={node} />
      {raw?.component && (
        <Field label="Component" testid="inspector-component">
          {raw.component}
          {raw.variant && Object.keys(raw.variant).length > 0 && (
            <span class="pair">
              {Object.entries(raw.variant)
                .map(([key, value]) => `${key}=${String(value)}`)
                .join(" ")}
            </span>
          )}
        </Field>
      )}
      {!raw && parent?.component && (
        <>
          <Field label="Inside" testid="inspector-component">
            {parent.id} · {parent.component}
          </Field>
          <InstanceChildNote component={parent.component} onOpen={openComponent} />
        </>
      )}
    </>
  );
}

function Extras(props: { node: LayoutNode; insets?: number[]; resolved?: boolean }) {
  const { node } = props;
  const [x, y, w, h] = node.box;
  return (
    <section class="props-section" data-testid="props-details">
      <div class="props-head">
        <h3 class="label">Details</h3>
      </div>
      <Field label="Box" testid="inspector-box">
        {x},{y} {w}×{h}
      </Field>
      {node.scroll && (
        <Field label="Scroll" testid="inspector-scroll">
          {scrollSummary(node.scroll, node.box)}
        </Field>
      )}
      {node.safeArea && node.safeArea.length > 0 && (
        <Field label="Safe area" testid="inspector-safe-area">
          {safeAreaSummary(node.safeArea, props.insets)}
        </Field>
      )}
      {node.type === "icon" && node.src && (
        <Field label="Icon" testid="inspector-icon">
          {iconSummary(node.src)}
        </Field>
      )}
      {(node.type === "image" || node.placeholder) && (
        <Field label="Image" testid="inspector-image">
          {imageSummary(node)}
        </Field>
      )}
      {props.resolved && <ResolvedRows node={node} />}
    </section>
  );
}

export function removeLabel(count: number): string {
  return count === 1 ? "Remove note (1)" : `Remove notes (${count})`;
}

export function Annotations(props: { screen: string; node: string | null; list: Annotation[] }) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const shown = props.node ? props.list.filter((entry) => entry.target === props.node) : props.list;

  useEffect(() => {
    setError(null);
  }, [props.screen, props.node]);

  const run = async (op: Record<string, unknown>, label: string) => {
    if (busyRef.current) return;
    const path = `screens/${props.screen}.json`;
    const rev = fileRevFor(path);
    if (!rev) {
      setError("This screen's revision is unknown. Wait for the project to load and try again.");
      return;
    }
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const result = await send([op], label);
      if (result.ok) setText("");
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  return (
    <section class="inspector-section" data-testid="inspector-annotations">
      <div class="props-head"><h3 class="label">Annotations</h3></div>
      {shown.length === 0 && <div class="empty-line">None</div>}
      {shown.map((entry, index) => (
        <div class="annotation" key={`${entry.target}-${index}`} data-testid="annotation">
          <span class="mono target">{entry.target}</span>
          <span class="text">{entry.text}</span>
        </div>
      ))}
      {props.node && shown.length > 0 && (
        <button
          class="remove-notes"
          data-testid="annotation-remove"
          title="Removes every note on this node"
          disabled={busy}
          onClick={() => void run({ op: "annotation.rm", screen: props.screen, target: props.node }, `remove notes on ${props.node}`)}
        >
          {removeLabel(shown.length)}
        </button>
      )}
      {props.node && (
        <form
          class="annotation-form"
          onSubmit={(event) => {
            event.preventDefault();
            if (busyRef.current) return;
            if (text.trim() && props.node)
              void run({ op: "annotation.add", screen: props.screen, target: props.node, text: text.trim() }, `add note on ${props.node}`);
          }}
        >
          <input
            aria-label="Annotation text"
            data-testid="annotation-input"
            value={text}
            placeholder="Note for this node"
            onInput={(event) => setText(event.currentTarget.value)}
          />
          <button type="submit" data-testid="annotation-add" disabled={busy || !text.trim()}>
            Add
          </button>
        </form>
      )}
      {error && (
        <div class="inline-error" data-testid="annotation-error">
          {error}
        </div>
      )}
    </section>
  );
}

export function Inspector() {
  const current = selection.value;
  const layout = currentLayout.value;
  const data = project.value;
  const [tagging, setTagging] = useState<Tagging | null>(null);
  const [copied, setCopied] = useState(false);
  const rev = projectRev.value;
  const targets = data?.manifest?.targets;
  const hasTarget = Array.isArray(targets) && targets.length > 0;

  useEffect(() => {
    if (!current.screen || !hasTarget) {
      setTagging(null);
      return;
    }
    let live = true;
    getContext(current.screen, { state: current.state ?? undefined })
      .then((bundle) => {
        if (live) setTagging(((bundle as { tagging?: Tagging }).tagging ?? null) as Tagging | null);
      })
      .catch(() => {
        if (live) setTagging(null);
      });
    return () => {
      live = false;
    };
  }, [current.screen, current.state, rev, hasTarget]);

  if (!current.screen || !data) {
    return <div class="empty" data-testid="inspector-empty">Nothing selected</div>;
  }

  const rawScreen = data.files[`screens/${current.screen}.json`] as
    | { name?: string; notes?: string; root?: RawNode; annotations?: Annotation[] }
    | undefined;
  const root = layout && layout.screen === current.screen ? layout.layout.root : null;
  const node = findNode(root, current.node);
  const raw = node ? rawFor(rawScreen, current.state, node.id) : null;
  const parent = node && !raw && node.id.includes(".") ? (rawFor(rawScreen, current.state, node.id.split(".")[0]) as RawNode | null) : null;
  const hint = tagging ? tagging.pattern.replace("<id>", node?.id ?? "<id>") : null;

  const copy = async () => {
    if (!node) return;
    try {
      await navigator.clipboard.writeText(node.id);
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div class="inspector-body">
      {node ? (
        <section class="inspector-section">
          <button class="node-id mono" data-testid="inspector-id" title="Copy id" onClick={() => void copy()}>
            {node.id}
          </button>
          {copied && <span class="copied label">copied</span>}
          <div class="node-kind" data-testid="inspector-kind">
            <span data-testid="inspector-type">{raw?.type === "instance" ? "instance" : node.type}</span>
            {raw?.type === "instance" && raw.component && <span> · {raw.component}</span>}
            {node.role && <span data-testid="inspector-role"> · {node.role}</span>}
            {node.offscreen && <OffscreenBadge testid="inspector-offscreen" />}
          </div>
          {raw ? (
            <Properties
              key={`${current.screen}/${current.state ?? ""}/${node.id}`}
              node={node}
              raw={raw as Record<string, unknown>}
              target={{ screen: current.screen, node: node.id, state: current.state }}
              tokens={data.tokens}
              mode={layout?.layout.mode ?? null}
              component={raw.component ? ((data.components[raw.component] as ComponentDoc | undefined) ?? null) : null}
              isRoot={rawScreen?.root?.id === node.id}
              insets={layout?.layout.insets}
              extras={<Extras node={node} insets={layout?.layout.insets} resolved={raw.type === "instance"} />}
            />
          ) : (
            <Fields node={node} raw={raw} parent={parent} insets={layout?.layout.insets} />
          )}
        </section>
      ) : (
        <ScreenProperties screen={current.screen} state={current.state} />
      )}
      <Annotations screen={current.screen} node={node?.id ?? null} list={rawScreen?.annotations ?? []} />
      {!hasTarget && (
        <section class="inspector-section" data-testid="inspector-no-target">
          <div class="props-head"><h3 class="label">No target framework</h3></div>
          <div class="hint">Set one to see how to tag this layer in your code: flutter, compose, rn or web.</div>
          <div class="mono hint">{'protodactyl config set targets=["web"]'}</div>
        </section>
      )}
      {hasTarget && tagging && (
        <section class="inspector-section" data-testid="inspector-tagging">
          <div class="props-head"><h3 class="label">Tag in {tagging.target}</h3></div>
          <div class="mono hint">{hint}</div>
          {tagging.alternative && <div class="mono hint">{tagging.alternative.replace("<id>", node?.id ?? "<id>")}</div>}
        </section>
      )}
    </div>
  );
}
