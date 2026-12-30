import { useEffect, useRef, useState } from "preact/hooks";
import { redo, undo } from "../history";
import { Icon } from "../icons";
import { send, sendPlan } from "../ops";
import {
  behaviourOf,
  commandLine,
  COMMAND_NOTES,
  fieldsFor,
  prepare,
  REFUSAL_FIELDS,
  TERMINAL_WRITES,
  type CliCommand,
  type FormField,
  type FormValues,
  type Run,
} from "./commands";

export type Outcome = { ok: true } | { ok: false; message: string; hint: string | null; busy: boolean; details: unknown; code?: string | null };

export const BUSY_MESSAGE = "The project is busy writing another change. Try again in a moment.";

function isBusy(details: unknown): boolean {
  return typeof details === "object" && details !== null && (details as { reason?: unknown }).reason === "write_locked";
}

export async function execute(run: Run): Promise<Outcome> {
  try {
    return await perform(run);
  } catch (error) {
    return { ok: false, message: error instanceof Error ? error.message : String(error), hint: null, busy: false, details: null };
  }
}

async function perform(run: Run): Promise<Outcome> {
  if (run.kind === "history") {
    for (let step = 0; step < run.steps; step += 1) {
      const result = await (run.way === "undo" ? undo() : redo());
      if (!result.ok) {
        return { ok: false, message: result.message, hint: result.hint ?? null, busy: result.reason === "busy", details: null };
      }
    }
    return { ok: true };
  }
  const result = run.kind === "send" ? await send(run.batch, run.label) : await sendPlan(run.plan);
  if (result.ok) return { ok: true };
  if (result.conflict) return { ok: false, message: result.message, hint: result.hint ?? null, busy: false, details: null };
  const busy = isBusy(result.details);
  return { ok: false, message: busy ? BUSY_MESSAGE : result.message, hint: busy ? null : result.hint, busy, details: result.details, code: result.code };
}

const SUBJECT_KEYS = ["node", "component", "token", "path", "state", "id", "screen"];

function wholeValues(value: string): string[] {
  const text = value.trim();
  const at = text.lastIndexOf("/");
  return at === -1 ? [text] : [text, text.slice(at + 1)];
}

export function fieldFor(
  error: { message: string; hint: string | null; details: unknown; code?: string | null },
  fields: FormField[],
  values: FormValues,
  command = "",
): string | null {
  const byCode = error.code ? REFUSAL_FIELDS[command]?.[error.code] : undefined;
  if (byCode && fields.some((field) => field.name === byCode)) return byCode;
  const details = error.details as Record<string, unknown> | null;
  if (typeof details !== "object" || details === null) return null;
  for (const named of [details.field, details.arg, details.argument]) {
    if (typeof named === "string" && fields.some((field) => field.name === named)) return named;
  }
  const key = SUBJECT_KEYS.find((candidate) => typeof details[candidate] === "string");
  if (!key) return null;
  const subject = details[key] as string;
  const matching = fields.filter((field) => {
    const value = values[field.name];
    return typeof value === "string" && field.input !== "textarea" && value.trim() !== "" && wholeValues(value).includes(subject);
  });
  return matching.length === 1 ? matching[0].name : null;
}

function initial(fields: FormField[]): FormValues {
  return Object.fromEntries(fields.map((field) => [field.name, field.input === "checkbox" ? false : ""]));
}

interface Shown {
  message: string;
  hint: string | null;
  field: string | null;
}

