import { useContext } from "preact/hooks";
import { removeChanges, resetChanges, setScrollAxis } from "../../edit-target";
import { Panel, type Raw } from "./context";
import { SCROLL_AXES } from "./choices";
import { Section, SelectField, setOf, ValueField } from "./fields";

function shownNumber(value: number): string {
  return String(Math.round(value * 100) / 100);
}

export function ScrollSection() {
  const { raw, node } = useContext(Panel);
  const scroll: Raw | undefined = raw.scroll;
  const axis = typeof scroll?.axis === "string" ? scroll.axis : "";
  const layout = node.scroll;
  const offsets: ["x" | "y", string, number | undefined][] = [
    ["x", "X offset", layout?.requestedX],
    ["y", "Y offset", layout?.requestedY],
  ];
  return (
    <Section title="Scroll" testid="scroll">
      <SelectField
        field="scroll.axis"
        label="Axis"
        value={axis}
        options={[["", "No scroll"], ...SCROLL_AXES]}
        pick={(value) => {
          if (value === "") return removeChanges("scroll");
          return setScrollAxis(value);
        }}
      />
      {scroll &&
        offsets
          .filter(([key]) => axis === "both" || axis === key)
          .map(([key, label, requested]) => (
            <div key={key}>
              <ValueField
                field={`scroll.${key}`}
                label={label}
                raw={scroll[key]}
                fallback={0}
                min={0}
                set={(value) => setOf(`scroll.${key}`, value)}
                unset={resetChanges(`scroll.${key}`)}
              />
              {requested !== undefined && layout && (
                <div class="prop-muted prop-note" data-testid={`scroll-note-${key}`}>
                  requested {shownNumber(requested)}, shown {shownNumber(layout[key] ?? 0)}
                </div>
              )}
            </div>
          ))}
    </Section>
  );
}
