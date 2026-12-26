import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { renderer as defaultRenderer, type RenderImage, type Renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { navigate, openScreen, project, selection } from "../store";
import { CanvasView } from "./Canvas";
import { typingTarget } from "../typing";
import { Thumb } from "./Screens";
import { findNode, frameOffset, type LayoutNode, type LayoutResult } from "./geometry";
import {
  applyLink,
  arrowOrigin,
  cardSize,
  currentScreen,
  flowLayout,
  initialPreview,
  linkNode,
  linkScreen,
  overlayRect,
  parseFlows,
  popPreview,
  previewStart,
  stateOf,
  syncPreview,
  type FlowLink,
  type PreviewState,
  type Trigger,
} from "./flows-model";

export const previewOpen = signal(false);

const FALLBACK = { w: 240, h: 520 };
const LABEL_H = 28;
const BORDER = 1;
const COL_GAP = 96;
const ROW_GAP = 24;
const PAD = 24;
const LONG_PRESS_MS = 500;
const SWIPE_PX = 40;
const FADE_MS = 120;
const TOAST_MS = 3000;

interface CardBox {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

function readLayout(target: Renderer, screen: string): LayoutResult | null {
  try {
    return target.layout({ screen }) as LayoutResult;
  } catch {
    return null;
  }
}

export function placeCards(columns: string[][], sizes: Record<string, { w: number; h: number }>): CardBox[] {
  const cards: CardBox[] = [];
  let x = PAD;
  for (const column of columns) {
    let y = PAD;
    let width = 0;
    for (const id of column) {
      const size = sizes[id] ?? FALLBACK;
      const card = { id, x, y, w: size.w + BORDER * 2, h: size.h + LABEL_H + BORDER * 2 };
      cards.push(card);
      y += card.h + ROW_GAP;
      width = Math.max(width, card.w);
    }
    x += width + COL_GAP;
  }
  return cards;
}

function edgePoint(from: CardBox, to: CardBox): { x: number; y: number } {
  if (to.x > from.x + from.w) return { x: to.x, y: to.y + to.h / 2 };
  if (to.x + to.w < from.x) return { x: to.x + to.w, y: to.y + to.h / 2 };
  if (to.y >= from.y) return { x: to.x + to.w / 2, y: to.y };
  return { x: to.x + to.w / 2, y: to.y + to.h };
}

export function labelPoint(from: CardBox, origin: { x: number; y: number }, end: { x: number; y: number }): { x: number; y: number } {
  const dx = end.x - origin.x;
  const dy = end.y - origin.y;
  const across = dx > 0 ? (from.x + from.w - origin.x) / dx : dx < 0 ? (from.x - origin.x) / dx : Infinity;
  const down = dy > 0 ? (from.y + from.h - origin.y) / dy : dy < 0 ? (from.y - origin.y) / dy : Infinity;
  const leaves = Math.max(0, Math.min(1, across, down));
  const middle = (leaves + 1) / 2;
  return { x: origin.x + dx * middle, y: origin.y + dy * middle };
}

function endLabel(link: FlowLink): string {
  if (link.action === "set-state") return `set-state ${link.state ?? ""}`.trim();
  if (link.action === "open-url") return "url";
  return link.action;
}

function FlowMap(props: { renderer: Renderer; fit: boolean }) {
  const current = project.value;
  const revision = rendererRev.value;
  const screens = Object.keys(current?.screens ?? {});
  const flows = parseFlows(current?.flows);
  const columns = flowLayout(screens, flows);
  const layouts = useMemo(() => {
    const out: Record<string, LayoutResult | null> = {};
    if (revision === null) return out;
    for (const id of screens) out[id] = readLayout(props.renderer, id);
    return out;
  }, [revision, screens.join("|")]);
  const sizes: Record<string, { w: number; h: number; scale: number }> = {};
  for (const id of screens) {
    const layout = layouts[id];
    if (layout) sizes[id] = cardSize(layout);
  }
  const ratio = window.devicePixelRatio || 1;
  const thumbScale = (id: string) => Number(((sizes[id]?.scale ?? 0.25) * ratio).toFixed(3));
  const cards = placeCards(columns, sizes);
  const byId = new Map(cards.map((card) => [card.id, card]));
  const width = cards.reduce((max, card) => Math.max(max, card.x + card.w), 0) + PAD;
  const height = cards.reduce((max, card) => Math.max(max, card.y + card.h), 0) + PAD;
  const scroller = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState<{ w: number; h: number } | null>(null);
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const read = () => setRoom({ w: element.offsetWidth, h: element.offsetHeight });
    read();
    const observer = new ResizeObserver(read);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const zoom = props.fit && room?.w && room.h ? Math.min(1, room.w / width, room.h / height) : 1;

  const open = (id: string) => {
    openScreen(id);
    navigate({ view: "screen" });
  };

  const arrows = flows.links.map((link, index) => {
    const source = byId.get(linkScreen(link));
    if (!source) return null;
    const layout = layouts[source.id];
    const scale = sizes[source.id]?.scale ?? 1;
    const at = layout ? arrowOrigin(findNode(layout.root, linkNode(link))?.box, layout) : null;
    const origin = at
      ? { x: source.x + BORDER + at.x * scale, y: source.y + BORDER + LABEL_H + at.y * scale }
      : { x: source.x + source.w / 2, y: source.y + source.h / 2 };
    const target = link.to && (link.action === "navigate" || link.action === "overlay") ? byId.get(link.to) : undefined;
    if (!target || target.id === source.id) {
      return (
        <g key={index} data-testid={`flow-arrow-${index}`} data-action={link.action}>
          <circle class="flow-dot" cx={origin.x} cy={origin.y} r={2} />
          <text class="flow-label" x={origin.x + 6} y={origin.y - 4}>
            {link.on} {endLabel(link)}
          </text>
        </g>
      );
    }
    const end = edgePoint(source, target);
    const label = labelPoint(source, origin, end);
    return (
      <g key={index} data-testid={`flow-arrow-${index}`} data-action={link.action}>
        <line class="flow-line" x1={origin.x} y1={origin.y} x2={end.x} y2={end.y} marker-end="url(#flow-head)" />
        <text class="flow-label" x={label.x} y={label.y - 8} text-anchor="middle">
          {link.on}
        </text>
      </g>
    );
  });

  return (
    <div ref={scroller} class="flow-scroll" data-testid="flow-map" data-zoom={zoom.toFixed(3)}>
      <div class="flow-sheet" style={{ width: `${width * zoom}px`, height: `${height * zoom}px` }}>
      <div class="flow-canvas" style={{ width: `${width}px`, height: `${height}px`, transform: `scale(${zoom})` }}>
        {cards.map((card) => (
          <div
            key={card.id}
            class={`flow-card${selection.value.screen === card.id ? " active" : ""}`}
            role="button"
            tabIndex={0}
            aria-label={`Open ${card.id}`}
            data-testid={`flow-card-${card.id}`}
            style={{ left: `${card.x}px`, top: `${card.y}px`, width: `${card.w}px` }}
            onClick={() => open(card.id)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                open(card.id);
              }
            }}
          >
            <span class="flow-name mono">{card.id}</span>
            <div class="flow-thumb" style={{ height: `${card.h - LABEL_H - BORDER * 2}px` }}>
              <Thumb screen={card.id} state={null} scale={thumbScale(card.id)} />
            </div>
          </div>
        ))}
        <svg class="flow-arrows" width={width} height={height} aria-hidden="true">
          <defs>
            <marker id="flow-head" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" orient="auto">
              <path class="flow-head" d="M0 0 L8 4 L0 8 z" />
            </marker>
          </defs>
          {arrows}
        </svg>
      </div>
      </div>
    </div>
  );
}

