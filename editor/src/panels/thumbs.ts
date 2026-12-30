import { backdropFor } from "../backdrop";
import type { RenderImage, Renderer } from "../renderer";

const MAX_CACHED = 200;
const MAX_BYTES = 64 * 1024 * 1024;

export interface ThumbRequest {
  screen: string;
  state: string | null;
  scale?: number;
  mode?: string | null;
  device?: string | null;
}

export interface ThumbImage extends RenderImage {
  backdrop: string;
}

export interface ThumbCache {
  get(key: string, request: ThumbRequest): Promise<ThumbImage | null>;
  size(): number;
  bytes(): number;
}

export function createThumbCache(target: () => Renderer, scale = 0.25, settled: () => boolean = () => true, maxBytes = MAX_BYTES): ThumbCache {
  const cache = new Map<string, ThumbImage | null>();
  let held = 0;
  let queue: Promise<unknown> = Promise.resolve();
  const dropOldest = () => {
    const oldest = cache.keys().next().value as string;
    held -= cache.get(oldest)?.rgba.length ?? 0;
    cache.delete(oldest);
  };
  return {
    size: () => cache.size,
    bytes: () => held,
    get(key, request) {
      if (cache.has(key)) return Promise.resolve(cache.get(key) ?? null);
      const askedSettled = settled();
      const job = queue.then(async () => {
        if (cache.has(key)) return cache.get(key) ?? null;
        await new Promise((resolve) => setTimeout(resolve, 0));
        let image: ThumbImage | null = null;
        try {
          const wanted = { screen: request.screen, state: request.state, ...(request.mode ? { mode: request.mode } : {}), ...(request.device ? { device: request.device } : {}) };
          const rendered = target().render({ ...wanted, scale: request.scale ?? scale });
          const layout = target().layout(wanted) as { mode?: string } | null;
          image = { width: rendered.width, height: rendered.height, rgba: rendered.rgba, backdrop: backdropFor(layout?.mode) };
        } catch {
          image = null;
        }
        if (!askedSettled || !settled()) return image;
        const size = image?.rgba.length ?? 0;
        while (cache.size && (cache.size >= MAX_CACHED || held + size > maxBytes)) dropOldest();
        cache.set(key, image);
        held += size;
        return image;
      });
      queue = job.catch(() => undefined);
      return job;
    },
  };
}
