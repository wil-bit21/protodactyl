import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { backdropFor } from "../backdrop";
import { actionAvailable, NOT_AVAILABLE_HERE, editable } from "../edit-target";
import { Icon, type IconName } from "../icons";
import { renderer as defaultRenderer, type RenderImage, type Renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { project, pulses, select, selection } from "../store";
import { DotGrid } from "../shell/DotGrid";
import { typingTarget } from "../typing";
import { modesOf } from "../shell/TopBar";
import { createToolController } from "../tools/draw";
import { handleToolKey, type KeyActions } from "../tools/keys";
import { parentLayoutOf,
  createSelectController,
  duplicateNode,
  EMPTY_OVERLAY,
  nudgeHeld,
  removeNode,
  type CanvasInteraction,
  type PointerContext,
  type ToolOverlay,
} from "../tools/select";
import { beginTextEdit, cancelText, commitNewText, commitTextEdit, textDraft, textEdit } from "../tools/text";
import {
  activeTool,
  canvasAlert,
  componentPickerOpen,
  deviceFrame,
  pendingComponent,
  setTool,
  showAlert,
  type ToolName,
} from "../tools/tool-state";
import {
  fitBeside,
  findNode,
  frameOffset,
  HANDLE_DIRS,
  handleFrame,
  outlineRect,
  toLogical,
  toViewport,
  hitTest,
  spacingLines,
  stepZoom,
  zoomAbout,
  type HandleDir,
  type LayoutNode,
  type LayoutResult,
  type ViewTransform,
} from "./geometry";
import { CanvasAlert } from "./CanvasAlert";
import { ComponentPicker } from "./ComponentPicker";
import { InlineText } from "./InlineText";
import { InsertMenu } from "./Insert";
import { currentLayout } from "./layout-state";
import { RenderWarnings } from "./RenderWarnings";
import { mark, recordRender } from "../perf";
import { canvasZoom } from "../canvas-view";
import { openMenu } from "../shell/ContextMenu";
import { layerMenu } from "./layer-menu";
import "../tools/tool-actions";
import "../tools/tools.css";

export interface LayerContext {
  view: ViewTransform;
  offset: number;
  logical: (event: { clientX: number; clientY: number }) => { x: number; y: number };
}

export interface CanvasViewProps {
  image: RenderImage | null;
  scale: number;
  offset: number;
  layout: LayoutNode | null;
  selectedId: string | null;
  pulseIds: string[];
  fitKey: string;
  onSelect: (id: string | null) => void;
  onKey?: (key: string) => boolean;
  toolbar?: ComponentChildren;
  stage?: ComponentChildren;
  extent?: { width: number; height: number };
  markIds?: string[];
  testPrefix?: string;
  interaction?: CanvasInteraction;
  overlay?: (context: { view: ViewTransform; offset: number }) => ComponentChildren;
  layer?: (context: LayerContext) => ComponentChildren;
  onDoubleClick?: (point: { x: number; y: number }) => void;
  onMenu?: (at: { x: number; y: number }, id: string) => void;
  cursor?: string;
  backdrop?: string;
}

const SKIP_POINTER = "button, input, select, textarea, [contenteditable], [role='dialog'], [role='menu'], .canvas-toolbar, .tool-alert, .tool-handle";

function skipsPointer(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(SKIP_POINTER) !== null;
}

function focusable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement) || target === document.body) return false;
  return target.matches("button, a, input, select, textarea, [tabindex]:not([role='group']), [contenteditable]");
}

