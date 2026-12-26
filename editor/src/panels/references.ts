export interface ReferenceText {
  text: string;
  file: string;
}

const FILE_PART = /^(\S+?\.json):?\s*(.*)$/;

function nodeText(rest: string): string | null {
  const node = /^([^.\s]+)\.(.+)$/.exec(rest);
  if (!node) return null;
  if (node[2] === "component") return `node "${node[1]}" shows this component`;
  return `node "${node[1]}", ${node[2].replace(/\./g, " ")}`;
}

function componentText(id: string, rest: string): string {
  if (!rest) return `Component ${id}`;
  const rule = /^variantRules\[(\d+)\]/.exec(rest);
  if (rule) return `Component ${id}: variant rule ${Number(rule[1]) + 1}`;
  return `Component ${id}: ${nodeText(rest) ?? rest}`;
}

function screenText(id: string, rest: string): string {
  const state = /^states\.([^.]+)\.overrides\[(\d+)\]\s*(.*)$/.exec(rest);
  if (state) {
    const inside = nodeText(state[3]);
    return `Screen ${id}, state "${state[1]}": override ${Number(state[2]) + 1}${inside ? `, ${inside}` : ""}`;
  }
  const stateOnly = /^states\.([^.]+)/.exec(rest);
  if (stateOnly) return `Screen ${id}, state "${stateOnly[1]}"`;
  const note = /^annotations\[(\d+)\]/.exec(rest);
  if (note) return `Screen ${id}: annotation ${Number(note[1]) + 1}`;
  const node = nodeText(rest);
  if (node) return `Screen ${id}: ${node}`;
  return rest ? `Screen ${id}: ${rest}` : `Screen ${id}`;
}

function flowText(rest: string): string {
  const link = /^links\[(\d+)\]\.(from|to)/.exec(rest);
  if (link) return `Flow link ${Number(link[1]) + 1} ${link[2] === "from" ? "starts" : "ends"} at this node`;
  return rest ? `Flows: ${rest}` : "Flows";
}

export function describeReference(reference: string): ReferenceText {
  const parts = FILE_PART.exec(reference.trim());
  if (!parts) return { text: reference, file: reference };
  const [, file, rest] = parts;
  const where = rest ? `${file} ${rest}` : file;
  const screen = /^screens\/(.+)\.json$/.exec(file);
  if (screen) return { text: screenText(screen[1], rest), file: where };
  const component = /^components\/(.+)\.json$/.exec(file);
  if (component) return { text: componentText(component[1], rest), file: where };
  if (file === "flows.json") return { text: flowText(rest), file: where };
  if (file === "tokens.json") return { text: rest ? `Token ${rest}` : "Tokens", file: where };
  return { text: reference, file: where };
}
