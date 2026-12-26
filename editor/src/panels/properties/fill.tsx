import { useContext } from "preact/hooks";
import { FILL_ANGLE, FILL_KINDS, WHITE } from "../../defaults";
import { appendElement, changeFillKind, removeElement, resetChanges, setElementKey, setPaintKey, setSolidColor, unsetPaintKey } from "../../edit-target";
import { PLACEHOLDER_STYLES } from "./choices";
import { Panel, type Raw } from "./context";
import { ActionButton, ColorField, FieldAlert, Section, SelectField, setOf, TextField, unsetOf, ValueField } from "./fields";
import { FitField, seedProblem, SourceEditor } from "./source";

function StopList(props: { stops: Raw[] }) {
  const ctx = useContext(Panel);
  const { stops } = props;
  return (
    <div class="prop-list" role="group" aria-label="Color stops">
      {stops.map((stop, index) => (
        <div class="prop-item" key={index} data-testid="color-stop">
          <ValueField
            field={`fill.stops.${index}.at`}
            label={`Stop ${index + 1} position`}
            raw={stop.at}
            min={0}
            max={1}
            step={0.1}
            bigStep={0.25}
            set={(value) => setElementKey("fill.stops", index, "at", value)}
          />
          <ColorField
            field={`fill.stops.${index}.color`}
            label={`Stop ${index + 1} color`}
            raw={stop.color}
            set={(value) => setElementKey("fill.stops", index, "color", value)}
          />
          {stops.length > 2 && (
            <ActionButton
              label={`Remove stop ${index + 1}`}
              testid={`remove-stop-${index}`}
              onClick={() => void ctx.commit(`fill.stops.${index}.at`, removeElement("fill.stops", index))}
            />
          )}
        </div>
      ))}
      <ActionButton
        label="Add stop"
        testid="add-stop"
        onClick={() => void ctx.commit("fill.stops", appendElement("fill.stops", { at: 1, color: WHITE }))}
      />
      <FieldAlert field="fill.stops" />
    </div>
  );
}

function PlaceholderFields(props: { fill: Raw }) {
  const { fill } = props;
  return (
    <>
      <TextField
        field="fill.seed"
        label="Seed"
        raw={fill.seed}
        fallback="smash-burger"
        path
        validate={seedProblem}
        set={(value) => setPaintKey("placeholder", "seed", value)}
      />
      <TextField
        field="fill.label"
        label="Label"
        raw={fill.label}
        set={(value) => setPaintKey("placeholder", "label", value)}
        unset={unsetPaintKey("placeholder", "label")}
      />
      <SelectField
        field="fill.style"
        label="Style"
        value={typeof fill.style === "string" ? fill.style : "photo"}
        rawSet={fill.style !== undefined}
        options={PLACEHOLDER_STYLES}
        pick={(value) => setPaintKey("placeholder", "style", value)}
        unset={unsetPaintKey("placeholder", "style")}
      />
    </>
  );
}

export function FillSection() {
  const { raw } = useContext(Panel);
  const fill = raw.fill;
  const kind: string = fill === undefined ? "none" : typeof fill === "string" ? "solid" : String(fill.type);
  const editable = FILL_KINDS.some(([value]) => value === kind);
  const stopsOf = (): Raw[] => (fill && Array.isArray(fill.stops) ? fill.stops : []);
  const note = fill && typeof fill === "object" ? String(fill.type ?? "") : "";
  return (
    <Section title="Fill" testid="fill">
      {editable ? (
        <>
          <SelectField
            field="fill.kind"
            label="Type"
            value={kind}
            options={FILL_KINDS}
            pick={changeFillKind}
          />
          {kind === "solid" && (
            <ColorField field="fill" label="Color" raw={fill} set={setSolidColor} unset={unsetOf("fill")} />
          )}
          {kind === "linear" && (
            <ValueField
              field="fill.angle"
              label="Angle"
              raw={fill.angle}
              fallback={FILL_ANGLE}
              min={0}
              max={360}
              set={(value) => setOf("fill.angle", value)}
              unset={resetChanges("fill.angle")}
              suffix={"\u00b0"}
            />
          )}
          {(kind === "linear" || kind === "radial") && <StopList stops={stopsOf()} />}
          {kind === "placeholder" && <PlaceholderFields fill={fill} />}
          {kind === "image" && (
            <>
              <SourceEditor field="fill.src" src={fill.src} />
              <FitField field="fill.fit" raw={fill.fit} />
            </>
          )}
        </>
      ) : (
        <div class="prop-readonly mono" data-testid="inspector-fill">
          {note}
        </div>
      )}
    </Section>
  );
}
