import { Icon } from "../../icons";
import { signal } from "@preact/signals";
import { type ComponentChildren } from "preact";
import { useContext, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import { type Op } from "../../api";
import { type ChangeSpec, type EditTarget, type FieldChange, nodeFor, previewBatch, resolveSpec } from "../../edit-target";
import { cancelPreview, preview, view } from "../../ops";
import { resetFieldOf, stateStatus, type StateStatus } from "../../state-overrides";
import { project } from "../../store";
import { acceptsToken, describeAccepted, describeValue, pathOfReference, type PickerType, resolveTokenValue, TokenPicker, tokenTypeOf } from "../TokenPicker";
import { anchorOf, type FieldError, Panel, type PanelContext } from "./context";

export const DEBOUNCE_MS = 300;
export const ECHO_MS = 2000;
export const STEP = 1;
export const BIG_STEP = 8;

const HEX = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const BARE_HEX = /^([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

export function isReference(value: unknown): value is string {
  return pathOfReference(value) !== null;
}

function fmtNumber(value: number): string {
  return String(Math.round(value * 10000) / 10000);
}

function raw2text(value: unknown): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "number") return fmtNumber(value);
  return String(value);
}

function wrongType(tokens: Record<string, unknown> | undefined, reference: string, wanted: PickerType): string | null {
  const path = pathOfReference(reference);
  const actual = path ? tokenTypeOf(tokens, path) : undefined;
  if (!path || actual === undefined || acceptsToken(wanted, actual)) return null;
  return `${path} is a ${actual} token, but this field needs a ${describeAccepted(wanted)} token`;
}

function onEcho(before: unknown, done: () => void): void {
  if (project.value !== before) {
    done();
    return;
  }
  let finished = false;
  let stop = () => {};
  const timer = setTimeout(() => finish(), ECHO_MS);
  const finish = () => {
    if (finished) return;
    finished = true;
    clearTimeout(timer);
    stop();
    done();
  };
  stop = project.subscribe(() => {
    if (project.value !== before) finish();
  });
}

export function later(callback: () => void): number {
  if (typeof requestAnimationFrame === "function") return requestAnimationFrame(callback);
  return setTimeout(callback, 16) as unknown as number;
}

function cancelLater(handle: number): void {
  if (typeof cancelAnimationFrame === "function") cancelAnimationFrame(handle);
  else clearTimeout(handle);
}

interface Parsed {
  changes: ChangeSpec;
  same: boolean;
}

interface DraftConfig {
  field: string;
  shown: string;
  parse: (text: string) => Parsed | string;
  step?: (text: string, direction: 1 | -1, big: boolean) => string | null;
  keepOnRefusal?: boolean;
}

export function useDraft(config: DraftConfig) {
  const ctx = useContext(Panel);
  const [draft, setDraftState] = useState<string | null>(null);
  const draftRef = useRef<string | null>(null);
  const phase = useRef<"idle" | "typing" | "waiting">("idle");
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const frame = useRef<number | null>(null);
  const pendingPreview = useRef<Op[] | null>(null);
  const previewed = useRef(false);
  const version = useRef(0);
  const kept = useRef<string | null>(null);
  const live = useRef(config);
  live.current = config;
  const ctxRef = useRef(ctx);
  ctxRef.current = ctx;

  const setDraft = (value: string | null) => {
    draftRef.current = value;
    setDraftState(value);
  };

  const stopTimers = () => {
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
    if (frame.current !== null) cancelLater(frame.current);
    frame.current = null;
    pendingPreview.current = null;
  };

  const dropPreview = () => {
    if (previewed.current) {
      previewed.current = false;
      cancelPreview();
    }
  };

  const revert = () => {
    stopTimers();
    dropPreview();
    phase.current = "idle";
    kept.current = null;
    setDraft(null);
  };

  const showPreview = (text: string) => {
    const parsed = live.current.parse(text);
    if (typeof parsed === "string" || parsed.same) {
      if (frame.current !== null) cancelLater(frame.current);
      frame.current = null;
      pendingPreview.current = null;
      dropPreview();
      return;
    }
    const resolved = resolveSpec(parsed.changes, ctxRef.current.live());
    pendingPreview.current = "refused" in resolved ? null : previewBatch(view(), ctxRef.current.target, resolved);
    if (frame.current !== null) return;
    frame.current = later(() => {
      frame.current = null;
      const batch = pendingPreview.current;
      pendingPreview.current = null;
      if (!batch || !batch.length) return;
      previewed.current = true;
      preview(batch);
    });
  };

  const commit = () => {
    stopTimers();
    const text = draftRef.current;
    if (text === null) return;
    const parsed = live.current.parse(text);
    if (typeof parsed === "string") {
      dropPreview();
      ctxRef.current.setError(live.current.field, { message: parsed, hint: null, path: null });
      return;
    }
    if (parsed.same) {
      revert();
      return;
    }
    phase.current = "waiting";
    previewed.current = false;
    const mine = ++version.current;
    const before = project.value;
    void ctxRef.current.commit(live.current.field, parsed.changes).then((ok) => {
      if (version.current !== mine) return;
      if (!ok) {
        if (live.current.keepOnRefusal) {
          stopTimers();
          dropPreview();
          phase.current = "idle";
          kept.current = live.current.shown;
          return;
        }
        revert();
        return;
      }
      onEcho(before, () => {
        if (version.current === mine) revert();
      });
    });
  };

  const commitRef = useRef(commit);
  commitRef.current = commit;

  useLayoutEffect(() => {
    if (kept.current !== null && kept.current !== config.shown) {
      kept.current = null;
      setDraft(null);
    }
  }, [config.shown]);

  useLayoutEffect(
    () => () => {
      if (phase.current === "typing" && draftRef.current !== null) commitRef.current();
      else stopTimers();
    },
    [],
  );

  const type = (text: string) => {
    kept.current = null;
    version.current += 1;
    phase.current = "typing";
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
    ctxRef.current.setError(live.current.field, null);
    setDraft(text);
    showPreview(text);
  };

  const commitText = (text: string) => {
    type(text);
    commit();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter") {
      event.preventDefault();
      if (draftRef.current !== null) commit();
    } else if (event.key === "Escape") {
      if (draftRef.current !== null || previewed.current) {
        event.preventDefault();
        event.stopPropagation();
        ctxRef.current.setError(live.current.field, null);
        revert();
      }
    } else if ((event.key === "ArrowUp" || event.key === "ArrowDown") && live.current.step) {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const next = live.current.step(draftRef.current ?? live.current.shown, event.key === "ArrowUp" ? 1 : -1, event.shiftKey);
      if (next === null) return;
      event.preventDefault();
      type(next);
      timer.current = setTimeout(() => {
        timer.current = null;
        commitRef.current();
      }, DEBOUNCE_MS);
    }
  };

  const onBlur = () => {
    if (phase.current === "typing" && draftRef.current !== null) commit();
  };

  return {
    text: draft ?? config.shown,
    editing: draft !== null,
    typing: phase.current === "typing",
    onInput: (event: Event) => type((event.currentTarget as HTMLInputElement).value),
    onKeyDown,
    onBlur,
    commitText,
  };
}

