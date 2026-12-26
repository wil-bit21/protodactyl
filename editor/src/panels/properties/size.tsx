import { useContext } from "preact/hooks";
import { Panel, type Raw } from "./context";
import { isReference, Section, SelectField, setOf, unsetOf, ValueField } from "./fields";

function SizeMode(props: { axis: "w" | "h" }) {
  const { raw, node } = useContext(Panel);
  const key = `size.${props.axis}`;
  const value = raw.size?.[props.axis];
  const kind = value === undefined ? "" : value === "hug" || value === "fill" ? value : "fixed";
  const box = props.axis === "w" ? node.box[2] : node.box[3];
  return (
    <SelectField
      lead
      field={key}
      label={props.axis === "w" ? "Width" : "Height"}
      sizeLabel={props.axis === "w" ? "Width mode" : "Height mode"}
      value={kind}
      options={[
        ["", "Default"],
        ["fixed", "Fixed"],
        ["hug", "Hug"],
        ["fill", "Fill"],
      ]}
      pick={(next) => {
        if (next === "") return unsetOf(key);
        if (next === "fixed") return setOf(key, Math.round(box));
        return setOf(key, next);
      }}
    />
  );
}

export function SizeSection() {
  const { raw, node } = useContext(Panel);
  const size: Raw | undefined = raw.size;
  const axes: ("w" | "h")[] = ["w", "h"];
  const limits: [string, string][] = [
    ["minW", "Min width"],
    ["maxW", "Max width"],
    ["minH", "Min height"],
    ["maxH", "Max height"],
  ];
  return (
    <Section title="Size" testid="size">
      {axes.map((axis) => {
        const value = size?.[axis];
        const fixed = typeof value === "number" || isReference(value);
        const resolved = axis === "w" ? node.box[2] : node.box[3];
        return (
          <ValueField
            key={axis}
            field={`size.${axis}`}
            label={axis === "w" ? "Width" : "Height"}
            raw={fixed ? value : undefined}
            fallback={Math.round(resolved * 100) / 100}
            min={0}
            tokenType="dimension"
            lead={<SizeMode axis={axis} />}
            disabled={value === "hug" || value === "fill"}
            set={(next) => setOf(`size.${axis}`, next)}
            unset={size?.[axis] !== undefined ? unsetOf(`size.${axis}`) : undefined}
          />
        );
      })}
      {limits.map(([key, label]) => (
        <ValueField
          key={key}
          field={`size.${key}`}
          label={label}
          raw={size?.[key]}
          min={0}
          tokenType="dimension"
          set={(value) => setOf(`size.${key}`, value)}
          unset={unsetOf(`size.${key}`)}
        />
      ))}
    </Section>
  );
}
