import { useContext, useEffect, useRef, useState } from "preact/hooks";
import { iconDrawing } from "../../api";
import { type ChangeSpec } from "../../edit-target";
import { Drawing, IconPicker } from "../IconPicker";
import { Panel } from "./context";
import { Section, setOf, TextField, unsetOf } from "./fields";

export function IconField(props: { field: string; label: string; raw: unknown; fallback?: string; set?: (value: string) => ChangeSpec; unset?: ChangeSpec }) {
  const ctx = useContext(Panel);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const current = typeof props.raw === "string" ? props.raw : null;
  const shown = current ?? props.fallback ?? null;
  const [svg, setSvg] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSvg(null);
    if (shown && !shown.includes("/") && !shown.startsWith("{")) {
      iconDrawing(shown).then(
        (found) => live && setSvg(found),
        () => undefined,
      );
    }
    return () => {
      live = false;
    };
  }, [shown]);
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  const set = props.set ?? ((value: string) => setOf(props.field, value));
  return (
    <>
      <TextField
        field={props.field}
        label={props.label}
        raw={props.raw}
        fallback={props.fallback}
        path
        set={set}
        unset={props.unset ?? unsetOf(props.field)}
        extra={
          <button
            ref={button}
            type="button"
            class="icon-button icon-choose"
            aria-label="Choose an icon"
            aria-haspopup="dialog"
            aria-expanded={open}
            title="Choose an icon"
            data-testid={`icon-button-${props.field}`}
            onClick={() => setOpen(!open)}
          >
            {svg ? <Drawing svg={svg} /> : <span aria-hidden="true">{"\u2026"}</span>}
          </button>
        }
      />
      {open && (
        <IconPicker
          current={current}
          onPick={(name) => {
            close();
            if (name !== current) void ctx.commit(props.field, set(name));
          }}
          onClose={close}
        />
      )}
    </>
  );
}

export function IconSection() {
  const { raw } = useContext(Panel);
  return (
    <Section title="Icon" testid="icon">
      <IconField field="src" label="Icon" raw={raw.src} fallback="search" />
    </Section>
  );
}
