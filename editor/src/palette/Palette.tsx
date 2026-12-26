import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { getApiJson } from "../api";
import { COVERED_BY_COMMAND, goToScreenActions, paletteActions, registerEditorActions, sourcedActions, type PaletteAction } from "./actions";
import { behaviourOf, keywordsOf, prepare, EDITOR_COMMANDS, type Behaviour, type CliCommand } from "./commands";
import { CommandForm, execute } from "./forms";
import { rank } from "./fuzzy";
import { pushRecent, recentIds } from "./recent";
import { project } from "../store";
import "./palette.css";

export const paletteOpen = signal(false);
const focusTick = signal(0);

let returnFocus: HTMLElement | null = null;

export function openPalette(): void {
  if (!paletteOpen.value) {
    const active = document.activeElement;
    returnFocus = active instanceof HTMLElement && active !== document.body ? active : null;
  }
  paletteOpen.value = true;
  focusTick.value += 1;
}

export function closePalette(): void {
  if (!paletteOpen.value) return;
  paletteOpen.value = false;
  const target = returnFocus;
  returnFocus = null;
  if (target?.isConnected) target.focus();
}

export function installPaletteKeys(target: Window | Document = window): () => void {
  const listener = (event: Event) => {
    const key = event as KeyboardEvent;
    if (key.altKey || key.shiftKey || !(key.ctrlKey || key.metaKey)) return;
    if (key.key.toLowerCase() !== "k") return;
    key.preventDefault();
    openPalette();
  };
  target.addEventListener("keydown", listener, true);
  return () => target.removeEventListener("keydown", listener, true);
}

interface Entry {
  id: string;
  title: string;
  keywords: string[];
  tag: string;
  detail: string;
  shortcut?: string;
  action?: PaletteAction;
  command?: CliCommand;
}

const TAGS: Record<Behaviour, string> = { form: "form", history: "edit", editor: "view", terminal: "terminal" };

export function entriesFor(commands: CliCommand[], actions: PaletteAction[]): Entry[] {
  const named = new Set(commands.map((command) => command.name));
  const fromActions = actions
    .filter((action) => !(action.id in COVERED_BY_COMMAND && named.has(COVERED_BY_COMMAND[action.id])))
    .map((action) => ({
    id: `action:${action.id}`,
    title: action.title,
    keywords: [action.group, ...(action.keywords ?? [])],
    tag: action.group,
    detail: "",
    shortcut: action.shortcut,
    action,
  }));
  const fromCommands = commands.map((command) => ({
    id: `cli:${command.name}`,
    title: command.name,
    keywords: [...keywordsOf(command), command.about],
    tag: TAGS[behaviourOf(command)],
    detail: command.about,
    command,
  }));
  return [...fromActions, ...fromCommands];
}

const FOCUSABLE = "input, select, textarea, button:not(:disabled)";