function ImageCanvas(props: { image: RenderImage; width: number; height: number; class?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    canvas.width = props.image.width;
    canvas.height = props.image.height;
    canvas.getContext("2d")?.putImageData(new ImageData(props.image.rgba as Uint8ClampedArray<ArrayBuffer>, props.image.width, props.image.height), 0, 0);
  }, [props.image]);
  return <canvas ref={ref} class={props.class} style={{ width: `${props.width}px`, height: `${props.height}px` }} />;
}

function Hotspot(props: { testId: string; label: string; box: [number, number, number, number]; dx: number; dy: number; links: FlowLink[]; onFire: (link: FlowLink) => void }) {
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const gesture = useRef({ x: 0, fired: false });
  const pick = (trigger: Trigger) => props.links.find((link) => link.on === trigger);
  const stop = () => {
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
  };
  const fire = (link: FlowLink | undefined) => {
    if (!link) return false;
    gesture.current.fired = true;
    props.onFire(link);
    return true;
  };
  return (
    <button
      class="hotspot"
      data-testid={props.testId}
      aria-label={props.label}
      style={{ left: `${props.dx + props.box[0]}px`, top: `${props.dy + props.box[1]}px`, width: `${props.box[2]}px`, height: `${props.box[3]}px` }}
      onPointerDown={(event) => {
        gesture.current = { x: event.clientX, fired: false };
        stop();
        const long = pick("long-press");
        if (long) timer.current = setTimeout(() => fire(long), LONG_PRESS_MS);
      }}
      onPointerUp={(event) => {
        stop();
        if (gesture.current.fired) return;
        const delta = event.clientX - gesture.current.x;
        if (delta >= SWIPE_PX) fire(pick("swipe-right"));
        else if (delta <= -SWIPE_PX) fire(pick("swipe-left"));
      }}
      onPointerLeave={stop}
      onPointerCancel={stop}
      onClick={(event) => {
        event.stopPropagation();
        if (gesture.current.fired) {
          gesture.current.fired = false;
          return;
        }
        fire(pick("tap"));
        gesture.current.fired = false;
      }}
    />
  );
}

