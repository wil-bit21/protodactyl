import { useContext } from "preact/hooks";
import { addStroke, removeChanges, resetChanges } from "../../edit-target";
import { Panel, type Raw } from "./context";
import { ActionButton, ColorField, FieldAlert, Section, SelectField, setOf, TextField, unsetOf, ValueField } from "./fields";

function dashOf(text: string): number[] {
  return text.split(/[\s,]+/).filter(Boolean).map(Number);
}

function checkDash(text: string): string | null {
  const parts = text.split(/[\s,]+/).filter(Boolean);
  const valid = parts.length > 0 && parts.every((part) => /^(\d+\.?\d*|\.\d+)$/.test(part) && Number(part) > 0);
  return valid ? null : "Enter positive numbers separated by spaces, such as 4 2, or leave it empty for a solid line";
}

export function StrokeSection() {
  const ctx = useContext(Panel);
  const stroke: Raw | undefined = ctx.raw.stroke;
  const dash = Array.isArray(stroke?.dash) ? stroke.dash.join(" ") : "";
  return (
    <Section
      title="Stroke"
      testid="stroke"
      actions={
        stroke ? (
          <ActionButton label="Remove stroke" testid="remove-stroke" onClick={() => void ctx.commit("stroke.color", removeChanges("stroke"))}>
            Remove
          </ActionButton>
        ) : undefined
      }
    >
      {stroke ? (
        <>
          <ColorField
            field="stroke.color"
            label="Color"
            raw={stroke.color}
            set={(value) => setOf("stroke.color", value)}
            unset={resetChanges("stroke.color")}
          />
          <ValueField
            field="stroke.width"
            label="Width"
            raw={stroke.width}
            min={0}
            tokenType="dimension"
            set={(value) => setOf("stroke.width", value)}
            unset={resetChanges("stroke.width")}
          />
          <SelectField
            field="stroke.align"
            label="Align"
            value={stroke.align ?? "inside"}
            rawSet={stroke.align !== undefined}
            unset={unsetOf("stroke.align")}
            options={[
              ["inside", "Inside"],
              ["center", "Center"],
              ["outside", "Outside"],
            ]}
            pick={(value) => setOf("stroke.align", value)}
          />
          <TextField
            field="stroke.dash"
            label="Dash"
            raw={dash === "" ? undefined : dash}
            fallback="solid, or 4 2"
            validate={checkDash}
            set={(value) => setOf("stroke.dash", dashOf(value))}
            unset={unsetOf("stroke.dash")}
          />
        </>
      ) : (
        <>
          <ActionButton label="Add stroke" testid="add-stroke" onClick={() => void ctx.commit("stroke.color", addStroke())} />
          <FieldAlert field="stroke.color" />
        </>
      )}
    </Section>
  );
}
