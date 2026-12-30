import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { actionAvailable, NOT_AVAILABLE_HERE } from "../edit-target";
import { Icon } from "../icons";
import { selection } from "../store";
import { insertIcon, insertImage, insertSnippet, listSnippets, type SnippetInfo } from "../tools/instance";
import { insertPhoto } from "../tools/photo";
import { IconPicker } from "./IconPicker";
import { PhotoPicker } from "./PhotoPicker";
import { SnippetForm } from "./SnippetForm";
import "../tools/tools.css";

type Phase = { kind: "loading" } | { kind: "ready"; snippets: SnippetInfo[] } | { kind: "failed" };

export function InsertMenu() {
  const [open, setOpen] = useState(false);
  const [icons, setIcons] = useState(false);
  const [phase, setPhase] = useState<Phase>({ kind: "loading" });
  const [photos, setPhotos] = useState(false);
  const [form, setForm] = useState<SnippetInfo | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const current = selection.value;
  const allowed = current.screen !== null && actionAvailable({ screen: current.screen, node: current.node ?? "root", state: current.state }, "add");

  useEffect(() => {
    if (!open || phase.kind === "ready") return;
    const abort = new AbortController();
    listSnippets(abort.signal).then(
      (snippets) => setPhase({ kind: "ready", snippets }),
      () => {
        if (!abort.signal.aborted) setPhase({ kind: "failed" });
      },
    );
    return () => abort.abort();
  }, [open]);

  useLayoutEffect(() => {
    if (open) menu.current?.focus();
  }, [open]);

  useEffect(() => {
    if (!open && !icons) return;
    const outside = (event: PointerEvent) => {
      if (root.current && event.target instanceof Node && !root.current.contains(event.target)) {
        setOpen(false);
        setIcons(false);
      }
    };
    window.addEventListener("pointerdown", outside, true);
    return () => window.removeEventListener("pointerdown", outside, true);
  }, [open, icons]);

  const close = () => {
    setOpen(false);
    setIcons(false);
  };
  const left = useRef<string | null>(null);

  useLayoutEffect(() => {
    if (form || !left.current) return;
    root.current?.querySelector<HTMLElement>(`[data-testid="snippet-options-${left.current}"]`)?.focus();
    left.current = null;
  }, [form]);

  return (
    <div ref={root} class="tool-insert">
      <button
        ref={button}
        type="button"
        class="tool-btn"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={!allowed}
        title={allowed ? "Insert a snippet, an icon, a photo or an image placeholder" : NOT_AVAILABLE_HERE}
        data-testid="insert-button"
        onClick={() => {
          setIcons(false);
          setForm(null);
          setOpen(!open);
        }}
      >
        <Icon name="plus" size={14} />
        Insert
      </button>
      {open && form && (
        <SnippetForm
          snippet={form}
          onClose={() => {
            close();
            button.current?.focus();
          }}
          onBack={() => {
            left.current = form.name;
            setForm(null);
          }}
          onInsert={(params) => {
            close();
            void insertSnippet(form.name, params);
          }}
        />
      )}
      {open && !form && (
        <div
          ref={menu}
          tabIndex={-1}
          class="tool-popover"
          role="menu"
          aria-label="Insert"
          data-popover
          data-testid="insert-menu"
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              event.stopPropagation();
              close();
              button.current?.focus();
            }
          }}
        >
          <div class="tool-popover-head">Snippets</div>
          {phase.kind === "loading" && <div class="tool-popover-head">Loading snippets</div>}
          {phase.kind === "failed" && <div class="tool-popover-head">Could not load snippets</div>}
          {phase.kind === "ready" &&
            phase.snippets.map((snippet) => (
              <div class="snippet-row" role="none" key={snippet.name}>
                <button
                  type="button"
                  role="menuitem"
                  class="tool-menu-item"
                  data-testid={`insert-snippet-${snippet.name}`}
                  title={snippet.description}
                  onClick={() => {
                    close();
                    void insertSnippet(snippet.name);
                  }}
                >
                  <span class="mono">{snippet.name}</span>
                  <small>{snippet.description}</small>
                </button>
                {snippet.choices.length > 0 && (
                  <button type="button" role="menuitem" class="snippet-options" aria-label={`Options of ${snippet.name}`} title="Choose its platform and options first" data-testid={`snippet-options-${snippet.name}`} onClick={() => setForm(snippet)}>
                    <Icon name="ellipsis" size={14} />
                  </button>
                )}
              </div>
            ))}
          <div class="tool-popover-head">Other</div>
          <button
            type="button"
            role="menuitem"
            class="tool-menu-item with-icon"
            data-testid="insert-icon"
            onClick={() => {
              setOpen(false);
              setIcons(true);
            }}
          >
            <Icon name="star" size={14} />
            Icon
          </button>
          <button
            type="button"
            role="menuitem"
            class="tool-menu-item with-icon"
            data-testid="insert-photo"
            onClick={() => {
              close();
              setPhotos(true);
            }}
          >
            <Icon name="image" size={14} />
            Photo
          </button>
          <button
            type="button"
            role="menuitem"
            class="tool-menu-item with-icon"
            data-testid="insert-image"
            onClick={() => {
              close();
              void insertImage();
            }}
          >
            <Icon name="square" size={14} />
            Image placeholder
          </button>
        </div>
      )}
      {photos && (
        <PhotoPicker
          current={null}
          onClose={() => {
            setPhotos(false);
            button.current?.focus();
          }}
          onPick={(src) => {
            setPhotos(false);
            void insertPhoto(src);
          }}
        />
      )}
      {icons && (
        <div class="tool-popover-icon" onPointerDown={(event) => event.stopPropagation()} onClick={(event) => event.stopPropagation()}>
          <IconPicker
            current={null}
            onClose={close}
            onPick={(name) => {
              close();
              void insertIcon(name);
            }}
          />
        </div>
      )}
    </div>
  );
}
