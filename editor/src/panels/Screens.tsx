import { useEffect, useRef, useState } from "preact/hooks";
import { send, sendPlan, type SendResult, view } from "../ops";
import { renderer } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { refusedState } from "../state-overrides";
import { activity, navigate, project, select, selection, view as centre } from "../store";
import { parseFlows } from "./flows-model";
import {
  addScreenPlan,
  addStateOps,
  addStatePlan,
  goneState,
  referencedText,
  removeScreenOps,
  removeStateOps,
  renameScreenOps,
  startOps,
  startRef,
} from "./screens-edit";
import { latestActivityScreen, screenRows, stepRow, thumbnailKey } from "./screens-model";
import { createThumbCache } from "./thumbs";
import "./screens.css";

interface PanelError {
  at: string;
  message: string;
  hint: string | null;
  anyway: (() => Promise<SendResult>) | null;
}

function errorOf(
  result: Extract<SendResult, { ok: false }>,
  anyway: (() => Promise<SendResult>) | null,
  at: string,
  subject: { kind: "screen" | "state"; name: string },
): PanelError {
  const referenced = !result.conflict && result.code === "REFERENCED";
  if (referenced) {
    const details = "details" in result ? (result.details as { references?: unknown } | null) : null;
    const plain = referencedText(subject.kind, subject.name, details?.references, view().file("flows.json") as Record<string, unknown> | null);
    if (plain) return { at, message: plain.message, hint: plain.hint, anyway };
  }
  const hint = "hint" in result && result.hint ? result.hint : null;
  return { at, message: result.message, hint, anyway: referenced ? anyway : null };
}

function idFromChanged(changed: string[]): string | null {
  for (const path of changed) {
    const match = /^screens\/(.+)\.json$/.exec(path);
    if (match) return match[1];
  }
  return null;
}

const rendererSettled = (): boolean => rendererRev.value !== null && rendererRev.value === project.value?.projectRev;

export const thumbnails = createThumbCache(() => renderer, 0.25, rendererSettled);

