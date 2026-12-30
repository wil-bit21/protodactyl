import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Icon, type IconName } from "../icons";

export interface MenuItem {
  id: string;
  label: string;
  icon: IconName;
  hint?: string;
  disabled?: boolean;
  danger?: boolean;
  apart?: boolean;
  run: () => void;
}

interface OpenMenu {
  x: number;
  y: number;
  label: string;
  items: MenuItem[];
  back: HTMLElement | null;
}

const EDGE = 8;

const menu = signal<OpenMenu | null>(null);

export function openMenu(at: { x: number; y: number }, label: string, items: MenuItem[]): void {
  if (!items.length) return;
  const active = document.activeElement;
  menu.value = { ...at, label, items, back: active instanceof HTMLElement && active !== document.body ? active : null };
}

export function closeMenu(): void {
  menu.value = null;
}

export function ContextMenu() {
  const shown = menu.value;
  const root = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const element = root.current;
    if (!shown || !element) {
      setPlace(null);
      return;
    }
    const left = Math.max(EDGE, Math.min(shown.x, window.innerWidth - element.offsetWidth - EDGE));
    const top = Math.max(EDGE, Math.min(shown.y, window.innerHeight - element.offsetHeight - EDGE));
    setPlace({ left, top });
    element.focus();
  }, [shown]);

  useEffect(() => {
    if (!shown) return;
    const outside = (event: Event) => {
      if (!(event.target instanceof Node && root.current?.contains(event.target))) closeMenu();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("wheel", outside, true);
    window.addEventListener("resize", closeMenu);
    window.addEventListener("blur", closeMenu);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("wheel", outside, true);
      window.removeEventListener("resize", closeMenu);
      window.removeEventListener("blur", closeMenu);
    };
  }, [shown]);

  if (!shown) return null;

  const giveBack = () => {
    closeMenu();
    if (shown.back?.isConnected) shown.back.focus();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      giveBack();
      return;
    }
    const step = { ArrowDown: 1, ArrowUp: -1, Home: 0, End: 0 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    const items = [...(root.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
    if (!items.length) return;
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.key === "Home" ? 0 : event.key === "End" ? items.length - 1 : at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length;
    items[next].focus();
  };

  return (
    <div
      ref={root}
      class="context-menu"
      role="menu"
      aria-label={shown.label}
      tabIndex={-1}
      data-popover
      data-testid="context-menu"
      style={{ left: `${place?.left ?? shown.x}px`, top: `${place?.top ?? shown.y}px`, opacity: place ? undefined : 0 }}
      onKeyDown={onKeyDown}
      onContextMenu={(event) => event.preventDefault()}
    >
      {shown.items.map((item) => (
        <button
          key={item.id}
          type="button"
          role="menuitem"
          tabIndex={-1}
          class={`context-item${item.danger ? " danger" : ""}${item.apart ? " apart" : ""}`}
          disabled={item.disabled}
          data-testid={`menu-${item.id}`}
          onClick={() => {
            giveBack();
            item.run();
          }}
        >
          <Icon name={item.icon} size={14} />
          <span class="context-label">{item.label}</span>
          {item.hint && <span class="context-hint">{item.hint}</span>}
        </button>
      ))}
    </div>
  );
}
