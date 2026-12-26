import { useContext, useState } from "preact/hooks";
import { setLinkedSides, setSide } from "../../edit-target";
import { Panel } from "./context";
import { ActionButton, allEqual, FieldAlert, ResetButton, Section, sidesOf, unsetOf, ValueField } from "./fields";

export function RadiusSection() {
  const ctx = useContext(Panel);
  const { raw } = ctx;
  const radius = raw.radius;
  const sides = sidesOf(radius);
  const [cornerChoice, setCornerChoice] = useState<boolean | null>(null);
  const corners = cornerChoice ?? (Array.isArray(radius) && !allEqual(sides));
  const setCorners = (next: boolean) => setCornerChoice(next);
  const names = ["top left", "top right", "bottom right", "bottom left"];
  const shorts = ["TL", "TR", "BR", "BL"];
  const writeCorner = (index: number, value: number | string, verb?: "reset") => setSide("radius", index, value, verb);
  return (
    <Section
      title="Radius"
      testid="radius"
      actions={
        <>
          {corners && radius !== undefined && (
            <ResetButton label="Reset radius" testid="reset-radius" field="radius" onClick={() => void ctx.commit("radius", unsetOf("radius"))} />
          )}
          <ActionButton label="Per corner" testid="radius-corners" pressed={corners} onClick={() => setCorners(!corners)}>
            Per corner
          </ActionButton>
        </>
      }
    >
      {corners ? (
        <>
        <div class="prop-grid" role="group" aria-label="Corner radius">
          {names.map((name, index) => (
            <ValueField
              key={name}
              compact
              short={shorts[index]}
              field={`radius.${index}`}
              label={`Radius ${name}`}
              raw={radius === undefined ? undefined : sides[index]}
              fallback={0}
              min={0}
              tokenType="dimension"
              set={(value) => writeCorner(index, value)}
              unset={radius !== undefined ? writeCorner(index, 0, "reset") : undefined}
            />
          ))}
        </div>
        <FieldAlert field="radius" />
        </>
      ) : (
        <ValueField
          field="radius"
          label="Radius"
          raw={Array.isArray(radius) ? (allEqual(sides) ? sides[0] : undefined) : radius}
          isSet={radius !== undefined}
          placeholder={Array.isArray(radius) && !allEqual(sides) ? "Mixed" : undefined}
          fallback={0}
          min={0}
          tokenType="dimension"
          set={(value) => setLinkedSides("radius", value, cornerChoice !== null)}
          unset={unsetOf("radius")}
        />
      )}
    </Section>
  );
}
