import { signal } from "@preact/signals";
import { useLayoutEffect, useState } from "preact/hooks";
import { Icon } from "../icons";
import { renderer as defaultRenderer, type RenderImage, type Renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { modesOf } from "../shell/TopBar";
import { navigate, project, select, selection, viewDir } from "../store";
import { CanvasView } from "./Canvas";
import { baseIdOf, componentFocus, focusNode } from "./components-model";
import { findNode, type LayoutNode, type LayoutResult } from "./geometry";
import "./components.css";

export interface ComponentLayout {
  component: string;
  variants: Record<string, unknown>[];
  total: number;
  layout: LayoutResult;
}

export const componentLayoutState = signal<ComponentLayout | null>(null);

export function cutNotice(shown: number, total: number): string | null {
  return total > shown ? `Showing ${shown} of ${total} variants` : null;
}

const LABEL_ROOM = 30;
const LABEL_SPILL = 24;
const LABEL_MAX_FONT = 11;
const LABEL_MIN_FONT = 6;
const MONO_ADVANCE = 0.62;

export interface LabelMetrics {
  font: number;
  line: number;
  lines: number;
}

export function labelMetrics(parts: string[][], cellWidth: number): LabelMetrics {
  const lines = Math.max(1, ...parts.map((entry) => entry.length));
  const chars = Math.max(1, ...parts.flatMap((entry) => entry.map((part) => part.length)));
  const line = Math.max(LABEL_MIN_FONT, Math.floor(LABEL_ROOM / lines));
  const wide = Math.floor((cellWidth + LABEL_SPILL) / (chars * MONO_ADVANCE));
  const font = Math.max(LABEL_MIN_FONT, Math.min(LABEL_MAX_FONT, wide, Math.floor(line / 1.15)));
  return { font, line, lines };
}

export function labelStyle(
  box: [number, number, number, number],
  metrics: LabelMetrics,
): { left: string; top: string; width: string; fontSize: string; lineHeight: string } {
  return {
    left: `${box[0]}px`,
    top: `${Math.max(0, box[1] - metrics.line * metrics.lines)}px`,
    width: `${box[2] + LABEL_SPILL}px`,
    fontSize: `${metrics.font}px`,
    lineHeight: `${metrics.line}px`,
  };
}

function variantParts(variant: Record<string, unknown>): string[] {
  const entries = Object.entries(variant);
  if (!entries.length) return ["default"];
  return entries.map(([key, value]) => `${key}=${String(value)}`);
}

export function variantLabel(variant: Record<string, unknown>): string {
  return variantParts(variant).join(", ");
}

export function variantLabels(variants: Record<string, unknown>[]): { labels: string[]; parts: string[][]; constants: string } {
  const keys = [...new Set(variants.flatMap((variant) => Object.keys(variant)))];
  const same =
    variants.length < 2
      ? []
      : keys.filter((key) => variants.every((variant) => key in variant) && new Set(variants.map((variant) => JSON.stringify(variant[key]))).size === 1);
  const parts = variants.map((variant) => variantParts(Object.fromEntries(Object.entries(variant).filter(([key]) => !same.includes(key)))));
  return {
    labels: parts.map((entry) => entry.join(", ")),
    parts,
    constants: same.map((key) => `${key}: ${String(variants[0][key])}`).join(", "),
  };
}

export function VariantCells(props: { layout: ComponentLayout }) {
  const { variants, layout } = props.layout;
  const { parts } = variantLabels(variants);
  const boxes = variants.map((_, index) => findNode(layout.root, `v${index}`)?.box ?? null);
  const narrowest = Math.min(...boxes.map((box) => (box ? box[2] : Infinity)));
  const metrics = labelMetrics(parts, Number.isFinite(narrowest) ? narrowest : 0);
  return (
    <>
      <div class="variant-labels">
        {boxes.map((box, index) =>
          box ? (
            <div key={index} class="variant-label" data-testid={`variant-label-${index}`} style={labelStyle(box, metrics)}>
              {parts[index].map((part) => (
                <div key={part} class="variant-label-line">
                  {part}
                </div>
              ))}
            </div>
          ) : null,
        )}
      </div>
      <div class="variant-cells">
        {boxes.map((box, index) =>
          box ? (
            <div
              key={index}
              class="variant-cell"
              role="group"
              tabIndex={0}
              data-testid={`variant-cell-${index}`}
              title={variantLabel(variants[index])}
              aria-label={variantLabel(variants[index])}
              onMouseDown={(event) => {
                event.preventDefault();
                (document.activeElement as HTMLElement | null)?.blur();
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") focusNode(props.layout.component, null, index);
              }}
              style={{ left: `${box[0]}px`, top: `${box[1]}px`, width: `${box[2]}px`, height: `${box[3]}px` }}
            />
          ) : null,
        )}
      </div>
    </>
  );
}

interface Rendered {
  image: RenderImage;
  layout: ComponentLayout;
  scale: number;
  key: string;
}

export function ComponentCanvas(props: { renderer?: Renderer }) {
  const target = props.renderer ?? defaultRenderer;
  const id = viewDir.value;
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const focus = componentFocus.value;
  const modes = modesOf(project.value?.tokens);
  const activeMode = selection.value.mode ?? modes[0] ?? null;
  const ratio = window.devicePixelRatio || 1;
  const [rendered, setRendered] = useState<Rendered | null>(null);
  const [error, setError] = useState<string | null>(null);

  useLayoutEffect(() => {
    if (!id || revision === null) {
      setRendered(null);
      componentLayoutState.value = null;
      return;
    }
    try {
      if (!target.componentLayout || !target.renderComponent) throw new Error("This renderer cannot draw components.");
      const found = target.componentLayout({ id, mode: activeMode, all: true }) as { variants: Record<string, unknown>[]; total?: number; layout: LayoutResult };
      const image = target.renderComponent({ id, mode: activeMode, scale: ratio, all: true });
      const layout: ComponentLayout = { component: id, variants: found.variants, total: found.total ?? found.variants.length, layout: found.layout };
      setRendered({ image, layout, scale: ratio, key: `${id}|${activeMode ?? ""}|${found.variants.length}` });
      componentLayoutState.value = layout;
      setError(null);
    } catch (failure) {
      const detail = failure as { code?: string; message?: string };
      setError(detail?.message ? `${detail.code ?? "ERROR"}: ${detail.message}` : String(failure));
      setRendered(null);
      componentLayoutState.value = null;
    }
  }, [id, activeMode, revision, assets, ratio]);

  const toggleMode = () => {
    if (modes.length < 2 || !activeMode) return;
    select({ mode: modes[(modes.indexOf(activeMode) + 1) % modes.length] });
  };

  if (!id) return <div class="canvas-empty empty">Select a component</div>;

  const layout = rendered?.layout.layout.root ?? null;
  const focused = focus.component === id ? focus : { component: id, node: null, cell: 0 };
  const baseRoot = (() => {
    const file = project.value?.files[`components/${id}.json`] as { base?: { id?: string } } | undefined;
    return file?.base?.id ?? id;
  })();
  const selectedNode = focused.node ?? baseRoot;
  const selectedId = selectedNode === baseRoot ? `v${focused.cell}` : `v${focused.cell}.${selectedNode}`;

  const notice = rendered ? cutNotice(rendered.layout.variants.length, rendered.layout.total) : null;
  const constants = rendered ? variantLabels(rendered.layout.variants).constants : "";

  return (
    <>
      <CanvasView
        image={rendered?.image ?? null}
        scale={rendered?.scale ?? ratio}
        offset={0}
        layout={layout}
        selectedId={selectedId}
        pulseIds={[]}
        fitKey={rendered?.key ?? ""}
        testPrefix="component-"
        onSelect={(picked) => {
          const mapped = picked ? baseIdOf(picked, baseRoot) : null;
          if (!mapped) {
            focusNode(id, null, focused.cell);
            return;
          }
          focusNode(id, mapped.node === baseRoot ? null : mapped.node, mapped.cell);
        }}
        onKey={(key) => {
          if (key === "m" || key === "M") {
            toggleMode();
            return true;
          }
          return false;
        }}
        stage={rendered ? <VariantCells layout={rendered.layout} /> : null}
        toolbar={
          <div class="canvas-toolbar">
            <button type="button" data-testid="component-back" title="Back to screens" onClick={() => navigate({ view: "screen", dir: null })}>
              <Icon name="arrow-left" size={14} />
              Screens
            </button>
            <button type="button" data-testid="component-mode-toggle" title="Light and dark (M)" disabled={modes.length < 2} onClick={toggleMode}>
              <Icon name="contrast" size={15} />
            </button>
            <span class="component-title" data-testid="component-title">
              {id}
            </span>
            {constants && (
              <span class="component-cut" data-testid="component-constants">
                Same in every cell: {constants}
              </span>
            )}
            {notice && (
              <span class="component-cut" data-testid="component-cut">
                {notice}
              </span>
            )}
          </div>
        }
      />
      {error && (
        <div class="canvas-error" data-testid="component-canvas-error">
          {error}
        </div>
      )}
    </>
  );
}

export function layoutNodeFor(
  layout: ComponentLayout | null,
  component: string,
  node: string,
  baseRoot: string,
  cell: number,
  raw: Record<string, any>,
): LayoutNode {
  const wanted = node === baseRoot ? `v${cell}` : `v${cell}.${node}`;
  const found =
    layout && layout.component === component
      ? (findNode(layout.layout.root, wanted) ?? findNode(layout.layout.root, node === baseRoot ? "v0" : `v0.${node}`))
      : null;
  if (found) return { ...found, id: node, children: [] };
  return { id: node, type: String(raw.type ?? "frame"), box: [0, 0, 0, 0], size: { w: "hug", h: "hug" }, resolved: {}, tokens: {}, children: [] };
}
