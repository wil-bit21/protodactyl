import type { ChangeSpec, FieldChange } from "./edit-target";

type Raw = Record<string, any>;

interface Declared {
  variants?: Record<string, unknown[]>;
  props?: Record<string, { type?: string }>;
}

function fits(type: string | undefined, value: unknown): boolean {
  if (type === "boolean") return typeof value === "boolean";
  if (type === "number") return typeof value === "number";
  return typeof value === "string";
}

export function swapComponent(id: string, read: (id: string) => Declared | null): ChangeSpec {
  return (node: Raw) => {
    if (node.component === id) return [];
    const next = read(id);
    if (!next) return { refused: `The component "${id}" is no longer in this project.` };
    const changes: FieldChange[] = [{ kind: "set", field: "component", value: id }];
    for (const [axis, value] of Object.entries(node.variant ?? {})) {
      if (!next.variants?.[axis]?.some((option) => option === value)) changes.push({ kind: "unset", field: `variant.${axis}`, verb: "remove" });
    }
    for (const [name, value] of Object.entries(node.props ?? {})) {
      const declared = next.props?.[name];
      if (!declared || !fits(declared.type, value)) changes.push({ kind: "unset", field: `props.${name}`, verb: "remove" });
    }
    return changes;
  };
}
