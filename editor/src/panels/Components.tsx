import { Icon } from "../icons";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { sendPlan, view } from "../ops";
import { renderer as defaultRenderer, type Renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { modesOf } from "../shell/TopBar";
import { navigate, openComponent, project, selection, view as viewSignal, viewDir } from "../store";
import { TYPE_ICON } from "./LayerRow";
import { componentFocus, componentIds, focusNode, planNewComponent, planNewFromSelection, previewKey } from "./components-model";
import { AlertLine, alertOf, type Alert } from "./Tokens";
import { pickComponent } from "../tools/instance";
import "./go-to-actions";
import "./components.css";

function Preview(props: { id: string; renderer: Renderer; mode: string | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const drawn = useRef<string | null>(null);
  useLayoutEffect(() => {
    const key = `${previewKey(view(), props.id, props.mode)}|${assets}`;
    if (drawn.current === key) return;
    try {
      if (!props.renderer.renderComponent) throw new Error("no component renderer");
      const image = props.renderer.renderComponent({ id: props.id, mode: props.mode, scale: 1, all: false });
      const element = canvas.current;
      if (element) {
        element.width = image.width;
        element.height = image.height;
        element.getContext("2d")?.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
      }
      drawn.current = key;
      setFailed(false);
    } catch {
      drawn.current = null;
      setFailed(true);
    }
  }, [props.id, props.mode, props.renderer, revision, assets]);
  return (
    <div class="component-preview-box">
      <canvas ref={canvas} class="component-preview" data-testid={`component-preview-${props.id}`} hidden={failed} aria-hidden="true" />
      {failed && <span class="component-preview-failed">No preview</span>}
    </div>
  );
}

interface BaseNode {
  id?: string;
  type?: string;
  children?: BaseNode[];
}

function baseRows(node: BaseNode | undefined, depth = 0): { id: string; type: string; depth: number }[] {
  if (!node?.id) return [];
  return [{ id: node.id, type: node.type ?? "frame", depth }, ...(node.children ?? []).flatMap((child) => baseRows(child, depth + 1))];
}

function ComponentLayers(props: { id: string }) {
  const file = view().file(`components/${props.id}.json`) as { base?: BaseNode } | null;
  const rows = baseRows(file?.base);
  const focus = componentFocus.value.component === props.id ? componentFocus.value : { node: null, cell: 0 };
  const active = focus.node ?? rows[0]?.id;
  const list = useRef<HTMLDivElement>(null);
  const choose = (id: string) => focusNode(props.id, id === rows[0]?.id ? null : id, focus.cell);
  useLayoutEffect(() => {
    list.current?.querySelector<HTMLElement>(".active")?.scrollIntoView?.({ block: "nearest" });
  }, [active]);
  return (
    <div
      ref={list}
      class="rows component-layers"
      role="tree"
      tabIndex={0}
      aria-label={`Layers of ${props.id}`}
      data-testid="component-layers"
      onKeyDown={(event) => {
        if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
        event.preventDefault();
        const at = rows.findIndex((row) => row.id === active) + (event.key === "ArrowDown" ? 1 : -1);
        if (rows[at]) choose(rows[at].id);
      }}
    >
      {rows.map((row) => (
        <div
          key={row.id}
          role="treeitem"
          aria-level={row.depth + 1}
          aria-selected={row.id === active}
          class={`layer-row${row.id === active ? " active" : ""}`}
          data-testid={`component-layer-${row.id}`}
          style={{ paddingLeft: `${12 + row.depth * 12}px` }}
          onClick={() => choose(row.id)}
        >
          <span class="kind" title={row.type}>
            <Icon name={TYPE_ICON[row.type] ?? "box"} size={13} />
          </span>
          <span class="layer-label">
            <span class="name">{row.id}</span>
          </span>
        </div>
      ))}
    </div>
  );
}

export function Components(props: { renderer?: Renderer }) {
  const target = props.renderer ?? defaultRenderer;
  void rendererRev.value;
  const data = project.value;
  const ids = componentIds(data?.files);
  const modes = modesOf(data?.tokens);
  const current = selection.value;
  const mode = current.mode ?? modes[0] ?? null;
  const open = viewSignal.value === "component" ? viewDir.value : null;
  const [alert, setAlert] = useState<Alert | null>(null);
  const mounted = useRef(true);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useLayoutEffect(() => {
    setAlert(null);
  }, [current.screen, current.node, current.state]);

  const created = (changed: string[], fallback: string | null): string | null => {
    for (const path of changed) {
      const id = /^components\/(.+)\.json$/.exec(path)?.[1];
      if (id) return id;
    }
    return fallback;
  };

  const run = async (plan: ReturnType<typeof planNewComponent>) => {
    setAlert(null);
    const result = await sendPlan(plan);
    if (!result.ok) {
      if (mounted.current) setAlert(alertOf(result));
      return;
    }
    const id = created(result.changed, null);
    if (id) {
      focusNode(id, null);
      openComponent(id);
    }
  };

  const canMake = Boolean(current.screen && current.node);

  return (
    <section class="components-panel" data-testid="components-panel">
      <div class="components-actions">
        <button type="button" data-testid="component-new" onClick={() => void run(planNewComponent())}>
          New component
        </button>
        <button
          type="button"
          data-testid="component-new-from-selection"
          disabled={!canMake}
          title={canMake ? `Make a component from ${current.node}` : "Select a node on a screen first"}
          onClick={() => current.screen && current.node && void run(planNewFromSelection(current.screen, current.node))}
        >
          From selection
        </button>
      </div>
      {alert && <AlertLine alert={alert} testid="components-alert" list />}
      <div class="components-list" role="list" aria-label="Components">
        {ids.length === 0 && <div class="empty">No components</div>}
        {ids.map((id) => {
          const file = view().file(`components/${id}.json`) as { variants?: Record<string, unknown> } | null;
          const count = Object.keys(file?.variants ?? {}).length;
          return (
            <div key={id} role="listitem">
            <div class="component-item">
            <button
              type="button"
              class={`component-card${open === id ? " active" : ""}`}
              data-testid={`component-card-${id}`}
              aria-current={open === id ? "true" : undefined}
              onClick={() => {
                focusNode(id, null);
                openComponent(id);
              }}
            >
              <Preview id={id} renderer={target} mode={mode} />
              <span class="component-card-text">
                <span class="component-card-name">{id}</span>
                <span class="component-card-meta">
                  {count} {count === 1 ? "variant" : "variants"}
                </span>
              </span>
            </button>
            <button
              type="button"
              class="ghost-icon small component-insert"
              data-testid={`component-insert-${id}`}
              aria-label={`Insert ${id} on the screen`}
              disabled={!current.screen}
              title={current.screen ? `Click on ${current.screen} to place ${id}` : "Select a screen first"}
              onClick={() => {
                navigate({ view: "screen", dir: null });
                pickComponent(id);
              }}
            >
              <Icon name="plus" size={14} />
            </button>
            </div>
            {open === id && <ComponentLayers id={id} />}
            </div>
          );
        })}
      </div>
    </section>
  );
}
