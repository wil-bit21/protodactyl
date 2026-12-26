import { useContext } from "preact/hooks";
import { removeChanges, resetChanges, resetConstraint, setConstraint, setPositionKey } from "../../edit-target";
import { Panel, type Raw } from "./context";
import { ActionButton, CheckField, Section, SelectField, unsetOf, ValueField } from "./fields";

export function PositionSection() {
  const ctx = useContext(Panel);
  const { raw } = ctx;
  const position: Raw | undefined = raw.position;
  const constraints: Raw | undefined = raw.constraints;
  const writeAxis = (axis: "x" | "y", value: number | string) => setPositionKey(axis, value);
  return (
    <Section
      title="Position"
      testid="position"
      actions={
        <>
          {position && (
            <ActionButton label="Remove position" testid="remove-position" onClick={() => void ctx.commit("position.x", removeChanges("position"))} />
          )}
          {constraints && (
            <ActionButton
              label="Remove constraints"
              testid="remove-constraints"
              onClick={() => void ctx.commit("constraints.h", removeChanges("constraints"))}
            />
          )}
        </>
      }
    >
      <ValueField
        field="position.x"
        label="X"
        raw={position?.x}
        fallback={0}
        set={(value) => writeAxis("x", value)}
        unset={position ? resetChanges("position.x") : undefined}
      />
      <ValueField
        field="position.y"
        label="Y"
        raw={position?.y}
        fallback={0}
        set={(value) => writeAxis("y", value)}
        unset={position ? resetChanges("position.y") : undefined}
      />
      <CheckField
        field="position.absolute"
        label="Absolute"
        checked={position?.absolute === true}
        rawSet={position?.absolute !== undefined}
        set={(value) => setPositionKey("absolute", value)}
        unset={unsetOf("position.absolute")}
      />
      <SelectField
        field="constraints.h"
        label="Constraint H"
        value={constraints?.h ?? ""}
        rawSet={constraints !== undefined}
        options={[
          ["", "Default"],
          ["left", "Left"],
          ["right", "Right"],
          ["left-right", "Left and right"],
          ["center", "Center"],
          ["scale", "Scale"],
        ]}
        pick={(value) => (value === "" ? resetConstraint("h") : setConstraint("h", value))}
        unset={resetChanges("constraints.h")}
      />
      <SelectField
        field="constraints.v"
        label="Constraint V"
        value={constraints?.v ?? ""}
        rawSet={constraints !== undefined}
        options={[
          ["", "Default"],
          ["top", "Top"],
          ["bottom", "Bottom"],
          ["top-bottom", "Top and bottom"],
          ["center", "Center"],
          ["scale", "Scale"],
        ]}
        pick={(value) => (value === "" ? resetConstraint("v") : setConstraint("v", value))}
        unset={resetChanges("constraints.v")}
      />
    </Section>
  );
}