function useChoice<T>(field: string) {
  const ctx = useContext(Panel);
  const [held, setHeld] = useState<{ value: T } | null>(null);
  const version = useRef(0);
  const choose = (value: T, changes: ChangeSpec) => {
    const mine = ++version.current;
    const before = project.value;
    setHeld({ value });
    void ctx.commit(field, changes).then((ok) => {
      if (version.current !== mine) return;
      if (!ok) {
        setHeld(null);
        return;
      }
      onEcho(before, () => {
        if (version.current === mine) setHeld(null);
      });
    });
  };
  return { held: held ? held.value : undefined, choose };
}

interface TokenSpec {
  type: PickerType;
  current: string | null;
  onBind: (reference: string) => void;
  onDetach?: (value: unknown) => void;
}

interface RowProps {
  label: string;
  field: string;
  controlId?: string;
  token?: TokenSpec;
  reset?: () => void;
  compact?: boolean;
  wide?: boolean;
  short?: string;
  testid?: string;
  children: ComponentChildren;
}

function inState(ctx: PanelContext | null | undefined, field: string): StateStatus | null {
  return ctx?.target && ctx.target.state !== null ? stateStatus(view(), ctx.target, field) : null;
}

function wholeOf(field: string): string {
  if (field.startsWith("layout.padding")) return "padding";
  return field.split(".")[0];
}

