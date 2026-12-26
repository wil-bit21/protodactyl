import { useId, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { trapTab } from "./picker-keys";

export type PickerType = "color" | "dimension" | "typography" | "shadow";

export const ACCEPTED_TOKEN_TYPES: Record<PickerType, readonly string[]> = {
  color: ["color"],
  dimension: ["dimension", "number", "fontWeight", "duration"],
  typography: ["typography"],
  shadow: ["shadow"],
};

export function acceptsToken(wanted: PickerType, actual: string): boolean {
  return ACCEPTED_TOKEN_TYPES[wanted].includes(actual);
}

export function describeAccepted(wanted: PickerType): string {
  const types = ACCEPTED_TOKEN_TYPES[wanted];
  if (types.length === 1) return types[0];
  return `${types.slice(0, -1).join(", ")} or ${types[types.length - 1]}`;
}

export interface TokenEntry {
  path: string;
  type: string;
  value: unknown;
}

interface IndexEntry {
  type: string;
  raw: unknown;
}

const REFERENCE = /^\{([^{}]+)\}$/;
const ALIAS_DEPTH = 10;

const indexes = new WeakMap<object, { modes: string[]; entries: Map<string, IndexEntry> }>();

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function indexOf(tokens: Record<string, unknown> | undefined): { modes: string[]; entries: Map<string, IndexEntry> } {
  if (!tokens) return { modes: [], entries: new Map() };
  const cached = indexes.get(tokens);
  if (cached) return cached;
  const modes = Array.isArray(tokens.$modes) ? tokens.$modes.filter((mode): mode is string => typeof mode === "string") : [];
  const entries = new Map<string, IndexEntry>();
  const walk = (node: Record<string, unknown>, prefix: string, inherited: string | undefined) => {
    for (const [key, child] of Object.entries(node)) {
      if (key.startsWith("$") || !isObject(child)) continue;
      const path = prefix ? `${prefix}.${key}` : key;
      const type = typeof child.$type === "string" ? child.$type : inherited;
      if ("$value" in child) {
        if (type) entries.set(path, { type, raw: child.$value });
      } else {
        walk(child, path, type);
      }
    }
  };
  walk(tokens, "", typeof tokens.$type === "string" ? tokens.$type : undefined);
  const built = { modes, entries };
  indexes.set(tokens, built);
  return built;
}

function forMode(raw: unknown, modes: string[], mode: string | null): unknown {
  if (isObject(raw) && Object.keys(raw).length > 0 && Object.keys(raw).every((key) => modes.includes(key))) {
    if (mode && mode in raw) return raw[mode];
    return raw[modes.find((name) => name in raw) ?? Object.keys(raw)[0]];
  }
  return raw;
}

function follow(index: ReturnType<typeof indexOf>, raw: unknown, mode: string | null, depth: number): unknown {
  const value = forMode(raw, index.modes, mode);
  if (typeof value === "string" && depth < ALIAS_DEPTH) {
    const alias = REFERENCE.exec(value);
    const target = alias ? index.entries.get(alias[1]) : undefined;
    if (target) return follow(index, target.raw, mode, depth + 1);
  }
  return value;
}

export function resolveTokenValue(tokens: Record<string, unknown> | undefined, path: string, mode: string | null): unknown {
  const index = indexOf(tokens);
  const entry = index.entries.get(path);
  return entry ? follow(index, entry.raw, mode, 0) : undefined;
}

export function tokenTypeOf(tokens: Record<string, unknown> | undefined, path: string): string | undefined {
  return indexOf(tokens).entries.get(path)?.type;
}

export function tokenEntries(tokens: Record<string, unknown> | undefined, mode: string | null): TokenEntry[] {
  const index = indexOf(tokens);
  return [...index.entries]
    .map(([path, entry]) => ({ path, type: entry.type, value: follow(index, entry.raw, mode, 0) }))
    .sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
}

export function describeValue(value: unknown, type: string): string {
  if (value === undefined) return "";
  if (type === "typography" && isObject(value)) {
    const size = value.fontSize ?? "";
    const line = value.lineHeight !== undefined ? `/${String(value.lineHeight)}` : "";
    return [value.fontFamily, `${String(size)}${line}`, value.fontWeight].filter((part) => part !== undefined && part !== "").join(" ");
  }
  if (type === "shadow") {
    const layers = Array.isArray(value) ? value : [value];
    return layers
      .filter(isObject)
      .map((layer) => `${String(layer.offsetX ?? 0)} ${String(layer.offsetY ?? 0)} ${String(layer.blur ?? 0)} ${String(layer.color ?? "")}`)
      .join(", ");
  }
  return typeof value === "string" ? value : JSON.stringify(value);
}

function searchable(entry: TokenEntry): string {
  return `${entry.path} ${describeValue(entry.value, entry.type)}`.toLowerCase();
}

export function pickerTokens(entries: TokenEntry[], type: PickerType, query: string): TokenEntry[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    if (!acceptsToken(type, entry.type)) return false;
    const haystack = searchable(entry);
    return words.every((word) => haystack.includes(word));
  });
}