function trap(event: KeyboardEvent, root: HTMLElement | null): void {
  if (event.key !== "Tab" || !root) return;
  const items = [...root.querySelectorAll<HTMLElement>(FOCUSABLE)];
  if (!items.length) return;
  const first = items[0];
  const last = items[items.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

type Stage = { kind: "list" } | { kind: "form"; command: CliCommand };

async function defaultLoad(): Promise<CliCommand[]> {
  const body = await getApiJson<unknown>("/api/commands");
  if (!Array.isArray(body)) throw new Error("the server sent no list");
  return body as CliCommand[];
}

export function Palette(props: { loadCommands?: () => Promise<CliCommand[]> }) {
  const open = paletteOpen.value;
  const tick = focusTick.value;
  const load = props.loadCommands ?? defaultLoad;
  const [commands, setCommands] = useState<CliCommand[] | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const [stage, setStage] = useState<Stage>({ kind: "list" });
  const [recent, setRecent] = useState<string[]>([]);
  const dialog = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => registerEditorActions(), []);

  useLayoutEffect(() => {
    if (!open) return;
    setQuery("");
    setIndex(0);
    setStage({ kind: "list" });
    setRecent(recentIds());
    if (commands && !notice) return;
    let current = true;
    load().then(
      (list) => {
        if (!current) return;
        setCommands(list);
        setNotice(null);
      },
      (error) => {
        if (!current) return;
        setCommands([]);
        setNotice(`couldn't load the CLI commands: ${error instanceof Error ? error.message : String(error)}`);
      },
    );
    return () => {
      current = false;
    };
  }, [open]);

  useLayoutEffect(() => {
    if (!open) return;
    const root = dialog.current;
    if (stage.kind === "list") input.current?.focus();
    else root?.querySelector<HTMLElement>("input, select, textarea")?.focus();
  }, [open, stage.kind, tick]);

  const files = open ? project.value?.files : undefined;
  const sourced = useMemo(() => (open ? sourcedActions() : []), [open, files]);
  const screenIds = Object.keys(project.value?.screens ?? {}).join("|");
  const entries = useMemo(() => {
    if (!open) return [];
    const wanted = sourced.filter((action) => query.trim() !== "" || recent.includes(`action:${action.id}`));
    const actions = [...paletteActions(), ...goToScreenActions(), ...wanted].filter((action) => !action.enabled || action.enabled());
    return rank(entriesFor(commands ?? [], actions), query, recent);
  }, [open, commands, query, recent, screenIds, sourced]);

  useLayoutEffect(() => {
    if (!open) return;
    const guard = (event: KeyboardEvent) => {
      const root = dialog.current;
      if (!root || root.contains(event.target as Node | null)) return;
      event.stopPropagation();
      event.preventDefault();
      if (event.key === "Escape") closePalette();
      else root.querySelector<HTMLElement>("input, select, textarea")?.focus();
    };
    window.addEventListener("keydown", guard, true);
    return () => window.removeEventListener("keydown", guard, true);
  }, [open]);

  useEffect(() => {
    const row = dialog.current?.querySelector('[aria-selected="true"]') as HTMLElement | null;
    row?.scrollIntoView?.({ block: "nearest" });
  }, [index, entries]);

  if (!open) return null;

  const chosen = Math.min(index, Math.max(entries.length - 1, 0));

  const choose = (entry: Entry) => {
    pushRecent(entry.id);
    if (entry.action) {
      const action = entry.action;
      closePalette();
      void action.run();
      return;
    }
    const command = entry.command;
    if (!command) return;
    const behaviour = behaviourOf(command);
    if (behaviour === "history") {
      closePalette();
      const prepared = prepare(command, {});
      if (prepared.ok) void execute(prepared.run);
    } else if (behaviour === "editor") {
      closePalette();
      void paletteActions()
        .find((action) => action.id === EDITOR_COMMANDS[command.name])
        ?.run();
    } else {
      setStage({ kind: "form", command });
    }
  };

  const onInputKey = (event: KeyboardEvent) => {
    if (event.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!entries.length) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setIndex((chosen + step + entries.length) % entries.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const entry = entries[chosen];
      if (entry) choose(entry);
    }
  };

  const onRootKey = (event: KeyboardEvent) => {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      closePalette();
    } else if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "k") {
      event.preventDefault();
      focusTick.value += 1;
    } else {
      trap(event, dialog.current);
    }
  };

  return (
    <div
      class="palette-scrim"
      data-testid="palette-scrim"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) closePalette();
      }}
    >
      <div class="palette" role="dialog" aria-modal="true" aria-label="Command palette" data-testid="palette-dialog" ref={dialog} onKeyDown={onRootKey}>
        {stage.kind === "list" ? (
          <>
            <input
              ref={input}
              class="palette-input"
              data-testid="palette-input"
              role="combobox"
              aria-expanded={true}
              aria-controls="palette-list"
              aria-activedescendant={entries[chosen] ? `palette-item-${chosen}` : undefined}
              aria-label="Search commands"
              placeholder="Type a command or an action"
              spellcheck={false}
              autocomplete="off"
              value={query}
              onInput={(event) => {
                setQuery((event.currentTarget as HTMLInputElement).value);
                setIndex(0);
              }}
              onKeyDown={onInputKey}
            />
            {notice && (
              <div class="palette-notice" role="status" data-testid="palette-notice">
                {notice}
              </div>
            )}
            <div class="palette-list" id="palette-list" role="listbox" data-testid="palette-list">
              {entries.map((entry, position) => (
                <div
                  key={entry.id}
                  id={`palette-item-${position}`}
                  role="option"
                  class={position === chosen ? "palette-item selected" : "palette-item"}
                  aria-selected={position === chosen}
                  data-testid="palette-item"
                  data-id={entry.id}
                  onMouseMove={() => position !== chosen && setIndex(position)}
                  onClick={() => choose(entry)}
                >
                  <span class={entry.command ? "palette-title mono" : "palette-title"}>{entry.title}</span>
                  {entry.detail && <span class="palette-detail">{entry.detail}</span>}
                  {entry.shortcut && <kbd class="palette-shortcut">{entry.shortcut}</kbd>}
                  <span class="palette-tag">{entry.tag}</span>
                </div>
              ))}
              {entries.length === 0 && <div class="palette-empty">No command matches</div>}
            </div>
          </>
        ) : (
          <CommandForm key={stage.command.name} command={stage.command} onDone={closePalette} onBack={() => setStage({ kind: "list" })} />
        )}
      </div>
    </div>
  );
}