export function ResetButton(props: { label: string; testid: string; field?: string; onClick: () => void }) {
  const ctx = useContext(Panel);
  if (props.field !== undefined && inState(ctx, props.field)?.resettable === false) return null;
  return (
    <button
      type="button"
      class="icon-button reset-button"
      aria-label={props.label}
      title={props.label}
      data-testid={props.testid}
      onClick={props.onClick}
    >
      <Icon name="rotate-ccw" size={12} />
    </button>
  );
}

export function Row(props: RowProps) {
  const ctx = useContext(Panel);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const errorId = `${props.controlId ?? props.field}-error`;
  const field = props.field;
  const status = inState(ctx, field);
  const reset =
    props.reset ?? (status?.resettable ? () => void ctx.commit(field, [{ kind: "unset", field: resetFieldOf(field) }]) : undefined);

  useLayoutEffect(() => {
    ctx.rows.add(field);
    return () => {
      ctx.rows.delete(field);
      ctx.touch();
    };
  }, [field]);

  const close = () => {
    setOpen(false);
    button.current?.focus();
  };

  return (
    <div class={`prop-row${props.compact ? " compact" : ""}${props.wide ? " wide" : ""}`} data-testid={props.testid ?? `prop-${props.field}`}>
      {props.compact ? (
        <label class="prop-mini" for={props.controlId} title={props.label}>
          <span aria-hidden="true">{props.short}</span>
          <span class="sr-only">{props.label}</span>
        </label>
      ) : (
        <label class="prop-label" for={props.controlId}>
          {props.label}
        </label>
      )}
      <div class="prop-control">
        {props.children}
        {props.token && (
          <button
            ref={button}
            type="button"
            class="icon-button token-button"
            aria-label={`Bind ${props.label.toLowerCase()} to a token`}
            aria-haspopup="dialog"
            aria-expanded={open}
            title="Bind to a token"
            data-testid={`token-button-${props.field}`}
            onClick={() => setOpen(!open)}
          >
            <Icon name="braces" size={12} />
          </button>
        )}
        {status?.overridden && (
          <span
            class="state-mark"
            role="img"
            aria-label="Overridden in this state"
            title={status.resettable ? "Overridden in this state" : `Overridden in this state. Reset the whole ${wholeOf(field)} to change it.`}
            data-testid={`overridden-${props.field}`}
          >
            <Icon name="swatch-book" size={14} />
          </span>
        )}
        {reset && <ResetButton label={`Reset ${resetFieldOf(field) === field ? props.label.toLowerCase() : resetFieldOf(field)}`} testid={`reset-${props.field}`} field={props.field} onClick={reset} />}
      </div>
      {open && props.token && (
        <TokenPicker
          type={props.token.type}
          label={props.label.toLowerCase()}
          tokens={ctx.tokens}
          mode={ctx.mode}
          current={props.token.current}
          onBind={(reference) => {
            close();
            props.token?.onBind(reference);
          }}
          onDetach={
            props.token.onDetach
              ? (value) => {
                  close();
                  props.token?.onDetach?.(value);
                }
              : undefined
          }
          onClose={close}
        />
      )}
      <FieldAlert field={props.field} id={errorId} inRow />
    </div>
  );
}

function AlertBody(props: { error: FieldError; id?: string; testid: string }) {
  const { error } = props;
  return (
    <div class="prop-error" role="alert" id={props.id} data-testid={props.testid}>
      <Icon name="triangle-alert" size={13} />
      <span class="prop-error-message">{error.message}</span>
      {error.hint && <span class="prop-error-hint">{error.hint}</span>}
      {error.path && <span class="prop-error-path mono">at {error.path}</span>}
    </div>
  );
}

