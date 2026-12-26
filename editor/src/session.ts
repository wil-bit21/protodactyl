import "./ops";
import { effect, signal } from "@preact/signals";
import { ApiError } from "./api";
import { isWasmError, renderer, type Renderer } from "./renderer";
import { assetChanges, project } from "./store";

export const rendererRev = signal<string | null>(null);
export const rendererError = signal<string | null>(null);
export const assetRev = signal(0);

let previews = 0;

export function markPreview(): void {
  const current = rendererRev.value;
  if (current === null) return;
  previews += 1;
  rendererRev.value = `${current.replace(/~p\d+$/, "")}~p${previews}`;
}

export function startRendererSync(target: Renderer = renderer): () => void {
  let latest = 0;
  const stopAssets = effect(() => {
    const { paths } = assetChanges.value;
    if (!paths.length) return;
    void Promise.allSettled(paths.map((path) => target.refreshAsset(path))).then((results) => {
      let changed = false;
      results.forEach((result, index) => {
        if (result.status === "fulfilled") {
          changed = true;
        } else if (result.reason instanceof ApiError && result.reason.status === 404) {
          target.removeAsset(paths[index]);
          changed = true;
        }
      });
      if (changed) assetRev.value += 1;
    });
  });
  const stopSync = effect(() => {
    const current = project.value;
    if (!current) return;
    const ticket = ++latest;
    target
      .sync(current.files, current.projectRev, current.fileRevs)
      .then(() => {
        if (ticket !== latest) return;
        rendererError.value = null;
        rendererRev.value = current.projectRev;
      })
      .catch((error: unknown) => {
        if (ticket !== latest) return;
        rendererError.value = isWasmError(error) ? `${error.code}: ${error.message}` : String(error);
      });
  });
  return () => {
    stopAssets();
    stopSync();
  };
}