function hotspotsFor(screen: string, root: LayoutNode | null, links: FlowLink[], dx: number, dy: number, onFire: (link: FlowLink) => void) {
  if (!root) return null;
  const groups = new Map<string, FlowLink[]>();
  for (const link of links) {
    if (linkScreen(link) !== screen || link.on === "after-delay") continue;
    const id = linkNode(link);
    groups.set(id, [...(groups.get(id) ?? []), link]);
  }
  const entries = [...groups]
    .map(([id, group]) => ({ id, group, node: findNode(root, id) }))
    .filter((entry): entry is { id: string; group: FlowLink[]; node: LayoutNode } => entry.node !== null)
    .sort((a, b) => b.node.box[2] * b.node.box[3] - a.node.box[2] * a.node.box[3]);
  return entries.map((entry) => (
    <Hotspot key={entry.id} testId={`preview-node-${screen}-${entry.id}`} label={`${screen} ${entry.id}`} box={entry.node.box} dx={dx} dy={dy} links={entry.group} onFire={onFire} />
  ));
}

interface Shot {
  screen: string;
  image: RenderImage;
  layout: LayoutResult;
  offset: number;
}

function shoot(target: Renderer, screen: string, state: string | null, frame: boolean, ratio: number): Shot {
  const request = { screen, state, mode: selection.value.mode, device: selection.value.device };
  const layout = target.layout(request) as LayoutResult;
  const image = target.render({ ...request, scale: ratio, frame });
  return { screen, image, layout, offset: frame ? frameOffset(image.width, ratio, layout.width) : 0 };
}

