import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { motionReduced } from "../motion-mode";
import { Painter, type Box, type Cast, type PlayApi } from "./player";

export interface Placed {
  scale: number;
  edge: number;
  width: number;
  height: number;
  rect: (screen: string, id: string) => Box | null;
}

const MARGIN = 24;
const DRAG_PX = 6;
const SETTLE_MS = 80;
const HINT_MS = 600;

export function PreviewStage(props: {
  api: PlayApi;
  cast: Omit<Cast, "scale" | "framed" | "reduced">;
  size: { width: number; height: number; bezel: number; radius: number };
  revision: string;
  watch: { screen: string; ids: string[] }[];
  onError: (error: unknown) => void;
  children: (placed: Placed) => ComponentChildren;
}) {
  const { api, size } = props;
  const host = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const painter = useRef<Painter | null>(null);
  const [room, setRoom] = useState<{ w: number; h: number } | null>(null);
  const [rects, setRects] = useState<Record<string, Record<string, Box>>>({});
  const loop = useRef<{ raf: number; run: () => void }>({ raf: 0, run: () => undefined });
  const watched = useRef(props.watch);
  watched.current = props.watch;
  const gesture = useRef<{ x: number; y: number; moved: boolean; held: boolean; trace: { x: number; y: number; t: number }[] } | null>(null);
  const swallow = useRef(false);
  const [hint, setHint] = useState(false);

  const outer = { w: size.width + size.bezel * 2, h: size.height + size.bezel * 2 };
  const fit = room ? Math.max(0.1, Math.min(1, (room.w - MARGIN * 2) / outer.w, (room.h - MARGIN * 2) / outer.h)) : 0;
  const ratio = window.devicePixelRatio || 1;
  const pixels = Math.round(fit * ratio * 1000) / 1000;
  const zoom = pixels / ratio;

  useLayoutEffect(() => {
    const node = host.current;
    if (!node) return;
    const measure = () => setRoom({ w: node.clientWidth, h: node.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!hint) return;
    const timer = setTimeout(() => setHint(false), HINT_MS);
    return () => clearTimeout(timer);
  }, [hint]);

  const toStage = (event: { clientX: number; clientY: number }): [number, number] => {
    const box = canvas.current!.getBoundingClientRect();
    return [(event.clientX - box.left) / zoom - size.bezel, (event.clientY - box.top) / zoom - size.bezel];
  };

  useLayoutEffect(() => {
    loop.current.run = () => {
      loop.current.raf = 0;
      const pen = canvas.current?.getContext("2d");
      if (!pen) return;
      const frame = api.frame(performance.now());
      if (!frame) return;
      painter.current ??= new Painter((id) => api.raster(id));
      painter.current.paint(pen, frame, pixels);
      const next: Record<string, Record<string, Box>> = {};
      for (const { screen, ids } of watched.current) next[screen] = { ...next[screen], ...api.rects(screen, ids) };
      setRects((before) => (JSON.stringify(before) === JSON.stringify(next) ? before : next));
      if (frame.active) wake();
    };
  });
  const wake = () => {
    if (loop.current.raf === 0) loop.current.raf = requestAnimationFrame(() => loop.current.run());
  };

  const wanted = JSON.stringify([props.cast.screen, props.cast.state, props.cast.overlays, props.cast.mode, props.cast.device]);
  useLayoutEffect(() => {
    if (!pixels) return;
    try {
      api.play({ ...props.cast, scale: pixels, framed: size.bezel > 0, reduced: motionReduced.peek() }, performance.now());
      loop.current.run();
    } catch (error) {
      props.onError(error);
    }
  }, [wanted, props.revision, pixels, size.width, size.height]);

  useEffect(
    () => () => {
      cancelAnimationFrame(loop.current.raf);
      api.close();
    },
    [api],
  );

  useEffect(() => {
    const node = host.current;
    if (!node || !zoom) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const [x, y] = toStage(event);
      const unit = event.deltaMode === 1 ? 16 : 1;
      const across = event.shiftKey && event.deltaX === 0;
      const dx = (across ? event.deltaY : event.deltaX) * unit;
      const dy = (across ? 0 : event.deltaY) * unit;
      if (api.wheel(x, y, dx / zoom, dy / zoom, performance.now())) wake();
    };
    node.addEventListener("wheel", wheel, { passive: false });
    return () => node.removeEventListener("wheel", wheel);
  }, [api, zoom]);

  const down = (event: PointerEvent) => {
    if (event.button !== 0) return;
    gesture.current = { x: event.clientX, y: event.clientY, moved: false, held: false, trace: [] };
    swallow.current = false;
    const spot = (event.target as Element).closest<HTMLElement>("[data-touch]");
    if (spot) {
      api.press(spot.dataset.screen!, spot.dataset.touch!, ...toStage(event), performance.now());
      wake();
    }
  };
  const move = (event: PointerEvent) => {
    const now = gesture.current;
    if (!now) return;
    const dx = event.clientX - now.x;
    const dy = event.clientY - now.y;
    if (!now.moved) {
      if (Math.hypot(dx, dy) < DRAG_PX) return;
      now.moved = true;
      now.held = api.grab(...toStage(event), -dx, -dy);
      if (now.held) {
        swallow.current = true;
        api.release(performance.now());
        host.current?.setPointerCapture?.(event.pointerId);
      }
    }
    if (!now.held) return;
    api.drag(-dx / zoom, -dy / zoom, performance.now());
    now.x = event.clientX;
    now.y = event.clientY;
    now.trace.push({ x: event.clientX, y: event.clientY, t: performance.now() });
    wake();
  };
  const up = () => {
    const now = gesture.current;
    gesture.current = null;
    const time = performance.now();
    api.release(time);
    if (now?.held) {
      const recent = now.trace.filter((point) => time - point.t < SETTLE_MS);
      const first = recent[0];
      const last = recent[recent.length - 1];
      const span = first && last ? last.t - first.t : 0;
      const speed = (from: number, to: number) => (span > 0 ? -(to - from) / span / zoom : 0);
      api.letGo(first ? speed(first.x, last.x) : 0, first ? speed(first.y, last.y) : 0, time);
    }
    wake();
  };

  const placed: Placed = {
    scale: zoom,
    edge: size.bezel * zoom,
    width: size.width * zoom,
    height: size.height * zoom,
    rect: (screen, id) => {
      const box = rects[screen]?.[id];
      return box ? [box[0] * zoom, box[1] * zoom, box[2] * zoom, box[3] * zoom] : null;
    },
  };
  return (
    <div
      ref={host}
      class={`preview-host${hint ? " hinting" : ""}`}
      data-testid="preview-host"
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onClick={(event) => {
        if (!(event.target as Element).closest("button, .preview-scrim")) setHint(true);
      }}
      onClickCapture={(event) => {
        if (!swallow.current) return;
        swallow.current = false;
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <div class="preview-device" style={{ width: `${outer.w * zoom}px`, height: `${outer.h * zoom}px` }}>
        <canvas ref={canvas} class="preview-canvas" data-testid="canvas-image" style={{ width: `${outer.w * zoom}px`, height: `${outer.h * zoom}px` }} />
        <div class="device-rim" style={{ borderRadius: `${(size.radius + size.bezel) * zoom}px` }} />
        <div class="preview-touch" style={{ left: `${placed.edge}px`, top: `${placed.edge}px`, width: `${placed.width}px`, height: `${placed.height}px` }}>
          {zoom > 0 && props.children(placed)}
        </div>
      </div>
    </div>
  );
}
