import { Icon } from "../icons";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { send, sendPlan, view, type SendResult } from "../ops";
import { rendererRev } from "../session";
import { openTokens, selection, viewDir } from "../store";
import {
  aliasOf,
  cellEditText,
  layerCount,
  parseCell,
  planAddLayer,
  planCell,
  planAddToken,
  readTokens,
  removeBatch,
  renameBatch,
  TOKEN_KINDS,
  type TokenRow,
  type TokenTable,
} from "./tokens-model";
import { describeReference } from "./references";
import "./tokens.css";

export interface Alert {
  message: string;
  hint?: string | null;
  references?: string[];
}

const REFERENCE_HINTS: Record<string, string> = {
  node: "Open the place listed, remove or change what points at this node, then try again.",
  component: "Open the places listed and change or remove them first. To change the component itself, edit it here.",
  token: "Open the places listed and change or remove them first.",
};

export function alertOf(result: Extract<SendResult, { ok: false }>): Alert {
  const hint = "hint" in result && result.hint ? result.hint : null;
  const details = "details" in result ? (result.details as { references?: unknown } | null) : null;
  const references = details && Array.isArray(details.references) ? details.references.filter((entry): entry is string => typeof entry === "string") : undefined;
  const code = "code" in result ? result.code : null;
  const named = code === "REFERENCED" ? /^(\w+) "(.+)" is still referenced$/.exec(result.message) : null;
  if (named) {
    const used = references && references.length > 0 ? "is still used by:" : "is still used.";
    return { message: `The ${named[1]} "${named[2]}" ${used}`, hint: REFERENCE_HINTS[named[1]] ?? "Open the places listed and change or remove them first.", references };
  }
  return { message: result.message, hint, references };
}