export function FieldAlert(props: { field: string; id?: string; inRow?: boolean }) {
  const ctx = useContext(Panel);
  const field = props.field;
  useLayoutEffect(() => {
    if (props.inRow) return;
    ctx.rows.add(field);
    return () => {
      ctx.rows.delete(field);
      ctx.touch();
    };
  }, [field, props.inRow]);
  const error = ctx.errors[field];
  if (!error) return null;
  if (error.anchor !== undefined && anchorOf(ctx.live(), field) !== error.anchor) return null;
  return <AlertBody error={error} id={props.id} testid={`error-${field}`} />;
}

function SectionAlert(props: { section: string }) {
  const ctx = useContext(Panel);
  const held = ctx.sectionErrors[props.section];
  if (!held || ctx.rows.has(held.field)) return null;
  const now = held.anchor === undefined ? undefined : anchorOf(ctx.live(), held.field);
  if (now !== undefined && now !== "null" && now !== held.anchor) return null;
  return <AlertBody error={held.error} testid={`section-error-${props.section}`} />;
}

export function BoundChip(props: { reference: string; type: PickerType }) {
  const ctx = useContext(Panel);
  const path = pathOfReference(props.reference) ?? props.reference;
  const value = resolveTokenValue(ctx.tokens, path, ctx.mode);
  return (
    <span class="bound mono" data-testid="bound-token" title={props.reference}>
      <span class="bound-name">{path}</span>
      <span class="bound-value">{value === undefined ? "missing" : describeValue(value, props.type)}</span>
    </span>
  );
}

interface NumberRules {
  min?: number;
  max?: number;
  integer?: boolean;
  step?: number;
  bigStep?: number;
}

function checkNumber(text: string, rules: NumberRules): number | string {
  const trimmed = text.trim();
  if (!/^[-+]?(\d+\.?\d*|\.\d+)$/.test(trimmed)) return "Enter a number";
  const value = Number(trimmed);
  if (!Number.isFinite(value)) return "Enter a number";
  if (rules.integer && !Number.isInteger(value)) return "Enter a whole number";
  if (rules.min !== undefined && rules.max !== undefined && (value < rules.min || value > rules.max)) {
    return `Enter a number from ${rules.min} to ${rules.max}`;
  }
  if (rules.min !== undefined && value < rules.min) return `Enter ${rules.min} or more`;
  if (rules.max !== undefined && value > rules.max) return `Enter ${rules.max} or less`;
  return value;
}

function stepper(rules: NumberRules, fallback: number | undefined) {
  return (text: string, direction: 1 | -1, big: boolean): string | null => {
    const trimmed = text.trim();
    let current: number;
    if (trimmed === "") current = fallback ?? 0;
    else if (/^[-+]?(\d+\.?\d*|\.\d+)$/.test(trimmed)) current = Number(trimmed);
    else return null;
    const amount = big ? (rules.bigStep ?? BIG_STEP) : (rules.step ?? STEP);
    let next = Math.round((current + direction * amount) * 10000) / 10000;
    if (rules.min !== undefined) next = Math.max(rules.min, next);
    if (rules.max !== undefined) next = Math.min(rules.max, next);
    return fmtNumber(next);
  };
}

interface ValueFieldProps extends NumberRules {
  field: string;
  label: string;
  raw: unknown;
  fallback?: number | string;
  set: (value: number | string) => ChangeSpec;
  unset?: ChangeSpec;
  isSet?: boolean;
  placeholder?: string;
  tokenType?: PickerType;
  compact?: boolean;
  short?: string;
  lead?: ComponentChildren;
  disabled?: boolean;
  suffix?: string;
}