export function referenceOf(path: string): string {
  return `{${path}}`;
}

export function pathOfReference(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const match = REFERENCE.exec(value);
  return match ? match[1] : null;
}

export interface TokenPickerProps {
  type: PickerType;
  label: string;
  tokens: Record<string, unknown> | undefined;
  mode: string | null;
  current: string | null;
  onBind: (reference: string) => void;
  onDetach?: (value: unknown) => void;
  onClose: () => void;
}

export function TokenPicker(props: TokenPickerProps) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const id = useId();
  const entries = useMemo(() => tokenEntries(props.tokens, props.mode), [props.tokens, props.mode]);
  const shown = useMemo(() => pickerTokens(entries, props.type, query), [entries, props.type, query]);
  const currentPath = pathOfReference(props.current);
  const bound = currentPath ? entries.find((entry) => entry.path === currentPath) : undefined;
  const activeIndex = Math.min(active, Math.max(0, shown.length - 1));

  useLayoutEffect(() => {
    input.current?.focus();
  }, []);

  useLayoutEffect(() => {
    const option = root.current?.querySelector<HTMLElement>(`[id="${id}-${activeIndex}"]`);
    option?.scrollIntoView?.({ block: "nearest" });
  }, [activeIndex, shown.length]);

  const bind = (entry: TokenEntry | undefined) => {
    if (entry) props.onBind(referenceOf(entry.path));
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      props.onClose();
      return;
    }
    if (event.key === "Tab") {
      trapTab(event, root.current);
      return;
    }
    if (event.target !== input.current) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive(Math.min(shown.length - 1, activeIndex + 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive(Math.max(0, activeIndex - 1));
    } else if (event.key === "Enter") {
      event.preventDefault();
      bind(shown[activeIndex]);
    }
  };

  return (
    <div
      ref={root}
      class="token-picker"
      role="dialog"
      aria-label={`Bind ${props.label} to a ${props.type} token`}
      data-testid="token-picker"
      onKeyDown={onKeyDown}
    >
      <input
        ref={input}
        class="mono"
        type="text"
        role="combobox"
        aria-label={`Filter ${props.type} tokens`}
        aria-expanded="true"
        aria-controls={`${id}-list`}
        aria-activedescendant={shown.length ? `${id}-${activeIndex}` : undefined}
        autocomplete="off"
        placeholder="Filter tokens"
        data-testid="token-filter"
        value={query}
        onInput={(event) => {
          setQuery(event.currentTarget.value);
          setActive(0);
        }}
      />
      <ul id={`${id}-list`} role="listbox" aria-label={`${props.type} tokens`} class="token-list">
        {shown.map((entry, index) => (
          <li
            key={entry.path}
            id={`${id}-${index}`}
            role="option"
            aria-selected={index === activeIndex}
            class={`token-option${index === activeIndex ? " active" : ""}${entry.path === currentPath ? " current" : ""}`}
            data-testid="token-option"
            data-token={entry.path}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => bind(entry)}
          >
            {props.type === "color" && typeof entry.value === "string" && <span class="swatch" style={{ background: entry.value }} />}
            <span class="token-path mono">{entry.path}</span>
            <span class="token-value mono">{describeValue(entry.value, entry.type)}</span>
          </li>
        ))}
        {!shown.length && (
          <li class="token-empty" role="presentation">
            {query ? `No ${props.type} token matches "${query}"` : `No ${props.type} tokens in this project`}
          </li>
        )}
      </ul>
      {bound && props.onDetach && (
        <button type="button" class="token-detach" data-testid="token-detach" onClick={() => props.onDetach?.(bound.value)}>
          Detach: write {describeValue(bound.value, bound.type)}
        </button>
      )}
    </div>
  );
}
