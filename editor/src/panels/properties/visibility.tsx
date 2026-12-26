import { useContext } from "preact/hooks";
import { Panel } from "./context";
import { CheckField, Section, setOf, unsetOf, ValueField } from "./fields";
import { PlatformFields } from "./platform";

export function VisibilitySection(props: { isRoot: boolean }) {
  const { raw } = useContext(Panel);
  return (
    <Section title="Visibility" testid="visibility">
      <CheckField
        field="visible"
        label="Visible"
        checked={raw.visible !== false}
        rawSet={raw.visible !== undefined}
        set={(value) => setOf("visible", value)}
        unset={unsetOf("visible")}
      />
      <ValueField
        field="opacity"
        label="Opacity"
        raw={raw.opacity}
        fallback={1}
        min={0}
        max={1}
        step={0.1}
        bigStep={0.25}
        set={(value) => setOf("opacity", value)}
        unset={unsetOf("opacity")}
      />
      <PlatformFields isRoot={props.isRoot} />
    </Section>
  );
}