export function ValueField(props: ValueFieldProps) {
  const ctx = useContext(Panel);
  const id = useId();
  const shown = raw2text(props.raw);
  const rawSet = props.isSet ?? (props.raw !== undefined && props.raw !== null);
  const draft = useDraft({
    field: props.field,
    shown,
    parse: (text) => {
      const trimmed = text.trim();
      if (isReference(trimmed)) {
        if (!props.tokenType) return "This field takes a number";
        const wrong = wrongType(ctx.tokens, trimmed, props.tokenType);
        if (wrong) return wrong;
        return { changes: props.set(trimmed), same: trimmed === shown };
      }
      if (trimmed === "") {
        if (props.unset) return { changes: props.unset, same: !rawSet };
        return "Enter a number";
      }
      const value = checkNumber(trimmed, props);
      if (typeof value === "string") return value;
      return { changes: props.set(value), same: typeof props.raw === "number" && props.raw === value };
    },
    step: stepper(props, typeof props.fallback === "number" ? props.fallback : undefined),
  });
  const bound = !draft.typing && isReference(draft.text.trim()) ? draft.text.trim() : null;
  const error = ctx.errors[props.field];
  const reset = rawSet && props.unset ? () => void ctx.commit(props.field, props.unset ?? []) : undefined;
  const resolved = bound ? resolveTokenValue(ctx.tokens, pathOfReference(bound) ?? "", ctx.mode) : undefined;

  return (
    <Row
      label={props.label}
      field={props.field}
      controlId={id}
      compact={props.compact}
      short={props.short}
      reset={reset}
      token={
        props.tokenType
          ? {
              type: props.tokenType,
              current: bound,
              onBind: (reference) => draft.commitText(reference),
              onDetach: (value) => draft.commitText(typeof value === "number" ? fmtNumber(value) : String(value)),
            }
          : undefined
      }
    >
      {props.lead}
      {bound ? (
        <span id={id} class="bound-box" tabIndex={0} role="group" aria-label={`${props.label}: token ${pathOfReference(bound)}, value ${resolved === undefined ? "missing" : String(resolved)}`}>
          <BoundChip reference={bound} type={props.tokenType ?? "dimension"} />
        </span>
      ) : (
        <input
          id={id}
          class="value"
          type="text"
          inputMode="decimal"
          autocomplete="off"
          spellcheck={false}
          value={draft.text}
          disabled={props.disabled}
          placeholder={props.placeholder ?? (props.fallback === undefined ? undefined : String(props.fallback))}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? `${id}-error` : undefined}
          data-testid={`input-${props.field}`}
          onInput={draft.onInput}
          onKeyDown={draft.onKeyDown}
          onBlur={draft.onBlur}
        />
      )}
      {props.suffix && <span class="prop-suffix">{props.suffix}</span>}
    </Row>
  );
}

function normaliseColor(text: string): string | null {
  const trimmed = text.trim();
  if (HEX.test(trimmed)) return trimmed.toUpperCase();
  if (BARE_HEX.test(trimmed)) return `#${trimmed.toUpperCase()}`;
  return null;
}

interface ColorFieldProps {
  field: string;
  label: string;
  raw: unknown;
  set: (value: string) => ChangeSpec;
  unset?: ChangeSpec;
}

export function ColorField(props: ColorFieldProps) {
  const ctx = useContext(Panel);
  const id = useId();
  const shown = raw2text(props.raw);
  const rawSet = props.raw !== undefined && props.raw !== null;
  const draft = useDraft({
    field: props.field,
    shown,
    parse: (text) => {
      const trimmed = text.trim();
      if (isReference(trimmed)) {
        const wrong = wrongType(ctx.tokens, trimmed, "color");
        if (wrong) return wrong;
        return { changes: props.set(trimmed), same: trimmed === shown };
      }
      const hex = normaliseColor(trimmed);
      if (!hex) return "Enter a color such as #RRGGBB, or bind a token";
      return { changes: props.set(hex), same: hex === shown };
    },
  });
  const bound = !draft.typing && isReference(draft.text.trim()) ? draft.text.trim() : null;
  const hex = bound ? resolveTokenValue(ctx.tokens, pathOfReference(bound) ?? "", ctx.mode) : normaliseColor(draft.text);
  const error = ctx.errors[props.field];
  const reset = rawSet && props.unset ? () => void ctx.commit(props.field, props.unset ?? []) : undefined;

  return (
    <Row
      label={props.label}
      field={props.field}
      controlId={id}
      reset={reset}
      token={{
        type: "color",
        current: bound,
        onBind: (reference) => draft.commitText(reference),
        onDetach: (value) => draft.commitText(String(value)),
      }}
    >
      <span class="swatch" style={{ background: typeof hex === "string" ? hex : "transparent" }} aria-hidden="true" />
      {bound ? (
        <span id={id} class="bound-box" tabIndex={0} role="group" aria-label={`${props.label}: token ${pathOfReference(bound)}`}>
          <BoundChip reference={bound} type="color" />
        </span>
      ) : (
        <input
          id={id}
          class="mono"
          type="text"
          autocomplete="off"
          spellcheck={false}
          value={draft.text}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? `${id}-error` : undefined}
          data-testid={`input-${props.field}`}
          onInput={draft.onInput}
          onKeyDown={draft.onKeyDown}
          onBlur={draft.onBlur}
        />
      )}
    </Row>
  );
}

