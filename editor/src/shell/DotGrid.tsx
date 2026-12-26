import { useEffect, useRef } from "preact/hooks";

const STEP = 16;

function paint(canvas: HTMLCanvasElement) {
  const ratio = window.devicePixelRatio || 1;
  const { clientWidth, clientHeight } = canvas;
  canvas.width = Math.max(1, Math.floor(clientWidth * ratio));
  canvas.height = Math.max(1, Math.floor(clientHeight * ratio));
  const context = canvas.getContext("2d");
  if (!context) return;
  context.scale(ratio, ratio);
  context.fillStyle = getComputedStyle(canvas).getPropertyValue("--grid-dot").trim();
  for (let y = STEP / 2; y < clientHeight; y += STEP) {
    for (let x = STEP / 2; x < clientWidth; x += STEP) {
      context.fillRect(x, y, 1, 1);
    }
  }
}

export function DotGrid() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    paint(canvas);
    const observer = new ResizeObserver(() => paint(canvas));
    observer.observe(canvas);
    return () => observer.disconnect();
  }, []);
  return <canvas ref={ref} class="dotgrid" aria-hidden="true" />;
}
