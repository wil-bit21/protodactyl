import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import { getIcons, namedIcons, type IconHit } from "../api";
import { trapTab } from "./picker-keys";

export const ICON_DEBOUNCE_MS = 200;
export const ICON_TIMEOUT_MS = 8000;
export const ICON_PAGE = 40;

export const COMMON_ICONS = [
  "house",
  "search",
  "user",
  "settings",
  "heart",
  "star",
  "bell",
  "menu",
  "check",
  "plus",
  "x",
  "chevron-right",
  "chevron-down",
  "arrow-left",
  "arrow-right",
  "mail",
  "phone",
  "camera",
  "image",
  "calendar",
  "clock",
  "pencil",
  "share-2",
  "shopping-cart",
  "lock",
  "eye",
  "bookmark",
  "map-pin",
  "message-circle",
  "download",
  "upload",
  "info",
  "log-out",
];

const FIRST_PAGE: IconHit[] = COMMON_ICONS.map((name) => ({ name, tags: [] }));

let commonDrawn: Promise<IconHit[]> | null = null;

function drawnCommon(): Promise<IconHit[]> {
  commonDrawn ??= namedIcons(COMMON_ICONS).catch((error) => {
    commonDrawn = null;
    throw error;
  });
  return commonDrawn;
}

export function Drawing(props: { svg?: string }) {
  return <span class="icon-drawing" aria-hidden="true" dangerouslySetInnerHTML={{ __html: props.svg ?? "" }} />;
}

type Phase = { kind: "first" } | { kind: "loading" } | { kind: "ready"; query: string; results: IconHit[] } | { kind: "failed"; message: string };

export interface IconPickerProps {
  current: string | null;
  onPick: (name: string) => void;
  onClose: () => void;
  search?: (query: string, limit: number, signal: AbortSignal) => Promise<IconHit[]>;
}

function noteOf(hit: IconHit): string {
  if (hit.via) return `via ${hit.via}`;
  return hit.tags.slice(0, 3).join(", ");
}

export function IconPicker(props: IconPickerProps) {
  const [query, setQuery] = useState("");
  const [phase, setPhase] = useState<Phase>({ kind: "first" });
  const [active, setActive] = useState(0);
  const [common, setCommon] = useState<IconHit[]>(FIRST_PAGE);
  const root = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const latest = useRef(0);
  const controller = useRef<AbortController | null>(null);
  const searchRef = useRef(props.search);
  searchRef.current = props.search;
  const id = useId();

  const items = phase.kind === "first" ? common : phase.kind === "ready" ? phase.results : [];
  const activeIndex = Math.min(active, Math.max(0, items.length - 1));

  useLayoutEffect(() => {
    input.current?.focus();
  }, []);

  useEffect(() => {
    let live = true;
    drawnCommon().then(
      (drawn) => {
        const found = new Map(drawn.map((hit) => [hit.name, hit.svg]));
        if (live) setCommon(FIRST_PAGE.map((hit) => ({ ...hit, svg: found.get(hit.name) })));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, []);

  useLayoutEffect(() => {
    const option = root.current?.querySelector<HTMLElement>(`[id="${id}-${activeIndex}"]`);
    option?.scrollIntoView?.({ block: "nearest" });
  }, [activeIndex, items.length, phase.kind]);

  useEffect(() => {
    latest.current += 1;
    const mine = latest.current;
    controller.current?.abort();
    controller.current = null;
    const text = query.trim();
    setActive(0);
    if (text === "") {
      setPhase({ kind: "first" });
      return;
    }
    setPhase({ kind: "loading" });
    let expire: ReturnType<typeof setTimeout> | null = null;
    const timer = setTimeout(() => {
      const abort = new AbortController();
      controller.current = abort;
      expire = setTimeout(() => abort.abort(), ICON_TIMEOUT_MS);
      const run = searchRef.current ?? getIcons;
      run(text, ICON_PAGE, abort.signal).then(
        (results) => {
          if (latest.current !== mine) return;
          setPhase({ kind: "ready", query: text, results });
        },
        () => {
          if (latest.current !== mine) return;
          setPhase({ kind: "failed", message: abort.signal.aborted ? "The icon search took too long. Try again." : "Could not load icons. Try again." });
        },
      ).finally(() => {
        if (expire !== null) clearTimeout(expire);
      });
    }, ICON_DEBOUNCE_MS);
    return () => {
      clearTimeout(timer);
      if (expire !== null) clearTimeout(expire);
    };
  }, [query]);

  useEffect(
    () => () => {
      latest.current += 1;
      controller.current?.abort();
    },
    [],
  );

  const pick = (hit: IconHit | undefined) => {
    if (hit) props.onPick(hit.name);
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
      setActive(Math.min(items.length - 1, activeIndex + 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive(Math.max(0, activeIndex - 1));
    } else if (event.key === "Home") {
      event.preventDefault();
      setActive(0);
    } else if (event.key === "End") {
      event.preventDefault();
      setActive(Math.max(0, items.length - 1));
    } else if (event.key === "Enter") {
      event.preventDefault();
      pick(items[activeIndex]);
    }
  };

  const status = (() => {
    if (phase.kind === "loading") return "Searching\u2026";
    if (phase.kind === "failed") return phase.message;
    if (phase.kind === "ready") {
      if (!phase.results.length) return `No icon matches "${phase.query}". Try a simpler word, such as home or arrow.`;
      return phase.results.length === 1 ? "1 icon" : `${phase.results.length} icons`;
    }
    return "Common icons. Type a name or a topic to search.";
  })();

  return (
    <div ref={root} class="token-picker icon-picker" role="dialog" aria-label="Choose an icon" data-testid="icon-picker" onKeyDown={onKeyDown}>
      <input
        ref={input}
        class="mono"
        type="text"
        role="combobox"
        aria-label="Search icons"
        aria-expanded="true"
        aria-controls={`${id}-list`}
        aria-activedescendant={items.length ? `${id}-${activeIndex}` : undefined}
        autocomplete="off"
        spellcheck={false}
        placeholder="Search icons"
        data-testid="icon-filter"
        value={query}
        onInput={(event) => setQuery(event.currentTarget.value)}
      />
      <div class={`icon-status${phase.kind === "failed" ? " failed" : ""}`} role="status" data-testid="icon-status">
        {status}
      </div>
      <ul id={`${id}-list`} role="listbox" aria-label="Icons" class="token-list">
        {items.map((hit, index) => (
          <li
            key={hit.name}
            id={`${id}-${index}`}
            role="option"
            aria-selected={index === activeIndex}
            class={`token-option${index === activeIndex ? " active" : ""}${hit.name === props.current ? " current" : ""}`}
            data-testid="icon-option"
            data-icon={hit.name}
            title={hit.tags.length ? hit.tags.join(", ") : hit.name}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => pick(hit)}
          >
            <Drawing svg={hit.svg} />
            <span class="token-path mono">{hit.name}</span>
            <span class="token-value">{noteOf(hit)}</span>
          </li>
        ))}
      </ul>
      <button type="button" class="token-detach" data-testid="icon-close" onClick={props.onClose}>
        Close
      </button>
    </div>
  );
}
