import { useContext, useState } from "preact/hooks";
import { removeChanges, setLinkedSides, setSide } from "../../edit-target";
import { Panel, type Raw } from "./context";
import { SafeAreaToggles, SafeInsets } from "./safe-area";
import { ActionButton, allEqual, CheckField, FieldAlert, ResetButton, Section, SelectField, setOf, sidesOf, unsetOf, ValueField } from "./fields";

export function LayoutSection() {
  const { raw, node } = useContext(Panel);
  const ctx = useContext(Panel);
  const layout: Raw | undefined = raw.layout;
  const mode: string = layout?.mode ?? "";
  const resolved = (node.resolved.layout ?? {}) as Raw;
  const sides = sidesOf(layout?.padding);
  const [linkChoice, setLinkChoice] = useState<boolean | null>(null);
  const linked = linkChoice ?? allEqual(sides);
  const setLinked = (next: boolean) => setLinkChoice(next);
  const list: [string, string][] = [
    ["", mode === "" ? "None" : "Remove layout"],
    ["none", "Free (absolute children)"],
    ["row", "Row"],
    ["column", "Column"],
    ["grid", "Grid"],
    ["wrap", "Wrap"],
  ];
  const names = ["top", "right", "bottom", "left"];
  const shorts = ["T", "R", "B", "L"];
  const writeSide = (index: number, value: number | string, verb?: "reset") =>
    linked ? setLinkedSides("layout.padding", value, linkChoice === true) : setSide("layout.padding", index, value, verb);
  return (
    <Section title="Layout" testid="layout">
      <SelectField
        field="layout.mode"
        label="Mode"
        value={mode}
        options={list}
        pick={(value) => (value === "" ? removeChanges("layout") : setOf("layout.mode", value))}
      />
      {mode !== "" && mode !== "none" && (
        <>
          <ValueField
            field="layout.gap"
            label="Gap"
            raw={layout?.gap}
            fallback={typeof resolved.gap === "number" ? resolved.gap : undefined}
            min={0}
            tokenType="dimension"
            set={(value) => setOf("layout.gap", value)}
            unset={unsetOf("layout.gap")}
          />
          <div class="prop-group" role="group" aria-label="Padding" data-testid="prop-layout.padding">
            <div class="prop-group-head">
              <span class="prop-label">Padding</span>
              <div class="props-actions">
                {layout?.padding !== undefined && (
                  <ResetButton label="Reset padding" testid="reset-layout.padding" field="layout.padding" onClick={() => void ctx.commit("layout.padding", unsetOf("layout.padding"))} />
                )}
                <ActionButton
                  label={linked ? "Linked" : "Link sides"}
                  testid="padding-link"
                  pressed={linked}
                  onClick={() => setLinked(!linked)}
                >
                  {linked ? "Linked" : "Link sides"}
                </ActionButton>
              </div>
            </div>
            <div class="prop-grid">
              {names.map((name, index) => (
                <ValueField
                  key={name}
                  compact
                  short={shorts[index]}
                  field={`layout.padding.${index}`}
                  label={`Padding ${name}`}
                  raw={sides[index] === 0 && layout?.padding === undefined ? undefined : sides[index]}
                  fallback={0}
                  min={0}
                  tokenType="dimension"
                  set={(value) => writeSide(index, value)}
                  unset={!linked && layout?.padding !== undefined ? writeSide(index, 0, "reset") : undefined}
                />
              ))}
            </div>
            <FieldAlert field="layout.padding" />
            <SafeInsets />
          </div>
          <SelectField
            field="layout.align"
            label="Align"
            value={layout?.align ?? ""}
            rawSet={layout?.align !== undefined}
            options={[
              ["", "Default"],
              ["start", "Start"],
              ["center", "Center"],
              ["end", "End"],
              ["stretch", "Stretch"],
            ]}
            pick={(value) => (value === "" ? unsetOf("layout.align") : setOf("layout.align", value))}
            unset={unsetOf("layout.align")}
          />
          <SelectField
            field="layout.justify"
            label="Justify"
            value={layout?.justify ?? ""}
            rawSet={layout?.justify !== undefined}
            options={[
              ["", "Default"],
              ["start", "Start"],
              ["center", "Center"],
              ["end", "End"],
              ["space-between", "Space between"],
              ["space-around", "Space around"],
            ]}
            pick={(value) => (value === "" ? unsetOf("layout.justify") : setOf("layout.justify", value))}
            unset={unsetOf("layout.justify")}
          />
        </>
      )}
      {mode === "grid" && (
        <>
          <ValueField
            field="layout.columns"
            label="Columns"
            raw={layout?.columns}
            min={1}
            integer
            set={(value) => setOf("layout.columns", value)}
            unset={unsetOf("layout.columns")}
          />
          <ValueField
            field="layout.rows"
            label="Rows"
            raw={layout?.rows}
            min={1}
            integer
            set={(value) => setOf("layout.rows", value)}
            unset={unsetOf("layout.rows")}
          />
        </>
      )}
      <CheckField
        field="clip"
        label="Clip content"
        checked={raw.clip === true}
        rawSet={raw.clip !== undefined}
        set={(value) => setOf("clip", value)}
        unset={unsetOf("clip")}
      />
      {raw.type === "frame" && <SafeAreaToggles />}
    </Section>
  );
}
