import { useContext, useId, useState } from "preact/hooks";
import { FORM_LABELS, FORMS, type Form, platformEntries, type PlatformEntry, platformValueText, readPlatformValue, setPlatformValue, unsetPlatformValue } from "../platform-model";
import { Panel } from "./context";
import { FieldAlert, SelectField, setOf, TextField, unsetOf } from "./fields";
import "../../shell/platform.css";

const EXISTS: [string, string][] = [["", "iOS and Android"], ...FORMS.map((form) => [form, `Only ${FORM_LABELS[form]}`] as [string, string])];

const NEW_VALUE = "platformSet";

function Entry(props: { entry: PlatformEntry }) {
  const ctx = useContext(Panel);
  const { form, path, value } = props.entry;
  const label = `change ${FORM_LABELS[form]} ${path} of ${ctx.target.node}`;
  const labelled = { ...ctx, commit: (field: string, changes: Parameters<typeof ctx.commit>[1]) => ctx.commit(field, changes, label) };
  return (
    <Panel.Provider value={labelled}>
      <TextField
        field={`platformSet.${form}.${path}`}
        label={path}
        raw={platformValueText(value)}
        path
        validate={(text) => (text.trim() === "" ? 'Enter a value, or "" for an empty text' : null)}
        set={(text) => setPlatformValue(form, path, readPlatformValue(text), Boolean(ctx.target.component))}
        unset={unsetPlatformValue(form, path)}
        allowEmpty
      />
    </Panel.Provider>
  );
}

function AddValue() {
  const ctx = useContext(Panel);
  const [form, setForm] = useState<Form>("android");
  const [path, setPath] = useState("");
  const [value, setValue] = useState("");
  const id = useId();
  const add = async () => {
    const wanted = path.trim();
    if (!wanted || value.trim() === "") {
      ctx.setError(NEW_VALUE, { message: "Enter a property such as size.h and its value", hint: null, path: null });
      return;
    }
    const change = setPlatformValue(form, wanted, readPlatformValue(value.trim()), Boolean(ctx.target.component), true);
    if (!(await ctx.commit(NEW_VALUE, change, `change ${FORM_LABELS[form]} ${wanted} of ${ctx.target.node}`))) return;
    setPath("");
    setValue("");
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    void add();
  };
  return (
    <div class="platform-add" role="group" aria-labelledby={`${id}-title`}>
      <h4 id={`${id}-title`} class="platform-form">
        Use another value on one platform
      </h4>
      <span class="select">
        <select aria-label="Platform" data-testid="platform-add-form" value={form} onChange={(event) => setForm(event.currentTarget.value as Form)}>
          {FORMS.map((entry) => (
            <option key={entry} value={entry}>
              {FORM_LABELS[entry]}
            </option>
          ))}
        </select>
      </span>
      <input class="mono" type="text" aria-label="Property" placeholder="size.h" spellcheck={false} autocomplete="off" data-testid="platform-add-path" value={path} onInput={(event) => setPath(event.currentTarget.value)} onKeyDown={onKeyDown} />
      <input class="mono" type="text" aria-label="Value" placeholder="64" spellcheck={false} autocomplete="off" data-testid="platform-add-value" value={value} onInput={(event) => setValue(event.currentTarget.value)} onKeyDown={onKeyDown} />
      <button type="button" data-testid="platform-add" onClick={() => void add()}>
        Add
      </button>
      <FieldAlert field={NEW_VALUE} />
    </div>
  );
}

export function PlatformFields(props: { isRoot: boolean }) {
  const { raw, target } = useContext(Panel);
  const entries = platformEntries(raw.platformSet);
  const fixed = target.state !== null;
  const only = raw.platform === "ios" || raw.platform === "android" ? (raw.platform as Form) : null;
  if (fixed && !entries.length && !only) return null;
  return (
    <div class="platform-fields" role="group" aria-label="Platform" data-testid="props-platform">
      {!props.isRoot && !fixed && (
        <SelectField field="platform" label="Exists on" value={only ?? ""} rawSet={only !== null} options={EXISTS} pick={(value) => (value ? setOf("platform", value) : unsetOf("platform"))} unset={unsetOf("platform")} />
      )}
      {fixed && only && <div class="prop-readonly">{`Only ${FORM_LABELS[only]}`}</div>}
      {entries.length > 0 && (
        <div data-testid="properties-platform-set">
          {FORMS.map((form) => {
            const own = entries.filter((entry) => entry.form === form);
            if (!own.length) return null;
            return (
              <div key={form} role="group" aria-label={`On ${FORM_LABELS[form]}`}>
                <h4 class="platform-form">{`On ${FORM_LABELS[form]}, instead of the values in the other sections`}</h4>
                {own.map((entry) =>
                  fixed ? (
                    <div class="prop-readonly prop-wrap mono" key={entry.path}>
                      {`${entry.path} ${platformValueText(entry.value)}`}
                    </div>
                  ) : (
                    <Entry key={entry.path} entry={entry} />
                  ),
                )}
              </div>
            );
          })}
        </div>
      )}
      {fixed ? <div class="platform-note">{"A state cannot change these: edit these with node set platformSet.<form>.<path>, or in the screen file"}</div> : <AddValue />}
    </div>
  );
}
