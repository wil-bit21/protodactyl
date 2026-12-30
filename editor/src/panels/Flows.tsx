import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { Icon } from "../icons";
import { renderer as defaultRenderer, type Renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { switchMode } from "../palette/actions";
import { motionReduced, toggleMotion } from "../motion-mode";
import { openMenu } from "../shell/ContextMenu";
import { navigate, openScreen, project, selection } from "../store";
import { typingTarget } from "../typing";
import { Thumb } from "./Screens";
import { PreviewStage, type Placed } from "./PreviewStage";
import { findNode, type LayoutResult } from "./geometry";
import type { Box } from "./player";
import { playFrom, playStart, previewOpen, stopPreview } from "./play-state";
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
  refOf,
  stateOf,
  syncPreview,
  type FlowLink,
  type PreviewState,
  type Transition,
  type Trigger,
} from "./flows-model";

export { previewOpen };

const FALLBACK = { w: 240, h: 520 };
const LABEL_H = 28;
const BORDER = 1;
const COL_GAP = 96;
const ROW_GAP = 24;
const PAD = 24;
const LONG_PRESS_MS = 500;
const SWIPE_PX = 40;
const BEZEL = 16;
const TOAST_MS = 3000;

interface CardBox {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

function readLayout(target: Renderer, screen: string, mode: string | null, device: string | null): LayoutResult | null {
  try {
    return target.layout({ screen, ...(mode ? { mode } : {}), ...(device ? { device } : {}) }) as LayoutResult;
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
  if (link.to && refOf(link.to).state) return `@${refOf(link.to).state}`;
  return link.action;
}

function FlowMap(props: { renderer: Renderer; fit: boolean }) {
  const current = project.value;
  const revision = rendererRev.value;
  const screens = Object.keys(current?.screens ?? {});
  const flows = parseFlows(current?.flows);
  const { mode, device } = selection.value;
  const start = flows.start ? refOf(flows.start) : null;
  const columns = flowLayout(screens, flows);
  const layouts = useMemo(() => {
    const out: Record<string, LayoutResult | null> = {};
    if (revision === null) return out;
    for (const id of screens) out[id] = readLayout(props.renderer, id, mode, device);
    return out;
  }, [revision, screens.join("|"), mode, device]);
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
    const target = link.to && (link.action === "navigate" || link.action === "overlay") ? byId.get(refOf(link.to).screen) : undefined;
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
          {link.to && refOf(link.to).state ? ` @${refOf(link.to).state}` : ""}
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
            onContextMenu={(event) => {
              event.preventDefault();
              openMenu({ x: event.clientX, y: event.clientY }, card.id, [
                { id: "play", label: "Play from here", icon: "play", run: () => playFrom(card.id) },
                { id: "open", label: "Open screen", icon: "frame", run: () => open(card.id) },
              ]);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && event.target === event.currentTarget) {
                event.preventDefault();
                open(card.id);
              } else if ((event.key === "p" || event.key === "P") && !event.repeat && !event.ctrlKey && !event.metaKey && !event.altKey) {
                event.stopPropagation();
                playFrom(card.id);
              }
            }}
          >
            <div class="flow-head-row">
              <span class="flow-name">{card.id}</span>
              {start?.screen === card.id && (
                <span class="start-tag label" data-testid={`flow-start-${card.id}`} title="The flow starts here">
                  {start.state ? `start @${start.state}` : "start"}
                </span>
              )}
              <button
                type="button"
                class="ghost-icon small"
                aria-label={`Play from ${card.id}`}
                title="Play from here (P on the focused card)"
                tabIndex={-1}
                data-testid={`flow-play-${card.id}`}
                onClick={(event) => {
                  event.stopPropagation();
                  playFrom(card.id);
                }}
              >
                <Icon name="play" size={13} />
              </button>
            </div>
            <div class="flow-thumb" style={{ height: `${card.h - LABEL_H - BORDER * 2}px` }}>
              <Thumb screen={card.id} state={null} scale={thumbScale(card.id)} mode={mode} device={device} />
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

function Hotspot(props: { screen: string; id: string; box: Box; left: number; top: number; links: FlowLink[]; onFire: (link: FlowLink) => void }) {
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
      data-testid={`preview-node-${props.screen}-${props.id}`}
      data-screen={props.screen}
      data-touch={props.id}
      aria-label={`${props.screen} ${props.id}`}
      style={{ left: `${props.box[0] - props.left}px`, top: `${props.box[1] - props.top}px`, width: `${props.box[2]}px`, height: `${props.box[3]}px` }}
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

function hotspotsFor(screen: string, placed: Placed, links: FlowLink[], left: number, top: number, onFire: (link: FlowLink) => void) {
  const groups = new Map<string, FlowLink[]>();
  for (const link of links) {
    if (linkScreen(link) !== screen || link.on === "after-delay") continue;
    const id = linkNode(link);
    groups.set(id, [...(groups.get(id) ?? []), link]);
  }
  const entries = [...groups]
    .map(([id, group]) => ({ id, group, box: placed.rect(screen, id) }))
    .filter((entry): entry is { id: string; group: FlowLink[]; box: Box } => entry.box !== null)
    .sort((a, b) => b.box[2] * b.box[3] - a.box[2] * a.box[3]);
  return entries.map((entry) => (
    <Hotspot key={entry.id} screen={screen} id={entry.id} box={entry.box} left={left} top={top} links={entry.group} onFire={onFire} />
  ));
}

interface Step {
  transition: Transition | null;
  back: boolean;
  origin: string | null;
}

const STILL: Step = { transition: null, back: false, origin: null };

function Preview(props: { renderer: Renderer; start: string; links: FlowLink[]; screens: string[] }) {
  const { renderer: target, links, screens } = props;
  const [state, setState] = useState<PreviewState>(() => initialPreview(props.start));
  const [failure, setFailure] = useState<string | null>(null);
  const [round, setRound] = useState(0);
  const step = useRef<Step>(STILL);
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const { mode, device } = selection.value;
  const screen = currentScreen(state);
  const screensKey = screens.join("|");
  const baseState = stateOf(state, screen);
  const overlayKey = state.overlays.map((entry) => `${entry.screen}:${stateOf(state, entry.screen) ?? ""}`).join("|");

  const explain = (error: unknown) => {
    const detail = error as { code?: string; message?: string };
    return detail?.message ? `${detail.code ?? "ERROR"}: ${detail.message}` : String(error);
  };

  const result = useMemo(() => {
    if (revision === null) return { base: null, overlays: [] as LayoutResult[], error: null as string | null };
    try {
      const size = (name: string) => target.layout({ screen: name, state: stateOf(state, name), mode, device }) as LayoutResult;
      return { base: size(screen), overlays: state.overlays.map((entry) => size(entry.screen)), error: null };
    } catch (error) {
      return { base: null, overlays: [], error: explain(error) };
    }
  }, [revision, assets, screen, baseState, overlayKey, mode, device]);
  useEffect(() => setFailure(null), [revision, screen, baseState, overlayKey]);

  const change = (next: (value: PreviewState) => PreviewState, how: Step = STILL) => {
    step.current = how;
    setState(next);
  };

  useEffect(() => {
    change((value) => syncPreview(value, screens, props.start));
  }, [screensKey, props.start]);

  const fire = (link: FlowLink) =>
    change((value) => applyLink(value, link, screens), {
      transition: link.transition ?? null,
      back: link.action === "back" || link.action === "close-overlay",
      origin: link.on === "after-delay" ? null : linkNode(link),
    });
  const goBack = () => change(popPreview, { ...STILL, back: true });

  const delayScreens = [screen, ...state.overlays.map((entry) => entry.screen)];
  const delayKey = [...delayScreens, baseState ?? "", overlayKey, round].join("|");
  useEffect(() => {
    const timers = links
      .filter((link) => link.on === "after-delay" && delayScreens.includes(linkScreen(link)))
      .map((link) => setTimeout(() => fire(link), link.delay ?? 1000));
    return () => timers.forEach(clearTimeout);
  }, [delayKey, links, screensKey]);

  useEffect(() => {
    if (!state.toast) return;
    const timer = setTimeout(() => setState((value) => ({ ...value, toast: null })), TOAST_MS);
    return () => clearTimeout(timer);
  }, [state.toast]);

  const canBack = state.history.length > 1 || state.overlays.length > 0;
  const { base, overlays } = result;
  const api = target.player;
  const error = result.error ?? failure ?? (api ? null : "This renderer cannot play a preview");
  const linked = (name: string) => [...new Set(links.filter((link) => linkScreen(link) === name && link.on !== "after-delay").map(linkNode))];
  const watch = [screen, ...state.overlays.map((entry) => entry.screen)].map((name) => ({ screen: name, ids: linked(name) }));

  return (
    <div class="preview" data-testid="preview" data-screen={screen} data-state={baseState ?? ""} data-ready={base ? "true" : "false"} data-overlays={state.overlays.length}>
      <div class="preview-bar">
        <button class="with-icon" data-testid="preview-back" disabled={!canBack} onClick={goBack}>
          <Icon name="arrow-left" size={14} />
          Back
        </button>
        <button
          class="ghost-icon"
          data-testid="preview-restart"
          aria-label="Restart preview"
          title="Restart preview"
          onClick={() => {
            api?.close();
            setRound((value) => value + 1);
            change(() => initialPreview(props.start));
          }}
        >
          <Icon name="rotate-ccw" size={14} />
        </button>
        <span class="preview-path" data-testid="preview-path">
          {state.history.join(" / ")}
          {baseState ? ` @${baseState}` : ""}
        </span>
        <span class="spacer" />
        <button
          class={`ghost-icon${motionReduced.value ? " active" : ""}`}
          aria-label="Reduce motion"
          aria-pressed={motionReduced.value}
          title={motionReduced.value ? "Motion is reduced. Click to play animations in full." : "Reduce motion"}
          data-testid="preview-motion"
          onClick={toggleMotion}
        >
          <Icon name="activity" size={14} />
        </button>
        <button data-testid="preview-exit" onClick={stopPreview}>
          Exit preview
        </button>
      </div>
      <div class="preview-body">
        {base && api && (
          <PreviewStage
            key={round}
            api={api}
            cast={{
              screen,
              state: baseState,
              overlays: state.overlays.map((entry) => ({ screen: entry.screen, state: stateOf(state, entry.screen), position: entry.position })),
              mode,
              device,
              ...step.current,
            }}
            size={{ width: base.width, height: base.height, bezel: BEZEL, radius: base.frameRadius ?? 0 }}
            revision={`${revision}:${assets}`}
            watch={watch}
            onError={(problem) => setFailure(explain(problem))}
          >
            {(placed) => (
              <>
                <div class="preview-base" inert={state.overlays.length > 0} aria-hidden={state.overlays.length > 0 ? "true" : undefined}>
                  {hotspotsFor(screen, placed, links, 0, 0, fire)}
                </div>
                {state.overlays.length > 0 && <div class="preview-scrim" data-testid="preview-scrim" onClick={goBack} />}
                {overlays.map((layout, index) => {
                  const entry = state.overlays[index];
                  if (!entry) return null;
                  const rect = overlayRect(entry.position, { w: base.width, h: base.height }, { w: layout.width, h: layout.height }, 0);
                  const left = rect.left * placed.scale;
                  const top = rect.top * placed.scale;
                  return (
                    <div
                      key={index}
                      class="preview-overlay"
                      data-testid="preview-overlay"
                      data-position={entry.position}
                      data-screen={entry.screen}
                      data-state={stateOf(state, entry.screen) ?? ""}
                      style={{ left: `${left}px`, top: `${top}px`, width: `${rect.width * placed.scale}px`, height: `${rect.height * placed.scale}px` }}
                    >
                      {hotspotsFor(entry.screen, placed, links, left, top, fire)}
                    </div>
                  );
                })}
              </>
            )}
          </PreviewStage>
        )}
        {error && (
          <div class="canvas-error" role="alert" data-testid="preview-error">
            {error}
          </div>
        )}
        {state.message && (
          <div class="preview-message" role="status" data-testid="preview-message">
            {state.message}
          </div>
        )}
        {state.toast && (
          <div class="preview-toast" role="status" data-testid="preview-toast">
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
  const wanted = playStart.value;
  const start = wanted && screens.includes(refOf(wanted).screen) ? wanted : previewStart(screens, flows, selection.value.screen);
  const open = previewOpen.value;
  const [fit, setFit] = useState(false);

  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey || typingTarget(event.target)) return;
      if (event.key === "Escape" && previewOpen.value && !document.querySelector('[role="dialog"], [role="menu"]')) stopPreview();
      else if ((event.key === "m" || event.key === "M") && !event.repeat) switchMode();
      else if ((event.key === "p" || event.key === "P") && !event.repeat && start) previewOpen.value ? stopPreview() : (previewOpen.value = true);
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  }, [start]);

  useEffect(() => stopPreview, []);

  if (open && start) return <Preview key={wanted ?? ""} renderer={target} start={start} links={flows.links} screens={screens} />;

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