export function CanvasView(props: CanvasViewProps) {
  const { image, scale, offset, layout, selectedId, pulseIds, fitKey, onSelect } = props;
  const viewportRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [view, setView] = useState<ViewTransform>({ zoom: 1, panX: 0, panY: 0 });
  const viewRef = useRef(view);
  viewRef.current = view;
  const commit = (next: ViewTransform) => {
    viewRef.current = next;
    setView(next);
  };
  const [hover, setHover] = useState<string | null>(null);
  const [alt, setAlt] = useState(false);
  const [spaceHeld, setSpaceHeld] = useState(false);
  const spaceRef = useRef(false);
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const captured = useRef(false);
  const swallow = useRef(false);
  const [panning, setPanning] = useState(false);
  const imageRef = useRef(image);
  imageRef.current = image;
  const extentRef = useRef(props.extent);
  extentRef.current = props.extent;
  const onKeyRef = useRef(props.onKey);
  onKeyRef.current = props.onKey;
  const interactionRef = useRef(props.interaction);
  interactionRef.current = props.interaction;

  const size = () => {
    const element = viewportRef.current;
    return { w: element?.clientWidth ?? 0, h: element?.clientHeight ?? 0 };
  };

  const fit = () => {
    const current = imageRef.current;
    if (!current) return;
    const { w, h } = size();
    const extent = extentRef.current;
    const bar = viewportRef.current?.parentElement?.querySelector<HTMLElement>(".canvas-toolbar");
    const taken = { right: bar ? bar.offsetLeft + bar.offsetWidth : 0, bottom: bar ? bar.offsetTop + bar.offsetHeight : 0 };
    commit(fitBeside(extent?.width ?? current.width / scale, extent?.height ?? current.height / scale, w, h, taken));
  };

  const zoomBy = (direction: 1 | -1) => {
    const { w, h } = size();
    const current = viewRef.current;
    commit(zoomAbout(current, stepZoom(current.zoom, direction), w / 2, h / 2));
  };
  const actual = () => {
    const { w, h } = size();
    commit(zoomAbout(viewRef.current, 1, w / 2, h / 2));
  };
  const zoomRef = useRef({ fit, actual, zoomBy });
  zoomRef.current = { fit, actual, zoomBy };
  useEffect(() => {
    const own = { fit: () => zoomRef.current.fit(), actual: () => zoomRef.current.actual() };
    canvasZoom.value = own;
    return () => {
      if (canvasZoom.peek() === own) canvasZoom.value = null;
    };
  }, []);

  const fitted = useRef("");
  useEffect(() => {
    if (!image || fitted.current === fitKey) return;
    fitted.current = fitKey;
    fit();
  }, [fitKey, image]);

  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !image) return;
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext("2d");
    context?.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
    mark("protodactyl:painted");
  }, [image]);

  useEffect(() => {
    const { zoomBy, fit, actual } = {
      zoomBy: (direction: 1 | -1) => zoomRef.current.zoomBy(direction),
      fit: () => zoomRef.current.fit(),
      actual: () => zoomRef.current.actual(),
    };
    const down = (event: KeyboardEvent) => {
      if (event.key === "Alt") setAlt(true);
      if (event.repeat && event.key !== " ") return;
      if (typingTarget(event.target) || event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key === " ") {
        if (focusable(event.target)) return;
        spaceRef.current = true;
        setSpaceHeld(true);
        if (event.target === document.body) event.preventDefault();
        return;
      }
      if (event.key === "+" || event.key === "=") zoomBy(1);
      else if (event.key === "-" || event.key === "_") zoomBy(-1);
      else if (event.key === "0") fit();
      else if (event.key === "1") actual();
      else onKeyRef.current?.(event.key);
    };
    const up = (event: KeyboardEvent) => {
      if (event.key === "Alt") setAlt(false);
      if (event.key === " ") {
        spaceRef.current = false;
        setSpaceHeld(false);
      }
    };
    const blur = () => {
      setAlt(false);
      spaceRef.current = false;
      setSpaceHeld(false);
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", blur);
    };
  }, [scale]);

  useEffect(() => {
    const element = viewportRef.current;
    if (!element) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      const current = viewRef.current;
      if (event.ctrlKey || event.metaKey) {
        const factor = Math.exp(-event.deltaY * 0.0025);
        commit(zoomAbout(current, current.zoom * factor, event.clientX - rect.left, event.clientY - rect.top));
      } else {
        commit({ ...current, panX: current.panX - event.deltaX, panY: current.panY - event.deltaY });
      }
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, []);

  const logical = (event: { clientX: number; clientY: number }) => {
    const rect = viewportRef.current!.getBoundingClientRect();
    const current = viewRef.current;
    return toLogical(current, rect, event, offset);
  };

  const context = (event: { clientX: number; clientY: number }): PointerContext => ({ point: logical(event), zoom: viewRef.current.zoom });

  const onPointerDown = (event: PointerEvent) => {
    if (event.button === 1 || (event.button === 0 && spaceRef.current)) {
      event.preventDefault();
      drag.current = { x: event.clientX, y: event.clientY, moved: false };
      setPanning(true);
      (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
      return;
    }
    swallow.current = false;
    const interaction = interactionRef.current;
    if (!interaction || event.button !== 0 || skipsPointer(event.target)) return;
    if (interaction.down(event, context(event))) {
      captured.current = true;
      swallow.current = true;
      (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
    }
  };

  const onPointerMove = (event: PointerEvent) => {
    setAlt(event.altKey);
    if (drag.current) {
      const dx = event.clientX - drag.current.x;
      const dy = event.clientY - drag.current.y;
      if (dx || dy) drag.current = { x: event.clientX, y: event.clientY, moved: true };
      const current = viewRef.current;
      commit({ ...current, panX: current.panX + dx, panY: current.panY + dy });
      return;
    }
    if (captured.current) {
      interactionRef.current?.move(event, context(event));
      return;
    }
    if (!layout) return;
    const point = logical(event);
    setHover(hitTest(layout, point.x, point.y)?.id ?? null);
  };

  const onPointerUp = (event: PointerEvent) => {
    drag.current = null;
    setPanning(false);
    if (captured.current) {
      captured.current = false;
      interactionRef.current?.up(event, context(event));
    }
  };

  const onPointerCancel = () => {
    drag.current = null;
    setPanning(false);
    if (captured.current) {
      captured.current = false;
      interactionRef.current?.cancel();
    }
  };

  const onClick = (event: MouseEvent) => {
    if (swallow.current) {
      swallow.current = false;
      return;
    }
    if (spaceRef.current || event.button !== 0 || !layout || skipsPointer(event.target)) return;
    const point = logical(event);
    onSelect(hitTest(layout, point.x, point.y)?.id ?? null);
  };

  const onDoubleClick = (event: MouseEvent) => {
    if (!props.onDoubleClick || skipsPointer(event.target)) return;
    props.onDoubleClick(logical(event));
  };

  const onContextMenu = (event: MouseEvent) => {
    if (!props.onMenu || !layout || skipsPointer(event.target)) return;
    event.preventDefault();
    const point = logical(event);
    const id = hitTest(layout, point.x, point.y)?.id;
    if (id) props.onMenu({ x: event.clientX, y: event.clientY }, id);
  };

  const toScreen = (x: number, y: number) => toViewport(view, offset, x, y);

  const rectFor = (node: LayoutNode) => outlineRect(view, offset, node.box);

  const selected = findNode(layout, selectedId);
  const hovered = hover && hover !== selectedId ? findNode(layout, hover) : null;
  const against = hovered ?? (alt && layout && selected ? parentLayoutOf(layout, selected.id) : null);
  const measure = alt && selected && against ? spacingLines(selected.box, against.box) : [];
  const pulsing = useMemo(
    () => pulseIds.map((id) => findNode(layout, id)).filter((node): node is LayoutNode => node !== null),
    [pulseIds, layout],
  );
  const prefix = props.testPrefix ?? "";
  const width = image ? image.width / scale : 0;
  const height = image ? image.height / scale : 0;
  const marked = (props.markIds ?? []).map((id) => findNode(layout, id)).filter((node): node is LayoutNode => node !== null);
  const cursor = panning ? "grabbing" : spaceHeld ? "grab" : (props.cursor ?? "default");

  return (
    <div
      ref={viewportRef}
      class="canvas-viewport"
      data-testid={`${prefix}canvas-viewport`}
      style={{ cursor }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerCancel}
      onPointerLeave={() => setHover(null)}
      onClick={onClick}
      onDblClick={onDoubleClick}
      onContextMenu={onContextMenu}
    >
      <DotGrid />
      <div
        class="canvas-stage"
        data-testid={`${prefix}canvas-stage`}
        data-zoom={view.zoom.toFixed(3)}
        style={{
          width: `${width}px`,
          height: `${height}px`,
          transform: `translate(${view.panX}px, ${view.panY}px) scale(${view.zoom})`,
          "--pixel": `${1 / view.zoom}px`,
        }}
      >
        <canvas ref={canvasRef} class="canvas-image" data-testid={`${prefix}canvas-image`} style={{ width: `${width}px`, height: `${height}px`, background: props.backdrop }} />
        {props.stage}
      </div>
      <svg class="canvas-overlay" aria-hidden="true">
        {pulsing.map((node) => {
          const box = rectFor(node);
          return <rect key={node.id} class="outline outline-pulse" data-testid="outline-pulse" {...box} />;
        })}
        {marked.map((node) => (
          <rect key={node.id} class="outline outline-warn" data-testid="outline-warn" data-node={node.id} {...rectFor(node)} />
        ))}
        {hovered && <rect class="outline outline-hover" data-testid="outline-hover" {...rectFor(hovered)} />}
        {selected && <rect class="outline outline-selected" data-testid="outline-selected" {...rectFor(selected)} />}
        {props.overlay?.({ view, offset })}
        {measure.map((entry, index) => {
          const from = toScreen(entry.x1, entry.y1);
          const to = toScreen(entry.x2, entry.y2);
          const label = toScreen(entry.labelX, entry.labelY);
          return (
            <g key={index} data-testid="spacing-line" data-distance={entry.label}>
              <line class="spacing-line" x1={from.x} y1={from.y} x2={to.x} y2={to.y} />
              <text class="spacing-label" x={label.x + 4} y={label.y - 4}>
                {entry.label}
              </text>
            </g>
          );
        })}
      </svg>
      {props.layer && <div class="tool-layer">{props.layer({ view, offset, logical })}</div>}
      {props.toolbar}
      <div class="canvas-zoom" role="group" aria-label="Zoom">
        <button type="button" class="ghost-icon small" aria-label="Zoom out" title="Zoom out (-)" data-testid={`${prefix}zoom-out`} onClick={() => zoomBy(-1)}>
          <Icon name="minus" size={14} />
        </button>
        <button type="button" class="zoom-percent" aria-label={`Zoom to fit, now ${Math.round(view.zoom * 100)}%`} title="Zoom to fit (0)" data-testid={`${prefix}zoom-label`} onClick={fit}>
          {Math.round(view.zoom * 100)}%
        </button>
        <button type="button" class="ghost-icon small" aria-label="Zoom in" title="Zoom in (+)" data-testid={`${prefix}zoom-in`} onClick={() => zoomBy(1)}>
          <Icon name="plus" size={14} />
        </button>
      </div>
    </div>
  );
}

interface Rendered {
  image: RenderImage;
  layout: LayoutResult;
  scale: number;
  frame: boolean;
  key: string;
  warnings: string[];
}

const TOOLS: { tool: ToolName; key: string; title: string }[] = [
  { tool: "select", key: "V", title: "Select and move (V)" },
  { tool: "frame", key: "F", title: "Draw a frame (F)" },
  { tool: "rect", key: "R", title: "Draw a rectangle (R)" },
  { tool: "ellipse", key: "O", title: "Draw an ellipse (O)" },
  { tool: "text", key: "T", title: "Add text (T)" },
  { tool: "instance", key: "I", title: "Place a component (I)" },
];

const TOOL_ICON: Record<ToolName, IconName> = {
  select: "mouse-pointer-2",
  frame: "frame",
  rect: "square",
  ellipse: "circle",
  text: "type",
  instance: "component",
};

const HANDLE_POINT: Record<HandleDir, [number, number]> = {
  nw: [0, 0],
  n: [0.5, 0],
  ne: [1, 0],
  e: [1, 0.5],
  se: [1, 1],
  s: [0.5, 1],
  sw: [0, 1],
  w: [0, 0.5],
};

export function ScreenCanvas(props: { renderer?: Renderer; markIds?: string[]; editing?: boolean }) {
  const target = props.renderer ?? defaultRenderer;
  const editing = props.editing ?? true;
  const current = selection.value;
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const frame = deviceFrame.value;
  const tool = activeTool.value;
  const [rendered, setRendered] = useState<Rendered | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [overlay, setOverlay] = useState<ToolOverlay>(EMPTY_OVERLAY);
  const ratio = window.devicePixelRatio || 1;
  const modes = modesOf(project.value?.tokens);
  const activeMode = current.mode ?? (current.screen ? project.value?.screens[current.screen]?.mode : undefined) ?? modes[0] ?? null;
  const layoutRef = useRef<LayoutNode | null>(null);
  layoutRef.current = rendered?.layout.root ?? null;

  useLayoutEffect(() => {
    if (!current.screen || revision === null) {
      setRendered(null);
      currentLayout.value = null;
      return;
    }
    try {
      const request = { screen: current.screen, state: current.state, mode: current.mode, device: current.device };
      const layout = target.layout(request) as LayoutResult;
      const image = target.render({ ...request, scale: ratio, frame });
      recordRender(image);
      setRendered({
        image,
        layout,
        scale: ratio,
        frame,
        key: `${current.screen}@${current.state ?? ""}|${current.device ?? ""}|${frame}`,
        warnings: target.warnings?.() ?? [],
      });
      currentLayout.value = { screen: current.screen, state: current.state, layout };
      setError(null);
    } catch (failure) {
      const detail = failure as { code?: string; message?: string };
      setError(detail?.message ? `${detail.code ?? "ERROR"}: ${detail.message}` : String(failure));
    }
  }, [current.screen, current.state, current.mode, current.device, frame, revision, assets, ratio]);

  const toggleFrame = () => {
    deviceFrame.value = !deviceFrame.value;
  };
  const toggleMode = () => {
    if (modes.length < 2 || !activeMode) return;
    select({ mode: modes[(modes.indexOf(activeMode) + 1) % modes.length] });
  };

  const onKey = (key: string) => {
    if (key === "m" || key === "M") toggleMode();
    else return false;
    return true;
  };

  const controllers = useMemo(() => {
    const getLayout = () => layoutRef.current;
    const picker = createSelectController({ getLayout, onSelect: (id) => select({ node: id }), setOverlay });
    const creator = createToolController({ getLayout, setOverlay, tool: () => activeTool.peek() });
    let active: CanvasInteraction | null = null;
    const dispatcher: CanvasInteraction = {
      down(event, context) {
        active = activeTool.peek() === "select" ? picker : creator;
        const handled = active.down(event, context);
        if (!handled) active = null;
        return handled;
      },
      move: (event, context) => active?.move(event, context),
      up(event, context) {
        const finished = active;
        active = null;
        finished?.up(event, context);
      },
      cancel() {
        active?.cancel();
        active = null;
      },
    };
    return { picker, dispatcher };
  }, []);

  useEffect(() => {
    if (!editing) return;
    const actions: KeyActions = {
      tool: (next) => {
        controllers.dispatcher.cancel();
        cancelText();
        pendingComponent.value = null;
        setTool(next);
      },
      toggleFrame,
      remove: () => {
        const id = selection.peek().node;
        if (id) void removeNode(id, "canvas");
      },
      duplicate: () => {
        const id = selection.peek().node;
        if (id) void duplicateNode(id, "canvas");
      },
      nudge: (dx, dy) => {
        const id = selection.peek().node;
        if (id) void nudgeHeld(id, dx, dy);
      },
      escape: () => {
        let did = controllers.picker.busy();
        controllers.picker.cancel();
        controllers.dispatcher.cancel();
        if (textDraft.peek() || textEdit.peek()) {
          cancelText();
          did = true;
        }
        if (componentPickerOpen.peek() || activeTool.peek() !== "select") {
          setTool("select");
          did = true;
        }
        if (canvasAlert.peek()) {
          showAlert("canvas", null);
          did = true;
        }
        if (!did && selection.peek().node) {
          select({ node: null });
          did = true;
        }
        return did;
      },
      hasSelection: () => selection.peek().screen !== null && selection.peek().node !== null,
    };
    const listener = (event: KeyboardEvent) => {
      handleToolKey(event, actions);
    };
    const lost = () => {
      controllers.picker.cancelBusy();
      controllers.dispatcher.cancel();
    };
    window.addEventListener("keydown", listener);
    window.addEventListener("blur", lost);
    return () => {
      window.removeEventListener("keydown", listener);
      window.removeEventListener("blur", lost);
    };
  }, [editing]);

  const pulseIds = pulses.value.filter((entry) => entry.screen === current.screen).flatMap((entry) => entry.ids);
  const offset = rendered?.frame ? frameOffset(rendered.image.width, rendered.scale, rendered.layout.width) : 0;

  if (!current.screen) return <div class="canvas-empty empty">Select a screen</div>;

  const gate = { screen: current.screen, node: current.node ?? "root", state: current.state };
  const toolsAllowed = actionAvailable(gate, "add");
  const selectedNode = current.node !== null && !current.node.includes(".") && layoutRef.current && current.node !== layoutRef.current.id ? current.node : null;
  const canResize = editing && tool === "select" && selectedNode !== null && editable({ ...gate, node: selectedNode });

  const drawOverlay = ({ view, offset: shift }: { view: ViewTransform; offset: number }) => (
    <>
      {overlay.container && <rect class="tool-drop-container" data-testid="drop-container" {...outlineRect(view, shift, overlay.container)} />}
      {overlay.draw && <rect class="tool-draw-box" data-testid="draw-box" {...outlineRect(view, shift, overlay.draw)} />}
      {overlay.line &&
        (() => {
          const from = toViewport(view, shift, overlay.line.x1, overlay.line.y1);
          const to = toViewport(view, shift, overlay.line.x2, overlay.line.y2);
          return <line class="tool-insert-line" data-testid="insertion-line" x1={from.x} y1={from.y} x2={to.x} y2={to.y} />;
        })()}
      {overlay.guides.map((guide, index) => {
        const from = guide.axis === "x" ? toViewport(view, shift, guide.at, guide.from) : toViewport(view, shift, guide.from, guide.at);
        const to = guide.axis === "x" ? toViewport(view, shift, guide.at, guide.to) : toViewport(view, shift, guide.to, guide.at);
        return <line key={index} class="tool-guide" data-testid="snap-guide" x1={from.x} y1={from.y} x2={to.x} y2={to.y} />;
      })}
    </>
  );

  const toolLayer = (layer: { view: ViewTransform; offset: number; logical: (event: { clientX: number; clientY: number }) => { x: number; y: number } }) => {
    const box = canResize ? findNode(layoutRef.current, selectedNode)?.box : undefined;
    const rect = box ? handleFrame(outlineRect(layer.view, layer.offset, box)) : null;
    const draft = textDraft.value;
    const edit = textEdit.value;
    const draftAt = draft ? toViewport(layer.view, layer.offset, draft.point.x, draft.point.y) : null;
    const editRect = edit ? outlineRect(layer.view, layer.offset, edit.box) : null;
    return (
      <>
        {rect &&
          HANDLE_DIRS.map((dir) => (
            <button
              key={dir}
              type="button"
              tabIndex={-1}
              aria-label={`Resize ${dir}`}
              class={`tool-handle tool-handle-${dir}`}
              data-testid={`handle-${dir}`}
              style={{ left: `${rect.x + rect.width * HANDLE_POINT[dir][0]}px`, top: `${rect.y + rect.height * HANDLE_POINT[dir][1]}px` }}
              onPointerDown={(event) => {
                event.stopPropagation();
                event.preventDefault();
                (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
                controllers.picker.beginResize(dir, layer.logical(event));
              }}
              onPointerMove={(event) => controllers.picker.moveResize(event, layer.logical(event))}
              onPointerUp={(event) => controllers.picker.endResize(event, layer.logical(event))}
            />
          ))}
        {draft && draftAt && (
          <InlineText
            key="draft"
            left={draftAt.x}
            top={draftAt.y}
            width={120}
            height={20}
            fontSize={14 * layer.view.zoom}
            initial=""
            testid="inline-text-new"
            onCommit={(text) => void commitNewText(text)}
            onCancel={() => {
              cancelText();
              setTool("select");
            }}
          />
        )}
        {edit && editRect && (
          <InlineText
            key={`edit-${edit.id}`}
            left={editRect.x}
            top={editRect.y}
            width={editRect.width}
            height={editRect.height}
            fontSize={edit.look.size * layer.view.zoom}
            look={edit.look}
            zoom={layer.view.zoom}
            initial={edit.text}
            testid="inline-text-edit"
            onCommit={(text) => void commitTextEdit(text)}
            onCancel={cancelText}
          />
        )}
        {editing && <CanvasAlert place="canvas" />}
      </>
    );
  };

  return (
    <>
      <CanvasView
        image={rendered?.image ?? null}
        scale={rendered?.scale ?? ratio}
        offset={offset}
        stage={rendered?.frame && <div class="device-rim" style={{ borderRadius: `${(rendered.layout.frameRadius ?? 0) + offset}px` }} />}
        layout={rendered?.layout.root ?? null}
        selectedId={current.node}
        pulseIds={pulseIds}
        markIds={props.markIds}
        backdrop={rendered && !rendered.frame ? backdropFor(rendered.layout.mode) : undefined}
        fitKey={rendered?.key ?? ""}
        onSelect={(id) => select({ node: id })}
        onKey={onKey}
        interaction={editing ? controllers.dispatcher : undefined}
        overlay={editing ? drawOverlay : undefined}
        layer={editing ? toolLayer : undefined}
        onDoubleClick={editing ? (point) => activeTool.peek() === "select" && layoutRef.current && beginTextEdit(layoutRef.current, point) : undefined}
        onMenu={
          editing
            ? (at, id) => {
                select({ node: id });
                openMenu(at, id, layerMenu(id, "canvas"));
              }
            : undefined
        }
        cursor={editing && tool !== "select" ? "crosshair" : undefined}
        toolbar={
          <div class="canvas-toolbar">
            {editing &&
              TOOLS.map((entry) => (
                <button
                  key={entry.tool}
                  type="button"
                  class={`tool-btn${tool === entry.tool ? " active" : ""}`}
                  aria-pressed={tool === entry.tool}
                  aria-label={entry.title}
                  disabled={entry.tool !== "select" && !toolsAllowed}
                  title={entry.tool !== "select" && !toolsAllowed ? NOT_AVAILABLE_HERE : entry.title}
                  data-testid={`tool-${entry.tool}`}
                  onClick={() => {
                    controllers.dispatcher.cancel();
                    cancelText();
                    pendingComponent.value = null;
                    setTool(entry.tool);
                  }}
                >
                  <Icon name={TOOL_ICON[entry.tool]} size={15} />
                </button>
              ))}
            {editing && componentPickerOpen.value && <ComponentPicker />}
            {editing && <span class="tool-sep" />}
            {editing && <InsertMenu />}
            {editing && <span class="tool-sep" />}
            <button class={frame ? "active" : ""} aria-pressed={frame} data-testid="frame-toggle" title="Device frame (Shift+F)" onClick={toggleFrame}>
              <Icon name="smartphone" size={14} />
              Device
            </button>
            <button data-testid="canvas-mode-toggle" title="Light and dark (M)" disabled={modes.length < 2} onClick={toggleMode}>
              <Icon name="contrast" size={15} />
            </button>
          </div>
        }
      />
      <RenderWarnings items={rendered?.warnings ?? []} root={rendered?.layout.root ?? null} />
      {error && (
        <div class="canvas-error" data-testid="canvas-error">
          {error}
        </div>
      )}
    </>
  );
}
