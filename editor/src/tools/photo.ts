import type { EditTarget } from "../edit-target";
import type { Plan } from "../ops";
import { preloadPhoto } from "../panels/photo-model";
import { contextFor } from "./instance";
import { addPlan, type Created } from "./plans";
import { perform, selectCreated } from "./select";

export const INSERT_PHOTO_LABEL = "insert photo";

export function planAddPhoto(target: EditTarget, request: { parent: string; src: string; created?: Created }): Plan {
  return addPlan(target, {
    base: "image",
    parent: request.parent,
    verb: "insert",
    label: INSERT_PHOTO_LABEL,
    created: request.created,
    node: (id) => ({ id, type: "image", src: request.src, size: { w: 160, h: 120 }, radius: 12 }),
  });
}

export async function insertPhoto(src: string): Promise<void> {
  const context = contextFor("add");
  if (!context) return;
  const created: Created = { id: null };
  await preloadPhoto(src);
  const result = await perform("canvas", planAddPhoto(context.target, { parent: context.parent, src, created }));
  if (result.ok) selectCreated(context.screen, created.id);
}
