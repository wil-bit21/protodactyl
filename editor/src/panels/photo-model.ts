import type { FieldChange } from "../edit-target";
import { CHANGED_BY_ANOTHER } from "../refusal";
import { renderer } from "../renderer";
import type { Problem } from "../shell/problems";
import { SOURCE_PHOTO_PREFIX } from "./properties/choices";

export interface ShownPhoto {
  id: string;
  request: string;
  category: string | null;
  title: string | null;
}

export interface PhotoText {
  id: string;
  title: string;
  request: string | null;
}

export function photoKeyOf(src: string): string {
  return `.protodactyl/photos/${src.slice(SOURCE_PHOTO_PREFIX.length)}.webp`;
}

export async function preloadPhoto(src: string): Promise<void> {
  if (!renderer.ready()) return;
  await renderer.refreshAsset(photoKeyOf(src)).catch(() => undefined);
}

export function describePhoto(src: string, photo: ShownPhoto | undefined): PhotoText | null {
  if (!photo || photo.request !== src) return null;
  const pinned = src === `${SOURCE_PHOTO_PREFIX}${photo.id}`;
  return { id: photo.id, title: photo.title ?? photo.id, request: pinned ? null : `${src} \u2192 ${photo.id}` };
}

export function unknownPhoto(items: Problem[], file: string, src: string): Problem | null {
  return items.find((item) => item.code === "UNKNOWN_PHOTO" && item.file === file && item.message.includes(`"${src}"`)) ?? null;
}

export function replaceWithPhoto(field: "src" | "fill.src", seen: string, src: string, own: string | null = null): (node: Record<string, any>) => FieldChange[] | { refused: string } {
  return (node) => {
    const holder = field === "src" ? node : node.fill?.type === "image" ? node.fill : null;
    const current = holder?.src ?? "";
    if (!holder || (current !== seen && current !== own)) return { refused: CHANGED_BY_ANOTHER };
    return current === src ? [] : [{ kind: "set", field, value: src }];
  };
}
