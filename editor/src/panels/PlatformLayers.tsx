import { useState } from "preact/hooks";
import { view } from "../ops";
import { select, selection } from "../store";
import { resolveStateTree } from "../state-target";
import { FORM_LABELS, type Form, hiddenForForm, layoutForm, otherForm, previewForm } from "./platform-model";
import "../shell/platform.css";

export function PlatformBadge(props: { id: string; platform: unknown }) {
  if (props.platform !== "ios" && props.platform !== "android") return null;
  const label = FORM_LABELS[props.platform as Form];
  return (
    <span class="platform-badge" title={`Exists only on ${label}`} data-testid={`layer-platform-${props.id}`}>
      {label}
    </span>
  );
}

export function HiddenForPlatform() {
  const [open, setOpen] = useState(false);
  const { screen, state } = selection.value;
  const form = layoutForm();
  if (!screen || !form) return null;
  const file = view().file(`screens/${screen}.json`);
  const hidden = hiddenForForm(state === null ? file?.root : resolveStateTree(file, state), form);
  if (!hidden.length) return null;
  const other = otherForm(form);
  const label = FORM_LABELS[other];
  return (
    <div class="platform-hidden">
      <button type="button" aria-expanded={open} data-testid="layers-platform-hidden" onClick={() => setOpen(!open)}>
        {`${hidden.length} ${hidden.length === 1 ? "node" : "nodes"} for ${label} ${hidden.length === 1 ? "is" : "are"} hidden on this device`}
      </button>
      {open &&
        hidden.map((node) => (
          <button
            key={node.id}
            type="button"
            class="platform-inactive"
            title={`Show it on a device with ${label}`}
            data-hidden-id={node.id}
            onClick={() => {
              previewForm(other);
              select({ node: node.id });
            }}
          >
            <span>{typeof node.name === "string" && node.name ? `${node.name} ` : ""}<span class="mono">{node.id}</span></span>
            <span class="kind">{String(node.type)}</span>
          </button>
        ))}
    </div>
  );
}
