export interface IdNode {
  id?: string;
  children?: IdNode[];
}

export const ID_PATTERN = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

export function isValidId(id: string): boolean {
  return ID_PATTERN.test(id);
}

export function collectIds(root: IdNode | null | undefined): Set<string> {
  const ids = new Set<string>();
  const walk = (node: IdNode | null | undefined) => {
    if (!node) return;
    if (typeof node.id === "string") ids.add(node.id);
    for (const child of node.children ?? []) walk(child);
  };
  walk(root);
  return ids;
}

export function nextFreeId(taken: ReadonlySet<string>, base: string): string {
  for (let n = 1; ; n += 1) {
    const candidate = `${base}-${n}`;
    if (!taken.has(candidate)) return candidate;
  }
}

export function copyId(taken: ReadonlySet<string>, id: string): string {
  const first = `${id.replace(/-copy(-\d+)?$/, "")}-copy`;
  if (!taken.has(first)) return first;
  for (let n = 2; ; n += 1) {
    const candidate = `${first}-${n}`;
    if (!taken.has(candidate)) return candidate;
  }
}