function Preview(props: { renderer: Renderer; start: string; links: FlowLink[]; screens: string[] }) {
  const { renderer: target, links, screens } = props;
  const [state, setState] = useState<PreviewState>(() => initialPreview(props.start));
  const [leaving, setLeaving] = useState<Shot | null>(null);
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const ratio = window.devicePixelRatio || 1;
  const screen = currentScreen(state);
  const screensKey = screens.join("|");
  const baseState = stateOf(state, screen);
  const overlayKey = state.overlays.map((entry) => `${entry.screen}:${stateOf(state, entry.screen) ?? ""}`).join("|");

  const result = useMemo(() => {
    if (revision === null) return { base: null, overlays: [] as Shot[], error: null as string | null };
    try {
      const base = shoot(target, screen, baseState, true, ratio);
      const overlays = state.overlays.map((entry) => shoot(target, entry.screen, stateOf(state, entry.screen), false, ratio));
      return { base, overlays, error: null };
    } catch (failure) {
      const detail = failure as { code?: string; message?: string };
      return { base: null, overlays: [], error: detail?.message ? `${detail.code ?? "ERROR"}: ${detail.message}` : String(failure) };
    }
  }, [revision, assets, screen, baseState, overlayKey, ratio]);

  const previous = useRef<Shot | null>(null);
  const fade = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => {
    const before = previous.current;
    previous.current = result.base;
    if (!before || !result.base || before.screen === result.base.screen) return;
    setLeaving(before);
    if (fade.current !== null) clearTimeout(fade.current);
    fade.current = setTimeout(() => {
      fade.current = null;
      setLeaving(null);
    }, FADE_MS);
  }, [result.base]);
  useEffect(
    () => () => {
      if (fade.current !== null) clearTimeout(fade.current);
    },
    [],
  );

  useEffect(() => {
    setState((value) => syncPreview(value, screens, props.start));
  }, [screensKey, props.start]);

  const delayScreens = [screen, ...state.overlays.map((entry) => entry.screen)];
  const delayKey = delayScreens.join("|");
  useEffect(() => {
    const timers = links
      .filter((link) => link.on === "after-delay" && delayScreens.includes(linkScreen(link)))
      .map((link) => setTimeout(() => setState((value) => applyLink(value, link, screens)), link.delay ?? 1000));
    return () => timers.forEach(clearTimeout);
  }, [delayKey, links, screensKey]);

  useEffect(() => {
    if (!state.toast) return;
    const timer = setTimeout(() => setState((value) => ({ ...value, toast: null })), TOAST_MS);
    return () => clearTimeout(timer);
  }, [state.toast]);

  const fire = (link: FlowLink) => setState((value) => applyLink(value, link, screens));
  const canBack = state.history.length > 1 || state.overlays.length > 0;
  const { base, overlays } = result;

  const stage = base && (
    <>
      <div class="preview-base" inert={state.overlays.length > 0} aria-hidden={state.overlays.length > 0 ? "true" : undefined}>
        {hotspotsFor(screen, base.layout.root, links, base.offset, base.offset, fire)}
      </div>
      {state.overlays.length > 0 && <div class="preview-scrim" data-testid="preview-scrim" onClick={() => setState((value) => popPreview(value))} />}
      {overlays.map((shot, index) => {
        const entry = state.overlays[index];
        const rect = overlayRect(entry.position, { w: base.layout.width, h: base.layout.height }, { w: shot.layout.width, h: shot.layout.height }, base.offset);
        return (
          <div
            key={index}
            class="preview-overlay"
            data-testid="preview-overlay"
            data-position={entry.position}
            data-screen={shot.screen}
            data-state={stateOf(state, shot.screen) ?? ""}
            style={{ left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` }}
          >
            <ImageCanvas image={shot.image} width={rect.width} height={rect.height} />
            {hotspotsFor(shot.screen, shot.layout.root, links, 0, 0, fire)}
          </div>
        );
      })}
    </>
  );

  return (
    <div class="preview" data-testid="preview" data-screen={screen} data-state={baseState ?? ""} data-ready={base ? "true" : "false"} data-overlays={state.overlays.length}>
      <div class="preview-bar">
        <button data-testid="preview-back" disabled={!canBack} onClick={() => setState((value) => popPreview(value))}>
          Back
        </button>
        <span class="mono preview-path" data-testid="preview-path">
          {state.history.join(" / ")}
          {baseState ? ` @${baseState}` : ""}
        </span>
        <span class="spacer" />
        <button data-testid="preview-exit" onClick={() => (previewOpen.value = false)}>
          Exit preview
        </button>
      </div>
      <div class="preview-body">
        {leaving && (
          <div class="preview-layer preview-leaving" aria-hidden="true">
            <CanvasView image={leaving.image} scale={ratio} offset={leaving.offset} layout={null} selectedId={null} pulseIds={[]} fitKey={`leaving-${leaving.screen}`} onSelect={() => undefined} testPrefix="leaving-" />
          </div>
        )}
        <div class="preview-layer preview-current" key={screen}>
          <CanvasView
            image={base?.image ?? null}
            scale={ratio}
            offset={base?.offset ?? 0}
            layout={null}
            selectedId={null}
            pulseIds={[]}
            fitKey={`${screen}|${base?.image.width ?? 0}`}
            onSelect={() => undefined}
            stage={stage}
          />
        </div>
        {result.error && (
          <div class="canvas-error" data-testid="preview-error">
            {result.error}
          </div>
        )}
        {state.message && (
          <div class="preview-message mono" role="status" data-testid="preview-message">
            {state.message}
          </div>
        )}
        {state.toast && (
          <div class="preview-toast mono" role="status" data-testid="preview-toast">
            Open URL: {state.toast}
          </div>
        )}
      </div>
    </div>
  );
}

export function Flows(props: { renderer?: Renderer }) {
  const target = props.renderer ?? defaultRenderer;
  const current = project.value;
  const flowsKey = JSON.stringify(current?.flows ?? null);
  const flows = useMemo(() => parseFlows(current?.flows), [flowsKey]);
  const screens = Object.keys(current?.screens ?? {});
  const start = previewStart(screens, flows, selection.value.screen);
  const open = previewOpen.value;
  const [fit, setFit] = useState(false);

  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || typingTarget(event.target)) return;
      if (event.key === "Escape" && previewOpen.value) previewOpen.value = false;
      else if ((event.key === "p" || event.key === "P") && !event.repeat && start) previewOpen.value = !previewOpen.value;
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  }, [start]);

  useEffect(() => () => {
    previewOpen.value = false;
  }, []);

  if (open && start) return <Preview renderer={target} start={start} links={flows.links} screens={screens} />;

  return (
    <div class="flows" data-testid="flows">
      <div class="flows-bar">
        <span class="label">Flows</span>
        <span class="spacer" />
        <button data-testid="flow-fit" class={fit ? "active" : ""} aria-pressed={fit} title="Show every screen at once" disabled={!start} onClick={() => setFit(!fit)}>
          Fit
        </button>
        <button data-testid="preview-button" title="Preview (P)" disabled={!start} onClick={() => (previewOpen.value = true)}>
          Preview
        </button>
      </div>
      {screens.length === 0 ? <div class="empty">No screens</div> : <FlowMap renderer={target} fit={fit} />}
    </div>
  );
}