interface TextFieldProps {
  field: string;
  label: string;
  raw: unknown;
  fallback?: string;
  set: (value: string) => ChangeSpec;
  unset?: ChangeSpec;
  multiline?: boolean;
  newlineOnEnter?: boolean;
  allowEmpty?: boolean;
  validate?: (text: string) => string | null;
  path?: boolean;
  extra?: ComponentChildren;
}

export function TextField(props: TextFieldProps) {
  const ctx = useContext(Panel);
  const id = useId();
  const shown = typeof props.raw === "string" ? props.raw : raw2text(props.raw);
  const rawSet = props.raw !== undefined && props.raw !== null;
  const draft = useDraft({
    field: props.field,
    shown,
    parse: (text) => {
      if (text === "" && props.unset && !props.allowEmpty) return { changes: props.unset, same: !rawSet };
      const problem = props.validate?.(text);
      if (problem) return problem;
      return { changes: props.set(text), same: rawSet && text === shown };
    },
    keepOnRefusal: props.path,
  });
  const error = ctx.errors[props.field];
  const reset = rawSet && props.unset ? () => void ctx.commit(props.field, props.unset ?? []) : undefined;
  const common = {
    id,
    value: draft.text,
    placeholder: props.fallback,
    class: props.path ? "mono" : undefined,
    spellcheck: props.path ? false : undefined,
    title: props.path ? draft.text || undefined : undefined,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": error ? `${id}-error` : undefined,
    "data-testid": `input-${props.field}`,
    onInput: draft.onInput,
    onBlur: draft.onBlur,
  };
  return (
    <Row label={props.label} field={props.field} controlId={id} reset={reset}>
      {props.multiline ? (
        <textarea
          {...common}
          rows={2}
          onKeyDown={(event: KeyboardEvent) => {
            if (event.key === "Enter" && (props.newlineOnEnter ? !event.ctrlKey && !event.metaKey : event.shiftKey)) return;
            draft.onKeyDown(event);
          }}
        />
      ) : (
        <input {...common} type="text" autocomplete="off" onKeyDown={draft.onKeyDown} />
      )}
      {props.extra}
    </Row>
  );
}

interface SelectFieldProps {
  field: string;
  label: string;
  value: string;
  options: [string, string][];
  pick: (value: string) => ChangeSpec;
  unset?: ChangeSpec;
  rawSet?: boolean;
  lead?: boolean;
  compact?: boolean;
  short?: string;
  sizeLabel?: string;
}

function writesNothing(target: EditTarget, spec: ChangeSpec): boolean {
  const node = nodeFor(view(), target);
  if (!node) return false;
  const changes = resolveSpec(spec, node);
  return Array.isArray(changes) && previewBatch(view(), target, changes).length === 0;
}

