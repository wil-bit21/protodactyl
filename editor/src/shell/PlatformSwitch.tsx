import { FORM_LABELS, FORMS, previewedForm, previewForm } from "../panels/platform-model";
import { view } from "../store";
import "./platform.css";

export function PlatformSwitch() {
  const shown = view.value === "component" ? null : previewedForm();
  return (
    <span class="platform-switch" role="group" aria-label="Previewed platform">
      {FORMS.map((form) => (
        <button
          key={form}
          type="button"
          class={shown === form ? "active" : ""}
          aria-pressed={shown === form}
          disabled={shown === null}
          title={`Preview the ${FORM_LABELS[form]} form of this screen`}
          data-testid={`platform-${form}`}
          onClick={() => previewForm(form)}
        >
          {FORM_LABELS[form]}
        </button>
      ))}
    </span>
  );
}
