import { signal } from "@preact/signals";
import { navigate } from "../store";

export const previewOpen = signal(false);

export const playStart = signal<string | null>(null);

export function playFrom(ref: string | null): void {
  playStart.value = ref;
  previewOpen.value = true;
  navigate({ view: "flows", dir: null });
}

export function stopPreview(): void {
  previewOpen.value = false;
  playStart.value = null;
}
