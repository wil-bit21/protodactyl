import { useContext, useId } from "preact/hooks";
import { toggleEdge } from "../../edit-target";
import { Panel } from "./context";
import { EDGES } from "./choices";
import { Row } from "./fields";

function listOf(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((entry): entry is string => typeof entry === "string") : [];
}

function EdgeToggle(props: { edge: string; label: string; current: string[]; write: (edge: string, on: boolean) => void }) {
  const id = useId();
  const error = useContext(Panel).errors.safeArea;
  return (
    <label class="edge-toggle" for={id}>
      <input
        id={id}
        type="checkbox"
        class="check"
        checked={props.current.includes(props.edge)}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? "safeArea-error" : undefined}
        data-testid={`check-safeArea.${props.edge}`}
        onChange={(event) => props.write(props.edge, event.currentTarget.checked)}
      />
      <span>{props.label}</span>
    </label>
  );
}

export function SafeAreaToggles() {
  const ctx = useContext(Panel);
  const live = ctx.live();
  const current = listOf(live.safeArea);
  const layout = live.layout as Record<string, unknown> | undefined;
  const ignored = current.length > 0 && (layout === undefined || layout.mode === "none");
  const write = (edge: string, on: boolean) => void ctx.commit("safeArea", toggleEdge(edge, on));
  return (
    <>
      <Row label="Safe area" field="safeArea">
        <div class="edge-toggles" role="group" aria-label="Safe area edges">
          {EDGES.map(([edge, label]) => (
            <EdgeToggle key={edge} edge={edge} label={label} current={current} write={write} />
          ))}
        </div>
      </Row>
      {ignored && (
        <div class="prop-muted prop-note" data-testid="safe-area-ignored">
          Ignored until the layout mode is Row or Column.
        </div>
      )}
    </>
  );
}
export function SafeInsets() {
  const { node, insets } = useContext(Panel);
  const edges = node.safeArea ?? [];
  if (edges.length === 0) return null;
  const padding = Array.isArray(node.resolved.layout?.padding) ? (node.resolved.layout.padding as number[]) : [0, 0, 0, 0];
  return (
    <div class="safe-insets prop-muted" data-testid="safe-insets">
      {EDGES.map(([edge, label], index) =>
        edges.includes(edge) ? (
          <div key={edge} data-testid={`safe-inset-${edge}`}>
            {label}: padding {padding[index] ?? 0} + safe area {insets?.[index] ?? 0}
          </div>
        ) : null,
      )}
    </div>
  );
}
