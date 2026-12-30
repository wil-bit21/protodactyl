import { signal } from "@preact/signals";

export interface CanvasZoom {
  fit: () => void;
  actual: () => void;
}

export const canvasZoom = signal<CanvasZoom | null>(null);
