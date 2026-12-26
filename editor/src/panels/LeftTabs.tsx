import { signal } from "@preact/signals";
import { useLayoutEffect } from "preact/hooks";
import { navigate, openTokens, view, viewDir } from "../store";
import { Components } from "./Components";
import { Layers } from "./Layers";
import { TokenGroups } from "./Tokens";
import "./components.css";

export type LeftTab = "layers" | "components" | "tokens";

export const leftTab = signal<LeftTab>("layers");

const TABS: { id: LeftTab; label: string }[] = [
  { id: "layers", label: "Layers" },
  { id: "components", label: "Components" },
  { id: "tokens", label: "Tokens" },
];

export function chooseTab(next: LeftTab): void {
  leftTab.value = next;
  if (next === "tokens") {
    if (view.value !== "tokens") openTokens(null);
    return;
  }
  if (next === "layers" && (view.value === "tokens" || view.value === "component")) navigate({ view: "screen", dir: null });
}

export function LeftTabs() {
  const tab = leftTab.value;
  const shown = view.value;
  void viewDir.value;

  useLayoutEffect(() => {
    if (shown === "tokens") leftTab.value = "tokens";
    else if (shown === "component") leftTab.value = "components";
    else if (shown === "screen") leftTab.value = "layers";
  }, [shown]);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    const at = TABS.findIndex((entry) => entry.id === tab);
    const next = TABS[(at + (event.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length];
    chooseTab(next.id);
    (event.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-testid="left-tab-${next.id}"]`)?.focus();
  };

  return (
    <section class="left-tabs" data-testid="left-tabs">
      <div class="left-tab-strip" role="tablist" aria-label="Layers, components and tokens" onKeyDown={onKeyDown}>
        {TABS.map((entry) => (
          <button
            key={entry.id}
            type="button"
            role="tab"
            class={`left-tab label${tab === entry.id ? " active" : ""}`}
            aria-selected={tab === entry.id}
            tabIndex={tab === entry.id ? 0 : -1}
            data-testid={`left-tab-${entry.id}`}
            onClick={() => chooseTab(entry.id)}
          >
            {entry.label}
          </button>
        ))}
      </div>
      <div class="left-tab-body" role="tabpanel">
        {tab === "layers" ? <Layers /> : tab === "components" ? <Components /> : <TokenGroups />}
      </div>
    </section>
  );
}
