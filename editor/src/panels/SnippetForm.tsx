import { useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { SnippetInfo } from "../tools/instance";
import { useHeldFocus } from "./dialog-focus";
import { trapTab } from "./picker-keys";

const LABELS: Record<string, string> = { adaptive: "Adaptive", ios: "iOS", android: "Android" };

export function changedParams(snippet: SnippetInfo, values: Record<string, string>): Record<string, string> {
  return Object.fromEntries(snippet.choices.filter((choice) => (values[choice.name] ?? choice.fallback) !== choice.fallback).map((choice) => [choice.name, values[choice.name]]));
}

export function SnippetForm(props: { snippet: SnippetInfo; onInsert: (params: Record<string, string>) => void; onBack: () => void; onClose: () => void }) {
  const { snippet } = props;
  const [values, setValues] = useState<Record<string, string>>({});
  const id = useId();
  const root = useRef<HTMLFormElement>(null);

  useLayoutEffect(() => {
    root.current?.querySelector("select")?.focus();
  }, []);
  useHeldFocus(root);

  return (
    <form
      ref={root}
      class="tool-popover snippet-form"
      tabIndex={-1}
      aria-label={`Options of ${snippet.name}`}
      data-popover
      data-testid="snippet-form"
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        event.stopPropagation();
        trapTab(event, root.current);
        if (event.key !== "Escape") return;
        event.preventDefault();
        props.onClose();
      }}
      onSubmit={(event) => {
        event.preventDefault();
        props.onInsert(changedParams(snippet, values));
      }}
    >
      <div class="tool-popover-head mono">{snippet.name}</div>
      {snippet.choices.map((choice) => (
        <div class="snippet-choice" key={choice.name}>
          <label for={`${id}-${choice.name}`}>{choice.name.charAt(0).toUpperCase() + choice.name.slice(1)}</label>
          <span class="select">
            <select
              id={`${id}-${choice.name}`}
              aria-describedby={`${id}-${choice.name}-about`}
              data-testid={`snippet-param-${choice.name}`}
              value={values[choice.name] ?? choice.fallback}
              onChange={(event) => setValues({ ...values, [choice.name]: event.currentTarget.value })}
            >
              {choice.choices.map((entry) => (
                <option key={entry} value={entry}>
                  {LABELS[entry] ?? entry}
                </option>
              ))}
            </select>
          </span>
          <small id={`${id}-${choice.name}-about`} data-testid={`snippet-about-${choice.name}`}>
            {choice.description}
          </small>
        </div>
      ))}
      <div class="snippet-actions">
        <button type="submit" data-testid="snippet-form-insert">
          Insert
        </button>
        <button type="button" data-testid="snippet-form-back" onClick={props.onBack}>
          Back
        </button>
      </div>
    </form>
  );
}
