import { view } from "./ops";
import { findNode } from "./state-overrides";
import { shownTree } from "./state-tree";
import { select, selection } from "./store";
import { collectIds, type IdNode } from "./tools/ids";

function pathTo(node: IdNode, id: string): number[] | null {
  if (node.id === id) return [];
  for (const [at, child] of (node.children ?? []).entries()) {
    const rest = pathTo(child, id);
    if (rest) return [at, ...rest];
  }
  return null;
}

function treeNow(): IdNode | null {
  const { screen, state } = selection.peek();
  return screen ? shownTree(view().file(`screens/${screen}.json`), state) : null;
}

export function followRename(): () => void {
  const { screen, state, node } = selection.peek();
  const before = treeNow();
  if (!node || !before) return () => {};
  const [owner, ...inside] = node.split(".");
  const path = pathTo(before, owner);
  const known = collectIds(before);
  return () => {
    const now = selection.peek();
    if (!path || now.screen !== screen || now.state !== state || now.node !== node) return;
    const tree = treeNow();
    if (!tree || findNode(tree, owner)) return;
    const there = path.reduce<IdNode | undefined>((at, index) => at?.children?.[index], tree)?.id;
    if (there && !known.has(there)) select({ node: [there, ...inside].join(".") });
  };
}
