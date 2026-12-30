import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import { photos, type PhotoHit, type PhotoPage } from "../api";
import { Icon } from "../icons";
import { useHeldFocus } from "./dialog-focus";
import { trapTab } from "./picker-keys";
import "./photos.css";

export const PHOTO_DEBOUNCE_MS = 200;
const COLUMNS = 4;

type Phase = { kind: "loading" } | { kind: "ready"; query: string; category: string } | { kind: "failed" };

export interface PhotoPickerProps {
  current: string | null;
  onPick: (src: string) => void;
  onClose: () => void;
  load?: (query: { q: string; category: string }, signal: AbortSignal) => Promise<PhotoPage>;
}

function titled(name: string): string {
  return name.charAt(0).toUpperCase() + name.slice(1);
}

function creditOf(hit: PhotoHit): string {
  return [hit.title, hit.author, hit.licence].filter(Boolean).join(" \u00b7 ");
}

export function PhotoPicker(props: PhotoPickerProps) {
  const [text, setText] = useState("");
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [page, setPage] = useState<PhotoPage>({ categories: [], results: [] });
  const [phase, setPhase] = useState<Phase>({ kind: "loading" });
  const [attempt, setAttempt] = useState(0);
  const [named, setNamed] = useState<PhotoHit | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const loadRef = useRef(props.load ?? photos);
  loadRef.current = props.load ?? photos;
  const id = useId();

  useLayoutEffect(() => {
    const before = document.activeElement;
    search.current?.focus();
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);

  useHeldFocus(root);

  useEffect(() => {
    const timer = setTimeout(() => setQuery(text.trim()), PHOTO_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [text]);

  useEffect(() => {
    const abort = new AbortController();
    setPhase({ kind: "loading" });
    loadRef.current({ q: query, category }, abort.signal).then(
      (found) => {
        if (abort.signal.aborted) return;
        setPage(found);
        setNamed(null);
        setPhase({ kind: "ready", query, category });
      },
      () => {
        if (!abort.signal.aborted) setPhase({ kind: "failed" });
      },
    );
    return () => abort.abort();
  }, [query, category, attempt]);

  const tiles = () => [...(root.current?.querySelectorAll<HTMLElement>("[data-photo]") ?? [])];

  const onKeyDown = (event: KeyboardEvent) => {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      props.onClose();
      return;
    }
    if (event.key === "Tab") {
      trapTab(event, root.current);
      return;
    }
    const all = tiles();
    const at = all.indexOf(event.target as HTMLElement);
    if (at === -1) {
      if (event.target === search.current && event.key === "ArrowDown" && all.length) {
        event.preventDefault();
        all[0].focus();
      }
      return;
    }
    const next: Record<string, number> = {
      ArrowLeft: at - 1,
      ArrowRight: at + 1,
      ArrowUp: at - COLUMNS,
      ArrowDown: at + COLUMNS,
      Home: 0,
      End: all.length - 1,
    };
    if (!(event.key in next)) return;
    event.preventDefault();
    if (event.key === "ArrowUp" && next.ArrowUp < 0) search.current?.focus();
    else all[next[event.key]]?.focus();
  };

  const total = page.categories.reduce((sum, entry) => sum + entry.count, 0);
  const status = (() => {
    if (phase.kind === "loading") return "Loading\u2026";
    if (phase.kind === "failed") return "Could not load photos.";
    if (!page.results.length && phase.category) return `No photo matches "${phase.query}" in ${titled(phase.category)}. Choose all categories, or try one plain word, such as noodles, sofa or street.`;
    if (!page.results.length) return `No photo matches "${phase.query}". Try one plain word, such as noodles, sofa or street.`;
    return page.results.length === 1 ? "1 photo" : `${page.results.length} photos`;
  })();
  const stop = (event: Event) => event.stopPropagation();

  return (
    <div
      class="photo-scrim"
      data-testid="photo-picker-scrim"
      onPointerDown={stop}
      onWheel={stop}
      onDblClick={stop}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) event.preventDefault();
      }}
      onClick={(event) => {
        event.stopPropagation();
        if (event.target === event.currentTarget) props.onClose();
      }}
    >
      <div ref={root} class="photo-picker" tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby={`${id}-title`} data-testid="photo-picker" onKeyDown={onKeyDown}>
        <div class="photo-head">
          <h2 id={`${id}-title`}>Choose a photo</h2>
          <button type="button" aria-label="Close" data-testid="photo-picker-close" onClick={props.onClose}>
            <Icon name="x" size={14} />
          </button>
        </div>
        <div class="photo-controls">
          <input
            ref={search}
            type="text"
            aria-label="Search photos"
            placeholder="Search photos"
            autocomplete="off"
            spellcheck={false}
            data-testid="photo-picker-search"
            value={text}
            onInput={(event) => setText(event.currentTarget.value)}
          />
          <span class="select">
            <select aria-label="Category" data-testid="photo-picker-category" value={category} onChange={(event) => setCategory(event.currentTarget.value)}>
              <option value="">{`All categories (${total})`}</option>
              {page.categories.map((entry) => (
                <option key={entry.name} value={entry.name}>
                  {`${titled(entry.name)} (${entry.count})`}
                </option>
              ))}
            </select>
          </span>
        </div>
        <div class={`photo-status${phase.kind === "failed" ? " failed" : ""}`} role="status" data-testid="photo-picker-status">
          {status}
          {phase.kind === "failed" && (
            <button type="button" data-testid="photo-picker-retry" onClick={() => setAttempt(attempt + 1)}>
              Try again
            </button>
          )}
        </div>
        <div class="photo-grid" role="group" aria-label="Photos">
          {phase.kind !== "failed" &&
            page.results.map((hit) => (
              <button
                key={hit.id}
                type="button"
                class="photo-tile"
                title={hit.title}
                aria-current={hit.id === props.current ? "true" : undefined}
                data-photo={hit.id}
                data-testid={`photo-tile-${hit.id}`}
                onPointerEnter={() => setNamed(hit)}
                onFocus={() => setNamed(hit)}
                onClick={() => props.onPick(`photo:${hit.id}`)}
              >
                <img src={hit.url} alt={hit.title} loading="lazy" draggable={false} />
              </button>
            ))}
        </div>
        <div class="photo-foot">
          <span data-testid="photo-picker-credit">{named ? creditOf(named) : "Point at a photo to see its author"}</span>
          <span data-testid="photo-picker-licence">All photos are public domain (CC0)</span>
        </div>
      </div>
    </div>
  );
}
