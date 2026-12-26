import { decodePng } from "./panels/png";
import type { RenderImage } from "./renderer";

export function mark(name: string): void {
  if ((globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__) performance.mark(name);
}

export function recordRender(image: RenderImage): void {
  const scope = globalThis as {
    __PROTODACTYL_TEST__?: boolean;
    __PROTODACTYL_LAST_RENDER__?: RenderImage;
    __PROTODACTYL_DECODE_PNG__?: typeof decodePng;
  };
  if (!scope.__PROTODACTYL_TEST__) return;
  scope.__PROTODACTYL_LAST_RENDER__ = image;
  scope.__PROTODACTYL_DECODE_PNG__ = decodePng;
}
