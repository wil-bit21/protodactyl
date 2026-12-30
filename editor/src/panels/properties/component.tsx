import { useContext } from "preact/hooks";
import { swapComponent } from "../../component-swap";
import { view } from "../../ops";
import { project } from "../../store";
import { componentIds } from "../components-model";
import { type ComponentDoc, Panel, type Raw } from "./context";
import { IconField } from "./icon";
import { openComponentBase } from "../layer-menu";
import { ActionButton, ColorField, CheckField, Section, SelectField, setOf, TextField, unsetOf, ValueField } from "./fields";

const componentFile = (id: string) => view().file(`components/${id}.json`) as ComponentDoc | null;

export function SlotSection(props: { isRoot: boolean }) {
  const { raw, target } = useContext(Panel);
  if (target.component) {
    if (props.isRoot) return null;
    return (
      <Section title="Component slot" testid="component-slot">
        <TextField field="slot" label="Slot" raw={raw.slot} set={(value) => setOf("slot", value)} unset={unsetOf("slot")} />
      </Section>
    );
  }
  if (raw.slot === undefined || raw.slot === null) return null;
  return (
    <Section title="Component slot" testid="component-slot">
      <div class="prop-readonly mono" data-testid="readonly-slot">
        {String(raw.slot)}
      </div>
    </Section>
  );
}

export function ComponentSection(props: { component: ComponentDoc | null | undefined }) {
  const { raw, target } = useContext(Panel);
  const variants = props.component?.variants ?? {};
  const propDefs = props.component?.props ?? {};
  const chosen: Raw = raw.variant ?? {};
  const values: Raw = raw.props ?? {};
  const current = String(raw.component ?? "");
  const known = componentIds(project.value?.files).filter((id) => id !== target.component);
  const ids = known.includes(current) ? known : [current, ...known];
  return (
    <Section
      title="Component"
      testid="component"
      actions={
        current && (
          <ActionButton label="Open component" testid="open-component" onClick={() => openComponentBase(current)}>
            Open component
          </ActionButton>
        )
      }
    >
      <SelectField
        field="component"
        label="Component"
        value={current}
        options={ids.map((id) => [id, id] as [string, string])}
        pick={(id) => swapComponent(id, componentFile)}
      />
      {Object.entries(variants).map(([axis, options]) => {
        const list: [string, string][] = [["", "Default"], ...options.map((option) => [JSON.stringify(option), String(option)] as [string, string])];
        const current = axis in chosen ? JSON.stringify(chosen[axis]) : "";
        return (
          <SelectField
            key={axis}
            field={`variant.${axis}`}
            label={axis}
            value={current}
            rawSet={axis in chosen}
            options={list}
            pick={(value) => (value === "" ? unsetOf(`variant.${axis}`) : setOf(`variant.${axis}`, JSON.parse(value)))}
            unset={unsetOf(`variant.${axis}`)}
          />
        );
      })}
      {Object.entries(propDefs).map(([name, def]) => {
        const field = `props.${name}`;
        const value = values[name];
        const set = name in values;
        if (def.type === "boolean") {
          return (
            <CheckField
              key={name}
              field={field}
              label={name}
              checked={set ? value === true : def.default === true}
              rawSet={set}
              set={(next) => setOf(field, next)}
              unset={unsetOf(field)}
            />
          );
        }
        if (def.type === "icon") {
          return (
            <IconField
              key={name}
              field={field}
              label={name}
              raw={set ? value : undefined}
              fallback={typeof def.default === "string" ? def.default : undefined}
            />
          );
        }
        if (def.type === "color") {
          return (
            <ColorField
              key={name}
              field={field}
              label={name}
              raw={set ? value : def.default}
              set={(next) => setOf(field, next)}
              unset={unsetOf(field)}
            />
          );
        }
        if (def.type === "number") {
          return (
            <ValueField
              key={name}
              field={field}
              label={name}
              raw={set ? value : undefined}
              fallback={typeof def.default === "number" ? def.default : undefined}
              set={(next) => setOf(field, typeof next === "number" ? next : Number(next))}
              unset={unsetOf(field)}
            />
          );
        }
        return (
          <TextField
            key={name}
            field={field}
            label={name}
            raw={set ? value : undefined}
            fallback={def.default === null || def.default === undefined ? "" : String(def.default)}
            allowEmpty
            set={(next) => setOf(field, next)}
            unset={unsetOf(field)}
          />
        );
      })}
    </Section>
  );
}