export function AlertLine(props: { alert: Alert; testid: string; list?: boolean }) {
  const { alert } = props;
  return (
    <div class="token-alert" role="alert" data-testid={props.testid}>
      <span class="token-alert-message">{alert.message}</span>
      {alert.hint && <span class="token-alert-hint">{alert.hint}</span>}
      {props.list && alert.references && alert.references.length > 0 && (
        <ul class="token-refs-list">
          {alert.references.map((reference) => {
            const described = describeReference(reference);
            return (
              <li key={reference}>
                <span class="ref-words">{described.text}</span>
                <span class="ref-file mono">{described.file}</span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function resolveAlias(table: TokenTable, mode: string, value: unknown): unknown {
  let current = value;
  for (let hops = 0; hops < 8; hops += 1) {
    const target = aliasOf(current);
    if (!target) return current;
    const row = table.rows.find((entry) => entry.path === target);
    if (!row) return undefined;
    current = row.values[mode];
  }
  return undefined;
}

function summaryOf(row: TokenRow, value: unknown): string {
  if (row.kind === "typography" && value && typeof value === "object" && !Array.isArray(value)) {
    const style = value as Record<string, unknown>;
    return `${style.fontFamily ?? ""} ${style.fontSize ?? ""}/${style.lineHeight ?? ""} ${style.fontWeight ?? ""}`.trim();
  }
  if (typeof value === "string" || typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value) ?? "";
}

const cellId = (path: string, mode: string) => `${path}-${mode}`;

interface Editing {
  key: string;
  path: string;
  mode: string;
  kind: string;
  text: string;
  original: string;
}

function Editor(props: {
  testid: string;
  value: string;
  multiline: boolean;
  label: string;
  onInput: (text: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  onBlur: () => void;
}) {
  const ref = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    ref.current?.focus();
    ref.current?.select?.();
  }, []);
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !(props.multiline && event.shiftKey)) {
      event.preventDefault();
      props.onCommit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      props.onCancel();
    }
  };
  const common = {
    ref,
    class: "token-input mono",
    "data-testid": props.testid,
    "aria-label": props.label,
    value: props.value,
    spellcheck: false,
    onInput: (event: Event) => props.onInput((event.currentTarget as HTMLInputElement).value),
    onKeyDown,
    onBlur: props.onBlur,
  };
  return props.multiline ? <textarea {...common} rows={Math.min(12, Math.max(3, props.value.split("\n").length))} /> : <input type="text" {...common} />;
}

export function Tokens() {
  void rendererRev.value;
  const table = readTokens(view().file("tokens.json"));
  const current = selection.value;
  const marked = viewDir.value;
  const [editing, setEditing] = useState<Editing | null>(null);
  const [renaming, setRenaming] = useState<{ path: string; text: string } | null>(null);
  const [alerts, setAlerts] = useState<Record<string, Alert>>({});
  const [form, setForm] = useState({ path: "", kind: "color", value: "" });
  const root = useRef<HTMLDivElement>(null);
  const refocus = useRef<string | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useLayoutEffect(() => {
    setAlerts((existing) => (Object.keys(existing).length ? {} : existing));
  }, [current.screen, current.node, current.state]);

  useEffect(() => {
    if (!marked) return;
    const target = root.current?.querySelector(`[data-testid="token-row-${marked}"], [data-testid="token-section-${marked}"]`) as HTMLElement | null;
    target?.scrollIntoView?.({ block: "nearest" });
  }, [marked]);

  useLayoutEffect(() => {
    if (!refocus.current) return;
    const target = root.current?.querySelector(`[data-testid="${refocus.current}"]`) as HTMLElement | null;
    refocus.current = null;
    target?.focus();
  });

  const setAlert = (key: string, alert: Alert | null) => {
    if (!mounted.current) return;
    setAlerts((existing) => {
      if (!alert && !(key in existing)) return existing;
      const next = { ...existing };
      if (alert) next[key] = alert;
      else delete next[key];
      return next;
    });
  };

  const startEdit = (row: TokenRow, mode: string) => {
    const value = row.values[mode];
    const text = cellEditText(row.kind, value);
    setAlert("table", null);
    setEditing({ key: cellId(row.path, mode), path: row.path, mode, kind: row.kind, text, original: text });
  };

  const openKey = useRef<string | null>(null);
  openKey.current = editing?.key ?? null;
  const closeEditor = (key: string) => setEditing((current) => (current && current.key !== key ? current : null));

  const stopEdit = (key: string) => {
    if (openKey.current === null || openKey.current === key) refocus.current = `token-cell-${key}`;
    closeEditor(key);
  };

  const commitCell = async (edit: Editing, row: TokenRow) => {
    if (edit.text === edit.original) {
      stopEdit(edit.key);
      return;
    }
    const parsed = parseCell(edit.kind, edit.text);
    if ("error" in parsed) {
      setAlert(`cell:${edit.key}`, { message: parsed.error });
      return;
    }
    if (JSON.stringify(parsed.value) === JSON.stringify(row.values[edit.mode])) {
      stopEdit(edit.key);
      return;
    }
    setAlert(`cell:${edit.key}`, null);
    const before = new Set(table.rows.map((entry) => entry.path));
    const result = await sendPlan(planCell(edit.path, edit.mode || null, parsed.value));
    if (!result.ok) {
      const alert = alertOf(result);
      const fresh = readTokens(view().file("tokens.json"));
      if (fresh.rows.some((entry) => entry.path === edit.path)) {
        setAlert(`cell:${edit.key}`, alert);
        return;
      }
      const same = JSON.stringify(row.values);
      const moved = fresh.rows.filter((entry) => !before.has(entry.path) && entry.kind === row.kind && JSON.stringify(entry.values) === same);
      if (mounted.current) closeEditor(edit.key);
      if (moved.length === 1) setAlert(`cell:${cellId(moved[0].path, edit.mode)}`, alert);
      else setAlert("table", alert);
      return;
    }
    if (mounted.current) stopEdit(edit.key);
  };

  const addLayer = async (row: TokenRow, mode: string) => {
    const key = `cell:${cellId(row.path, mode)}`;
    setAlert(key, null);
    const result = await sendPlan(planAddLayer(row.path, mode));
    if (!result.ok) setAlert(key, alertOf(result));
  };

  const commitRename = async (path: string, text: string) => {
    const to = text.trim();
    if (!to || to === path) {
      refocus.current = `token-rename-${path}`;
      setRenaming(null);
      return;
    }
    setAlert(`row:${path}`, null);
    const gesture = renameBatch(path, to);
    const result = await send(gesture.batch, gesture.label);
    if (!result.ok) {
      setAlert(`row:${path}`, alertOf(result));
      return;
    }
    if (mounted.current) {
      setRenaming(null);
      openTokens(to);
    }
  };

  const remove = async (path: string) => {
    setAlert(`row:${path}`, null);
    const gesture = removeBatch(path);
    const result = await send(gesture.batch, gesture.label);
    if (!result.ok) setAlert(`row:${path}`, alertOf(result));
  };

  const submitAdd = async () => {
    const path = form.path.trim();
    if (!path) {
      setAlert("add", { message: "Enter a name like color.brand." });
      return;
    }
    const parsed = parseCell(form.kind, form.value);
    if ("error" in parsed) {
      setAlert("add", { message: parsed.error });
      return;
    }
    setAlert("add", null);
    const result = await sendPlan(planAddToken(path, form.kind, parsed.value));
    if (!result.ok) {
      setAlert("add", alertOf(result));
      return;
    }
    if (mounted.current) {
      setForm({ path: "", kind: form.kind, value: "" });
      openTokens(path);
    }
  };

  const columns = table.modes.length ? table.modes : [""];
  const shown = table.rows;
  const rowsByGroup = new Map<string, TokenRow[]>();
  for (const row of shown) rowsByGroup.set(row.group, [...(rowsByGroup.get(row.group) ?? []), row]);
  const sections: { group: string; rows: TokenRow[] }[] = [];
  for (const row of shown) if (!sections.some((entry) => entry.group === row.group)) sections.push({ group: row.group, rows: rowsByGroup.get(row.group) ?? [] });

  const renderCell = (row: TokenRow, mode: string) => {
    const id = cellId(row.path, mode);
    const value = row.values[mode];
    const alias = aliasOf(value);
    const active = editing?.key === id;
    const alert = alerts[`cell:${id}`];
    const resolved = alias ? resolveAlias(table, mode, value) : value;
    const swatch = row.kind === "color" && typeof resolved === "string" ? resolved : null;
    const multiline = row.kind === "typography" || row.kind === "shadow";
    return (
      <td key={mode} class="token-cell-box">
        {active && editing ? (
          <Editor
            testid={`token-input-${id}`}
            label={`${row.path} ${mode || "value"}`}
            value={editing.text}
            multiline={multiline}
            onInput={(text) => {
              setAlert(`cell:${id}`, null);
              setEditing({ ...editing, text });
            }}
            onCommit={() => void commitCell(editing, row)}
            onCancel={() => {
              setAlert(`cell:${id}`, null);
              stopEdit(id);
            }}
            onBlur={() => {
              if (editing.text === editing.original) setEditing(null);
            }}
          />
        ) : (
          <div class="token-cell-line">
            <button
              type="button"
              class="token-cell"
              data-testid={`token-cell-${id}`}
              data-kind={row.kind}
              aria-label={`Edit ${row.path}${mode ? ` in ${mode}` : ""}`}
              title={cellEditText(row.kind, value)}
              onClick={() => startEdit(row, mode)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === "F2") {
                  event.preventDefault();
                  startEdit(row, mode);
                }
              }}
            >
              {swatch && <span class="token-swatch" style={{ background: swatch }} />}
              {row.kind === "shadow" && !alias ? (
                <span class="token-layers" data-testid={`token-layers-${id}`}>
                  {layerCount(value)} {layerCount(value) === 1 ? "layer" : "layers"}
                </span>
              ) : alias ? (
                <span class="token-chip mono" data-testid={`token-alias-${id}`}>
                  {String(value)}
                </span>
              ) : (
                <span class="token-value mono">{summaryOf(row, value)}</span>
              )}
            </button>
            {row.kind === "shadow" && !alias && (
              <button type="button" class="ghost-icon small" data-testid={`token-add-layer-${id}`} title="Add a shadow layer" aria-label={`Add a layer to ${row.path}`} onClick={() => void addLayer(row, mode)}>
                <Icon name="plus" size={14} />
              </button>
            )}
          </div>
        )}
        {alert && <AlertLine alert={alert} testid={`token-alert-${id}`} />}
      </td>
    );
  };

  return (
    <div class="tokens-view" ref={root} data-testid="tokens-view">
      <div class="tokens-head">
        <div class="label">Tokens</div>
        <form
          class="token-add"
          data-testid="token-add"
          onSubmit={(event) => {
            event.preventDefault();
            void submitAdd();
          }}
        >
          <input
            class="token-add-path mono"
            data-testid="token-add-path"
            aria-label="New token name"
            placeholder="color.brand"
            spellcheck={false}
            value={form.path}
            onInput={(event) => {
              setAlert("add", null);
              const value = event.currentTarget.value;
              setForm((current) => ({ ...current, path: value }));
            }}
          />
          <span class="select"><select
            data-testid="token-add-type"
            aria-label="New token type"
            value={form.kind}
            onChange={(event) => { const value = event.currentTarget.value; setForm((current) => ({ ...current, kind: value })); }}
          >
            {TOKEN_KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {kind}
              </option>
            ))}
          </select></span>
          <input
            class="token-add-value mono"
            data-testid="token-add-value"
            aria-label="New token value"
            placeholder="value"
            spellcheck={false}
            value={form.value}
            onInput={(event) => {
              setAlert("add", null);
              const value = event.currentTarget.value;
              setForm((current) => ({ ...current, value }));
            }}
          />
          <button type="submit" class="token-add-submit" data-testid="token-add-submit">
            Add token
          </button>
        </form>
        {alerts.add && <AlertLine alert={alerts.add} testid="token-add-alert" />}
      </div>
      {shown.length === 0 ? (
        <>
          {alerts.table && <AlertLine alert={alerts.table} testid="token-table-alert" />}
          <div class="empty">No tokens yet. Add one above.</div>
        </>
      ) : (
        <table class="tokens-table" data-testid="tokens-table">
          <thead>
            <tr>
              <th scope="col">Token</th>
              <th scope="col">Type</th>
              {columns.map((mode) => (
                <th key={mode} scope="col" data-testid={`token-head-${mode || "value"}`}>
                  {mode || "value"}
                </th>
              ))}
              <th scope="col" class="token-actions-head">
                <span class="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {alerts.table && (
              <tr class="token-table-alert-row">
                <td colSpan={columns.length + 3}>
                  <AlertLine alert={alerts.table} testid="token-table-alert" />
                </td>
              </tr>
            )}
            {sections.map((section) => [
              <tr key={`g:${section.group}`} class="token-section" data-testid={`token-section-${section.group}`} aria-current={marked === section.group ? "true" : undefined}>
                <th colSpan={columns.length + 3} scope="colgroup">
                  {section.group || "(root)"}
                </th>
              </tr>,
              ...section.rows.map((row) => {
                const rowAlert = alerts[`row:${row.path}`];
                const renamingHere = renaming?.path === row.path;
                return (
                  <tr key={row.path} class="token-row" data-testid={`token-row-${row.path}`} aria-current={marked === row.path ? "true" : undefined}>
                    <th scope="row" class="token-name-cell">
                      {renamingHere && renaming ? (
                        <Editor
                          testid={`token-rename-input-${row.path}`}
                          label={`Rename ${row.path}`}
                          value={renaming.text}
                          multiline={false}
                          onInput={(text) => {
                            setAlert(`row:${row.path}`, null);
                            setRenaming({ path: row.path, text });
                          }}
                          onCommit={() => void commitRename(row.path, renaming.text)}
                          onCancel={() => {
                            refocus.current = `token-rename-${row.path}`;
                            setAlert(`row:${row.path}`, null);
                            setRenaming(null);
                          }}
                          onBlur={() => {
                            if (renaming.text === row.path) setRenaming(null);
                          }}
                        />
                      ) : (
                        <span class="token-name mono" data-testid={`token-name-${row.path}`}>
                          {row.path}
                        </span>
                      )}
                      {rowAlert &&
                        (rowAlert.references ? (
                          <AlertLine alert={rowAlert} testid="token-refs" list />
                        ) : (
                          <AlertLine alert={rowAlert} testid={`token-row-alert-${row.path}`} />
                        ))}
                    </th>
                    <td class="token-kind">{row.kind}</td>
                    {columns.map((mode) => renderCell(row, mode))}
                    <td class="token-actions">
                      <button
                        type="button"
                        class="ghost-icon small"
                        title="Rename"
                        data-testid={`token-rename-${row.path}`}
                        aria-label={`Rename ${row.path}`}
                        onClick={() => setRenaming({ path: row.path, text: row.path })}
                      >
                        <Icon name="pencil" size={14} />
                      </button>
                      <button type="button" class="ghost-icon small" title="Delete" data-testid={`token-delete-${row.path}`} aria-label={`Delete ${row.path}`} onClick={() => void remove(row.path)}>
                        <Icon name="trash" size={14} />
                      </button>
                    </td>
                  </tr>
                );
              }),
            ])}
          </tbody>
        </table>
      )}
    </div>
  );
}

export function TokenGroups() {
  void rendererRev.value;
  const table = readTokens(view().file("tokens.json"));
  const marked = viewDir.value;
  return (
    <section data-testid="token-groups-panel" class="token-groups">
      <div class="rows" role="list" aria-label="Token groups">
        {table.groups.length === 0 && <div class="empty">No tokens</div>}
        {table.groups.map((group) => (
          <button
            key={group.path}
            type="button"
            class={`token-group-row${marked === group.path ? " active" : ""}`}
            data-testid={`token-group-${group.path}`}
            style={{ paddingLeft: `${12 + group.depth * 12}px` }}
            onClick={() => openTokens(group.path)}
          >
            <span class="name mono">{group.name}</span>
            <span class="kind">{group.count}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