export function CommandForm(props: { command: CliCommand; onDone: () => void; onBack: () => void }) {
  const { command } = props;
  const fields = fieldsFor(command);
  const terminal = behaviourOf(command) === "terminal";
  const [values, setValues] = useState<FormValues>(() => initial(fields));
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [shown, setShown] = useState<Shown | null>(null);
  const [busy, setBusy] = useState(false);
  const sending = useRef(false);
  const [copied, setCopied] = useState(false);
  const root = useRef<HTMLFormElement>(null);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    root.current?.querySelector<HTMLElement>("input, select, textarea")?.focus();
    return () => {
      alive.current = false;
    };
  }, []);

  const set = (name: string, value: string | boolean) => {
    setValues((current) => ({ ...current, [name]: value }));
    setErrors((current) => {
      if (!(name in current)) return current;
      const { [name]: _gone, ...rest } = current;
      return rest;
    });
    setShown(null);
    setCopied(false);
  };

  useEffect(() => {
    if (!shown) return;
    const target = shown.field ? `[data-testid="palette-field-${shown.field}"]` : "input, select, textarea";
    root.current?.querySelector<HTMLElement>(target)?.focus();
  }, [shown]);

  const submit = async () => {
    if (terminal || sending.current) return;
    const prepared = prepare(command, values);
    if (!prepared.ok) {
      setErrors(prepared.errors);
      setShown(null);
      const first = fields.find((field) => field.name in prepared.errors);
      if (first) root.current?.querySelector<HTMLElement>(`[data-testid="palette-field-${first.name}"]`)?.focus();
      return;
    }
    setErrors({});
    setShown(null);
    sending.current = true;
    setBusy(true);
    const outcome = await execute(prepared.run);
    sending.current = false;
    if (outcome.ok) {
      props.onDone();
      return;
    }
    if (!alive.current) return;
    setBusy(false);
    setShown({ message: outcome.message, hint: outcome.hint, field: outcome.busy ? null : fieldFor(outcome, fields, values, command.name) });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter" || event.isComposing) return;
    const target = event.target as HTMLElement;
    if (target.tagName === "BUTTON") return;
    if (target.tagName === "TEXTAREA" && !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    void submit();
  };

  const line = commandLine(command, values);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(line);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  const note = COMMAND_NOTES[command.name];
  const reason = TERMINAL_WRITES[command.name];

  return (
    <form
      class="palette-form"
      data-testid="palette-form"
      ref={root}
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
      onKeyDown={onKeyDown}
    >
      <div class="palette-form-head">
        <button type="button" class="palette-back" data-testid="palette-back" aria-label="Back to the list" onClick={props.onBack}>
          <Icon name="arrow-left" size={14} />
        </button>
        <span class="palette-form-name">{command.name}</span>
        <span class="palette-form-about">{command.about}</span>
      </div>
      {terminal && (
        <p class="palette-note" data-testid="palette-note">
          {reason ? `This runs in a terminal because ${reason}.` : "This runs outside the editor."} Fill what you need, then copy the command line.
        </p>
      )}
      <div class="palette-fields">
        {fields.map((field) => (
          <FieldRow
            key={field.name}
            field={field}
            value={values[field.name]}
            error={errors[field.name] ?? (shown?.field === field.name ? shown : null)}
            onChange={(value) => set(field.name, value)}
          />
        ))}
      </div>
      {errors._ && (
        <div class="palette-error" role="alert" data-testid="palette-error">
          {errors._}
        </div>
      )}
      {shown && shown.field === null && (
        <div class="palette-error" role="alert" data-testid="palette-error">
          <span>{shown.message}</span>
          {shown.hint && <span class="palette-hint"> {shown.hint}</span>}
        </div>
      )}
      {note && <p class="palette-note">{note}</p>}
      {terminal ? (
        <div class="palette-line">
          <code data-testid="palette-command-line">{line}</code>
          <button type="button" data-testid="palette-copy" onClick={() => void copy()}>
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
      ) : (
        <div class="palette-actions">
          <button type="submit" class="primary" data-testid="palette-submit" aria-busy={busy}>
            {busy ? "Applying" : "Apply"}
          </button>
          <span class="palette-keys">Enter applies; in a text area, Ctrl+Enter</span>
        </div>
      )}
    </form>
  );
}

type FieldError = string | Shown | null;

function FieldRow(props: { field: FormField; value: string | boolean; error: FieldError; onChange: (value: string | boolean) => void }) {
  const { field, value, error } = props;
  const id = `palette-field-${field.name}`;
  const message = typeof error === "string" ? error : (error?.message ?? null);
  const hint = typeof error === "string" ? null : (error?.hint ?? null);
  const common = { id, "data-testid": id, "aria-invalid": message ? true : undefined, "aria-describedby": `${id}-help` };
  return (
    <div class={field.input === "checkbox" ? "palette-field check" : "palette-field"}>
      {field.input === "checkbox" ? (
        <label class="palette-check" for={id}>
          <input
            {...common}
            type="checkbox"
            checked={value === true}
            onChange={(event) => props.onChange((event.currentTarget as HTMLInputElement).checked)}
          />
          <span>{field.label}</span>
        </label>
      ) : (
        <label class="palette-label" for={id}>
          {field.label}
          {field.required && <span class="palette-required"> *</span>}
        </label>
      )}
      {field.input === "text" && (
        <input
          {...common}
          type="text"
          spellcheck={false}
          autocomplete="off"
          placeholder={field.placeholder}
          value={typeof value === "string" ? value : ""}
          onInput={(event) => props.onChange((event.currentTarget as HTMLInputElement).value)}
        />
      )}
      {field.input === "textarea" && (
        <textarea
          {...common}
          rows={4}
          spellcheck={false}
          placeholder={field.placeholder}
          value={typeof value === "string" ? value : ""}
          onInput={(event) => props.onChange((event.currentTarget as HTMLTextAreaElement).value)}
        />
      )}
      {field.input === "select" && (
        <span class="select"><select {...common} value={typeof value === "string" ? value : ""} onChange={(event) => props.onChange((event.currentTarget as HTMLSelectElement).value)}>
          <option value="">{field.required ? "Choose" : "None"}</option>
          {field.values?.map((entry) => (
            <option key={entry} value={entry}>
              {entry}
            </option>
          ))}
        </select></span>
      )}
      <span class="palette-help" id={`${id}-help`}>
        {field.help}
      </span>
      {message && (
        <span class="palette-error" role="alert" data-testid={`palette-error-${field.name}`}>
          <span>{message}</span>
          {hint && <span class="palette-hint"> {hint}</span>}
        </span>
      )}
    </div>
  );
}
