import { useContext, useRef, useState } from "preact/hooks";
import { BACKGROUND_BLUR_RADIUS, DROP_SHADOW, EFFECT_TYPES, INNER_SHADOW, LAYER_BLUR, LAYER_BLUR_RADIUS, SHADOW_COLOR } from "../../defaults";
import { appendElement, newEffect, removeElement, replaceElement, resetElementKey, setElementKey, spliceElement, type ChangeSpec } from "../../edit-target";
import { TokenPicker } from "../TokenPicker";
import { Panel, type Raw } from "./context";
import { ActionButton, BoundChip, ColorField, FieldAlert, ResetButton, Row, Section, SelectField, unsetOf, ValueField } from "./fields";
import { view } from "../../ops";
import { stateStatus } from "../../state-overrides";

function shadowLayers(value: unknown, inset: boolean): Raw[] {
  const layers = Array.isArray(value) ? value : [value];
  return layers
    .filter((layer): layer is Raw => typeof layer === "object" && layer !== null)
    .map((layer) => ({
      type: layer.inset === true || inset ? INNER_SHADOW : DROP_SHADOW,
      x: layer.offsetX ?? 0,
      y: layer.offsetY ?? 0,
      blur: layer.blur ?? 0,
      spread: layer.spread ?? 0,
      color: layer.color ?? SHADOW_COLOR,
    }));
}

function EffectItem(props: { index: number; entry: unknown }) {
  const ctx = useContext(Panel);
  const { index, entry } = props;
  const base = `effects.${index}`;
  const write = (changes: ChangeSpec) => void ctx.commit(base, changes);
  const remove = () => write(removeElement("effects", index));
  const setKey = (key: string, value: unknown) => setElementKey("effects", index, key, value);
  const label = `Effect ${index + 1}`;
  if (typeof entry === "string") {
    return (
      <div class="prop-item" data-testid="effect-item" role="group" aria-label={label}>
        <Row
          label={`${label} token`}
          field={base}
          token={{
            type: "shadow",
            current: entry,
            onBind: (reference) => write(replaceElement("effects", index, null, () => reference)),
            onDetach: (value) => {
              const layers = shadowLayers(value, false);
              if (layers.length) write(spliceElement("effects", index, layers));
            },
          }}
        >
          <BoundChip reference={entry} type="shadow" />
        </Row>
        <ActionButton label={`Remove ${label.toLowerCase()}`} testid={`remove-effect-${index}`} onClick={remove} />
      </div>
    );
  }
  const effect = entry as Raw;
  const shadow = effect.type === DROP_SHADOW || effect.type === INNER_SHADOW;
  return (
    <div class="prop-item" data-testid="effect-item" role="group" aria-label={label}>
      <SelectField
        field={`${base}.type`}
        label={`${label} type`}
        value={String(effect.type)}
        options={EFFECT_TYPES}
        pick={(type) => replaceElement("effects", index, "type", (current) => newEffect(type, current))}
      />
      {shadow ? (
        <>
          <div class="prop-grid">
            {(
              [
                ["x", "X", "X"],
                ["y", "Y", "Y"],
                ["blur", "Blur", "B"],
                ["spread", "Spread", "S"],
              ] as const
            ).map(([key, name, short]) => (
              <ValueField
                key={key}
                compact
                short={short}
                field={`${base}.${key}`}
                label={`${label} ${name.toLowerCase()}`}
                raw={effect[key]}
                min={key === "blur" ? 0 : undefined}
                set={(value) => setKey(key, value)}
                unset={resetElementKey("effects", index, key)}
              />
            ))}
          </div>
          <ColorField
            field={`${base}.color`}
            label={`${label} color`}
            raw={effect.color}
            set={(value) => setKey("color", value)}
            unset={resetElementKey("effects", index, "color")}
          />
        </>
      ) : (
        <ValueField
          field={`${base}.radius`}
          label={`${label} radius`}
          raw={effect.radius}
          min={0}
          set={(value) => setKey("radius", value)}
          unset={resetElementKey("effects", index, "radius", effect.type === LAYER_BLUR ? LAYER_BLUR_RADIUS : BACKGROUND_BLUR_RADIUS)}
        />
      )}
      <ActionButton label={`Remove ${label.toLowerCase()}`} testid={`remove-effect-${index}`} onClick={remove} />
      <FieldAlert field={base} />
    </div>
  );
}

function WholeReset() {
  const ctx = useContext(Panel);
  if (!stateStatus(view(), ctx.target, "effects")?.resettable) return null;
  return <ResetButton label="Reset effects" testid="reset-effects" field="effects" onClick={() => void ctx.commit("effects", unsetOf("effects"))} />;
}

export function EffectsSection() {
  const ctx = useContext(Panel);
  const effects: unknown[] = Array.isArray(ctx.raw.effects) ? ctx.raw.effects : [];
  const add = (entry: unknown) => void ctx.commit("effects", appendElement("effects", entry));
  return (
    <Section title="Effects" testid="effects" actions={<WholeReset />}>
      {effects.map((entry, index) => (
        <EffectItem key={index} index={index} entry={entry} />
      ))}
      {effects.length === 0 && <div class="prop-empty">No effects</div>}
      <FieldAlert field="effects" />
      <div class="prop-add">
        <span class="select">
          <select
            aria-label="Add effect"
            data-testid="add-effect"
            value=""
            onChange={(event) => {
              const type = event.currentTarget.value;
              event.currentTarget.value = "";
              if (type) add(newEffect(type));
            }}
          >
            <option value="">Add effect</option>
            {EFFECT_TYPES.map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </span>
        <AddShadowToken onBind={(reference) => add(reference)} />
      </div>
    </Section>
  );
}

function AddShadowToken(props: { onBind: (reference: string) => void }) {
  const ctx = useContext(Panel);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  return (
    <>
      <button
        ref={button}
        type="button"
        class="text-button"
        aria-haspopup="dialog"
        aria-expanded={open}
        data-testid="add-shadow-token"
        onClick={() => setOpen(!open)}
      >
        Shadow token
      </button>
      {open && (
        <TokenPicker
          type="shadow"
          label="a new effect"
          tokens={ctx.tokens}
          mode={ctx.mode}
          current={null}
          onBind={(reference) => {
            close();
            props.onBind(reference);
          }}
          onClose={close}
        />
      )}
    </>
  );
}
