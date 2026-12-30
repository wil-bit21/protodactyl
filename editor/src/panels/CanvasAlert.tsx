import { Icon } from "../icons";
import { openComponent } from "../store";
import { canvasAlert, layersAlert, showAlert, type Place } from "../tools/tool-state";
import { EDIT_THE_COMPONENT } from "../tools/drop";
import "../tools/tools.css";

export function CanvasAlert(props: { place: Place }) {
  const alert = props.place === "canvas" ? canvasAlert.value : layersAlert.value;
  if (!alert) return null;
  const prefix = props.place === "canvas" ? "canvas" : "layers";
  const note = alert.kind === "note";
  return (
    <div class={`tool-alert tool-alert-${props.place}${note ? " tool-alert-note" : ""}`} role={note ? "status" : "alert"} data-testid={`${prefix}-alert`}>
      <span class="tool-alert-text" data-testid={`${prefix}-alert-text`}>
        {alert.message}
      </span>
      {alert.openComponent && (
        <button type="button" data-testid={`${prefix}-alert-open-component`} onClick={() => openComponent(alert.openComponent!)}>
          Open component
        </button>
      )}
      {alert.removeAnyway && (
        <button
          type="button"
          data-testid={`${prefix}-alert-remove-anyway`}
          onClick={() => {
            const run = alert.removeAnyway!;
            showAlert(props.place, null);
            run();
          }}
        >
          Remove anyway
        </button>
      )}
      <button type="button" class="tool-alert-dismiss" aria-label="Dismiss" data-testid={`${prefix}-alert-dismiss`} onClick={() => showAlert(props.place, null)}>
        <Icon name="x" size={14} />
      </button>
    </div>
  );
}

export function InstanceChildNote(props: { component: string; onOpen: (id: string) => void }) {
  return (
    <div class="tool-instance-note" data-testid="inspector-instance-note">
      <span>{EDIT_THE_COMPONENT}</span>
      <button type="button" data-testid="inspector-open-component" onClick={() => props.onOpen(props.component)}>
        Open component
      </button>
    </div>
  );
}
