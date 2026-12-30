import { useState } from "preact/hooks";
import { Icon } from "../icons";
import { select } from "../store";
import { findNode, type LayoutNode } from "./geometry";
import "./render-warnings.css";

export interface RenderWarning {
  code: string | null;
  at: string | null;
  message: string;
  hint: string | null;
}

export function parseWarning(text: string): RenderWarning {
  const match = /^([A-Z][A-Z0-9_]*) at (\S+?): ([\s\S]*)$/.exec(text);
  if (!match) return { code: null, at: null, message: text, hint: null };
  const cut = match[3].indexOf("; ");
  return {
    code: match[1],
    at: match[2],
    message: cut === -1 ? match[3] : match[3].slice(0, cut),
    hint: cut === -1 ? null : match[3].slice(cut + 2),
  };
}

export function nodeAt(root: LayoutNode | null, at: string | null): string | null {
  const parts = (at ?? "").replace(/^[^/]*\//, "").split(".");
  for (let length = parts.length; length > 0; length -= 1) {
    const id = parts.slice(0, length).join(".");
    if (id && findNode(root, id)) return id;
  }
  return null;
}

export function RenderWarnings(props: { items: string[]; root: LayoutNode | null }) {
  const [folded, setFolded] = useState<string | null>(null);
  const key = props.items.join("\n");
  const open = folded !== key;
  if (!props.items.length) return null;
  return (
    <div class="render-warnings" role="status" aria-label="Warnings about this drawing" data-testid="render-warnings">
      <button type="button" class="render-warnings-toggle" aria-expanded={open} title={open ? "Fold" : "Show"} data-testid="render-warnings-toggle" onClick={() => setFolded(open ? key : null)}>
        <Icon name={open ? "chevron-down" : "chevron-right"} size={12} />
        {props.items.length === 1 ? "1 warning" : `${props.items.length} warnings`}
      </button>
      {open && props.items.map((text, index) => {
        const warning = parseWarning(text);
        const id = nodeAt(props.root, warning.at);
        return (
          <div class="render-warning" key={`${index}:${text}`} data-code={warning.code}>
            <span class="render-warning-message">{warning.message}</span>
            {warning.hint && <span class="render-warning-hint">{warning.hint}</span>}
            {id && (
              <button type="button" data-testid={`render-warning-select-${id}`} onClick={() => select({ node: id })}>
                Select <span class="mono">{id}</span>
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}
