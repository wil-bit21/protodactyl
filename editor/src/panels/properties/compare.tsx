import { useContext } from "preact/hooks";
import { clearCompare, removeChanges } from "../../edit-target";
import { project } from "../../store";
import { Panel, type Raw } from "./context";
import { COMPARE_TOLERANCES } from "./choices";
import { ActionButton, CheckField, Row, Section, setOf, ValueField } from "./fields";

function writeKey(key: string, value: unknown) {
  return setOf(`compare.${key}`, value);
}

export function CompareSection() {
  const ctx = useContext(Panel);
  const live = ctx.live();
  const compare: Raw | undefined = live.compare;
  const defaults = ((project.value?.manifest as Raw | undefined)?.tolerances ?? {}) as Raw;
  const imported = live.imported;
  return (
    <Section title="Compare" testid="compare">
      <CheckField
        wide
        field="compare.ignore"
        label="Ignore when comparing a build"
        checked={compare?.ignore === true}
        rawSet={compare?.ignore !== undefined}
        set={(value) => (value ? writeKey("ignore", true) : clearCompare("ignore"))}
        unset={clearCompare("ignore")}
      />
      {COMPARE_TOLERANCES.map(([key, label]) => (
        <ValueField
          key={key}
          field={`compare.${key}`}
          label={label}
          raw={compare?.[key]}
          fallback={typeof defaults[key] === "number" ? defaults[key] : undefined}
          min={0}
          set={(value) => writeKey(key, value)}
          unset={clearCompare(key)}
        />
      ))}
      {imported !== undefined && (
        <>
          <div class="prop-readonly prop-wrap" data-testid="imported-note">
            Imported from sampled values. Check this node against the running app, then mark it as reviewed to remove the imported mark.
          </div>
          <Row label="Imported" field="imported">
            <ActionButton
              label="Mark as reviewed"
              testid="mark-reviewed"
              onClick={() => void ctx.commit("imported", removeChanges("imported"), `mark ${ctx.target.node} as reviewed`)}
            />
          </Row>
        </>
      )}
    </Section>
  );
}