export function SelectField(props: SelectFieldProps) {
  const id = useId();
  const choice = useChoice<string>(props.field);
  const shown = choice.held ?? props.value;
  const ctx = useContext(Panel);
  const reset = props.unset && props.rawSet ? () => void ctx.commit(props.field, props.unset ?? []) : undefined;
  const error = ctx.errors[props.field];
  const select = (
    <span class="select">
      <select
        id={id}
        value={shown}
        aria-label={props.lead ? (props.sizeLabel ?? props.label) : undefined}
        aria-invalid={error ? true : undefined}
        aria-describedby={error && !props.lead ? `${id}-error` : undefined}
        data-testid={`select-${props.field}`}
        onChange={(event) => {
          const value = event.currentTarget.value;
          const spec = props.pick(value);
          if (writesNothing(ctx.target, spec)) {
            event.currentTarget.value = props.value;
            return;
          }
          choice.choose(value, spec);
        }}
      >
        {props.options.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </span>
  );
  if (props.lead) return select;
  return (
    <Row label={props.label} field={props.field} controlId={id} reset={reset} compact={props.compact} short={props.short}>
      {select}
    </Row>
  );
}

interface CheckFieldProps {
  field: string;
  label: string;
  checked: boolean;
  set: (value: boolean) => ChangeSpec;
  unset?: ChangeSpec;
  rawSet?: boolean;
  wide?: boolean;
}

export function CheckField(props: CheckFieldProps) {
  const id = useId();
  const choice = useChoice<boolean>(props.field);
  const ctx = useContext(Panel);
  const checked = choice.held ?? props.checked;
  const reset = props.unset && props.rawSet ? () => void ctx.commit(props.field, props.unset ?? []) : undefined;
  const error = ctx.errors[props.field];
  return (
    <Row label={props.label} field={props.field} controlId={id} reset={reset} wide={props.wide}>
      <input
        id={id}
        type="checkbox"
        class="check"
        checked={checked}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `${id}-error` : undefined}
        data-testid={`check-${props.field}`}
        onChange={(event) => {
          const value = event.currentTarget.checked;
          choice.choose(value, props.set(value));
        }}
      />
    </Row>
  );
}

const folded = signal<ReadonlySet<string>>(new Set());

export function openEverySection(): void {
  folded.value = new Set();
}

function toggleSection(testid: string): void {
  const next = new Set(folded.value);
  if (!next.delete(testid)) next.add(testid);
  folded.value = next;
}

export function Section(props: { title: string; testid: string; children: ComponentChildren; actions?: ComponentChildren }) {
  const id = useId();
  const outer = useContext(Panel);
  const shut = folded.value.has(props.testid);
  const scoped: PanelContext = { ...outer, commit: (field, changes, label) => outer.commit(field, changes, label, props.testid) };
  return (
    <Panel.Provider value={scoped}>
      <section class="props-section" aria-labelledby={id} data-testid={`props-${props.testid}`} onInput={() => outer.clearSection(props.testid)}>
        <div class="props-head">
          <h3 id={id} class="label">
            <button type="button" class="props-fold" aria-expanded={!shut} data-testid={`fold-${props.testid}`} onClick={() => toggleSection(props.testid)}>
              {props.title}
              <Icon name={shut ? "chevron-right" : "chevron-down"} size={12} />
            </button>
          </h3>
          {props.actions && <div class="props-actions">{props.actions}</div>}
        </div>
        <SectionAlert section={props.testid} />
        {!shut && props.children}
      </section>
    </Panel.Provider>
  );
}

export function ActionButton(props: { label: string; onClick: () => void; testid?: string; pressed?: boolean; children?: ComponentChildren }) {
  return (
    <button
      type="button"
      class="text-button"
      aria-label={props.label}
      aria-pressed={props.pressed}
      data-testid={props.testid}
      onClick={props.onClick}
    >
      {props.children ?? props.label}
    </button>
  );
}

function tokenSet(path: string, value: unknown): FieldChange {
  return { kind: "set", field: path, value };
}

export function unsetOf(path: string): FieldChange[] {
  return [{ kind: "unset", field: path }];
}

export function setOf(path: string, value: unknown): FieldChange[] {
  return [tokenSet(path, value)];
}

export function sidesOf(value: unknown): unknown[] {
  if (Array.isArray(value) && value.length === 4) return value;
  if (value === undefined || value === null) return [0, 0, 0, 0];
  return [value, value, value, value];
}

export function allEqual(values: unknown[]): boolean {
  return values.every((value) => value === values[0]);
}