export function Thumb(props: { screen: string; state: string | null; scale?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const painted = useRef<string | null>(null);
  const revision = rendererRev.value;
  const settled = rendererSettled();
  const files = project.value?.files;
  const key = files ? `${thumbnailKey({ files, screen: props.screen, state: props.state, assetRev: assetRev.value })}|${props.scale ?? ""}` : null;

  useEffect(() => {
    if (revision === null || key === null) return;
    if (!settled && painted.current === key) return;
    let live = true;
    void thumbnails.get(key, props).then((image) => {
      const canvas = ref.current;
      if (!live || !canvas || !image) return;
      canvas.width = image.width;
      canvas.height = image.height;
      canvas.style.background = image.backdrop;
      canvas.getContext("2d")?.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
      painted.current = settled ? key : null;
    });
    return () => {
      live = false;
    };
  }, [key, revision === null, settled]);

  return <canvas ref={ref} class="thumb" aria-hidden="true" />;
}

export function Screens() {
  const current = selection.value;
  const screens = project.value?.screens ?? {};
  const rows = screenRows(screens);
  const latest = latestActivityScreen(activity.value);
  const [preview, setPreview] = useState<{ screen: string; state: string | null; top: number; left: number } | null>(null);
  const [opened, setOpened] = useState<{ kind: "state" | "rename"; at: string } | null>(null);
  const [draft, setDraft] = useState("");
  const [held, setError] = useState<PanelError | null>(null);
  const tail = useRef<Promise<unknown>>(Promise.resolve());
  const field = useRef<HTMLInputElement>(null);
  const startAt = parseFlows(project.value?.flows).start;

  useEffect(() => {
    if (!selection.value.screen && rows.length) select({ screen: rows[0].screen, state: null, node: null });
  }, [current.screen, rows.length]);

  const key = `${current.screen}/${current.state}`;
  const error = held && held.at === key ? held : null;
  const form = opened && opened.at === key ? opened.kind : null;
  const setForm = (kind: "state" | "rename" | null) => setOpened(kind ? { kind, at: key } : null);

  useEffect(() => {
    if (form) field.current?.focus();
  }, [form]);

  const act = (call: () => Promise<SendResult>, done: (result: Extract<SendResult, { ok: true }>) => void, anyway: (() => Promise<SendResult>) | null = null) => {
    const subject = { kind: current.state !== null ? ("state" as const) : ("screen" as const), name: current.state ?? current.screen ?? "" };
    const at = key;
    const job = async () => {
      setError(null);
      const result = await call();
      if (result.ok) done(result);
      else setError(errorOf(result, anyway, at, subject));
    };
    tail.current = tail.current.then(job).catch(() => {});
    return tail.current;
  };

  const seen = useRef<Set<string>>(new Set());
  const pending = useRef<string | null>(null);
  const rowKey = rows.map((row) => `${row.screen}@${row.state ?? ""}`).join(",");
  useEffect(() => {
    const chosen = selection.value;
    const gone = goneState.value;
    for (const row of rows) if (row.state !== null) seen.current.add(`${row.screen}@${row.state}`);
    if (chosen.screen && chosen.state !== null) {
      const at = `${chosen.screen}@${chosen.state}`;
      if (rows.some((row) => row.screen === chosen.screen && row.state === chosen.state)) {
        if (pending.current === at) pending.current = null;
      } else if (pending.current !== at && project.value?.screens?.[chosen.screen]) {
        const refusal = refusedState.value;
        const refused = refusal !== null && refusal.screen === chosen.screen && refusal.state === chosen.state;
        refusedState.value = null;
        const left = { screen: chosen.screen, state: chosen.state, refused };
        goneState.value = refused || seen.current.has(at) ? left : { ...left, never: true };
        select({ screen: chosen.screen, state: null, node: null });
        return;
      }
    }
    if (gone && (chosen.screen !== gone.screen || chosen.state !== null || chosen.node !== null)) goneState.value = null;
  }, [current.screen, current.state, current.node, rowKey]);

  const addScreen = () => {
    const plan = addScreenPlan();
    const outcome = plan(view());
    const planned = "batch" in outcome ? ((outcome.batch[0]?.id as string | undefined) ?? null) : null;
    void act(
      () => sendPlan(plan),
      (result) => {
        const id = idFromChanged(result.changed) ?? planned;
        if (id) select({ screen: id, state: null, node: null });
      },
    );
  };

  const submitState = () => {
    if (!current.screen) return;
    const screen = current.screen;
    const typed = draft.trim();
    const finish = (name: string | null) => {
      setForm(null);
      setDraft("");
      if (name) {
        pending.current = `${screen}@${name}`;
        select({ screen, state: name, node: null });
      }
    };
    if (typed) {
      void act(() => send(addStateOps(screen, typed), `add state ${typed} to ${screen}`), () => finish(typed));
      return;
    }
    const plan = addStatePlan(screen);
    const outcome = plan(view());
    const planned = "batch" in outcome ? ((outcome.batch[0]?.state as string | undefined) ?? null) : null;
    void act(() => sendPlan(plan), () => finish(planned));
  };

  const submitRename = () => {
    if (!current.screen) return;
    const from = current.screen;
    const to = draft.trim();
    if (!to || to === from) {
      setForm(null);
      return;
    }
    void act(
      () => send(renameScreenOps(from, to), `rename screen ${from} to ${to}`),
      () => {
        setForm(null);
        select({ screen: to, state: null, node: null });
      },
    );
  };

  const remove = () => {
    if (!current.screen) return;
    const screen = current.screen;
    const state = current.state;
    if (state !== null) {
      void act(
        () => send(removeStateOps(screen, state, false), `delete state ${state} of ${screen}`),
        () => select({ screen, state: null, node: null }),
        () => send(removeStateOps(screen, state, true), `delete state ${state} and its links`),
      );
      return;
    }
    const ids = rows.filter((row) => row.state === null).map((row) => row.screen);
    const at = ids.indexOf(screen);
    const neighbour = ids[at + 1] ?? ids[at - 1] ?? null;
    void act(
      () => send(removeScreenOps(screen, false), `delete screen ${screen}`),
      () => select({ screen: neighbour, state: null, node: null }),
      () => send(removeScreenOps(screen, true), `delete screen ${screen} and its links`),
    );
  };

  const removeAnyway = () => {
    const anyway = error?.anyway;
    if (!anyway) return;
    const screen = current.screen;
    const state = current.state;
    const ids = rows.filter((row) => row.state === null).map((row) => row.screen);
    const at = screen ? ids.indexOf(screen) : -1;
    const neighbour = state === null ? (ids[at + 1] ?? ids[at - 1] ?? null) : screen;
    void act(anyway, () => select({ screen: neighbour, state: null, node: null }));
  };

  const startHere = () => {
    if (!current.screen) return;
    const ref = startRef(current.screen, current.state);
    void act(() => send(startOps(current.screen as string, current.state), `start the flow at ${ref}`), () => {});
  };

  const openForm = (kind: "state" | "rename") => {
    setError(null);
    setDraft(kind === "rename" ? (current.screen ?? "") : "");
    setForm(form === kind ? null : kind);
  };

  const choose = (screen: string, state: string | null) => {
    if (centre.value === "tokens" || centre.value === "component") navigate({ view: "screen", dir: null });
    if (state === null) {
      if (current.screen !== screen || current.state !== null) select({ screen, state: null, node: null });
    } else {
      select({ screen, state, node: null });
    }
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const next = stepRow(rows, current, event.key === "ArrowDown" ? 1 : -1);
    if (next) choose(next.screen, next.state);
  };

  return (
    <section data-testid="screens-panel">
      <div class="panel-head label">Screens</div>
      {error && (
        <div class="screens-error" role="alert" data-testid="screens-error">
          <span aria-hidden="true">{"\u2715 "}</span>
          <span class="screens-error-message">{error.message}</span>
          {error.hint && <span class="screens-error-hint">{error.hint}</span>}
          {error.anyway && (
            <button type="button" class="text-button" data-testid="screens-remove-anyway" onClick={removeAnyway}>
              Remove anyway
            </button>
          )}
        </div>
      )}
      <div class="rows" role="listbox" tabIndex={0} aria-label="Screens" onKeyDown={onKeyDown}>
        {rows.length === 0 && <div class="empty">No screens</div>}
        {rows.map((row) => {
          const active = current.screen === row.screen && current.state === row.state;
          const name = row.state === null ? row.screen : `${row.screen}@${row.state}`;
          return (
            <div
              key={name}
              role="option"
              aria-selected={active}
              class={`screen-row${row.state === null ? "" : " nested"}${active ? " active" : ""}`}
              data-testid={row.state === null ? `screen-${row.screen}` : `state-${name}`}
              onClick={() => choose(row.screen, row.state)}
              onMouseEnter={(event) => {
                const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
                setPreview({ screen: row.screen, state: row.state, top: box.top, left: box.right + 8 });
              }}
              onMouseLeave={() => setPreview(null)}
            >
              <span class="name mono">{row.state === null ? row.screen : `@${row.state}`}</span>
              {row.state === null && latest === row.screen && <span class="latest-dot" data-testid="latest-dot" title="Latest activity" />}
              {startAt === startRef(row.screen, row.state) && (
                <span class="start-tag label" data-testid="start-tag" title="The flow starts here">
                  start
                </span>
              )}
            </div>
          );
        })}
      </div>
      <div class="screens-actions" role="toolbar" aria-label="Screen actions">
        <button type="button" class="text-button" data-testid="screens-add-screen" onClick={addScreen}>
          Add screen
        </button>
        <button type="button" class="text-button" data-testid="screens-add-state" disabled={!current.screen} aria-expanded={form === "state"} onClick={() => openForm("state")}>
          Add state
        </button>
        <button type="button" class="text-button" data-testid="screens-rename" disabled={!current.screen} aria-expanded={form === "rename"} onClick={() => openForm("rename")}>
          Rename
        </button>
        <button
          type="button"
          class="text-button"
          data-testid="screens-delete"
          disabled={!current.screen}
          aria-label={current.state !== null ? `Delete state ${current.state}` : `Delete screen ${current.screen ?? ""}`}
          onClick={remove}
        >
          Delete
        </button>
        <button type="button" class="text-button" data-testid="screens-start" disabled={!current.screen} onClick={startHere}>
          Start here
        </button>
      </div>
      {form && (
        <form
          class="screens-form"
          data-testid="screens-form"
          onSubmit={(event) => {
            event.preventDefault();
            if (form === "state") submitState();
            else submitRename();
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              setForm(null);
            } else if (event.key === "Enter") {
              event.preventDefault();
              if (form === "state") submitState();
              else submitRename();
            }
          }}
        >
          <input
            ref={field}
            type="text"
            autocomplete="off"
            spellcheck={false}
            class="mono"
            value={draft}
            aria-label={form === "state" ? "State name" : "New screen id"}
            placeholder={form === "state" ? "state name, empty for the next free one" : "screen id"}
            data-testid={form === "state" ? "screens-state-name" : "screens-rename-input"}
            onInput={(event) => setDraft(event.currentTarget.value)}
          />
          <button type="submit" class="text-button" data-testid={form === "state" ? "screens-state-submit" : "screens-rename-submit"}>
            {form === "state" ? "Add" : "Rename"}
          </button>
        </form>
      )}
      {preview && (
        <div class="thumb-popover" data-testid="thumb-popover" style={{ top: `${preview.top}px`, left: `${preview.left}px` }}>
          <Thumb screen={preview.screen} state={preview.state} />
        </div>
      )}
    </section>
  );
}
