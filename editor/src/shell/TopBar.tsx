import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { Palette, installPaletteKeys, openPalette } from "../palette/Palette";
import { Icon, type IconName } from "../icons";
import { navigate, openScreen, project, select, selection, view } from "../store";
import { chooseTheme, nextTheme, themeChoice, type ThemeChoice } from "../theme-mode";
import { Logo } from "./Logo";
import { PlatformSwitch } from "./PlatformSwitch";

export const BUILTIN_DEVICES = [
  "pixel-8",
  "small-android",
  "galaxy-s24",
  "iphone-15",
  "iphone-se",
  "tablet-android",
  "web-mobile",
  "web-desktop",
];

export function modesOf(tokens: Record<string, unknown> | undefined): string[] {
  const modes = tokens?.["$modes"];
  return Array.isArray(modes) ? modes.filter((mode): mode is string => typeof mode === "string") : [];
}

const THEME_ICON: Record<ThemeChoice, IconName> = { system: "monitor", light: "sun", dark: "moon" };

const PALETTE_KEYS = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent) ? "\u2318K" : "Ctrl K";

function Picker(props: { children: ComponentChildren }) {
  return <span class="select">{props.children}</span>;
}

export function TopBar() {
  const current = project.value;
  const picked = selection.value;
  const screens = Object.keys(current?.screens ?? {});
  const screen = picked.screen ? current?.screens[picked.screen] : undefined;
  const states = Object.keys(screen?.states ?? {});
  const devices = [...new Set([...BUILTIN_DEVICES, ...(current?.manifest.devices ?? []).map((device) => device.id)])];
  const modes = modesOf(current?.tokens);
  const activeMode = picked.mode ?? screen?.mode ?? modes[0] ?? null;
  const latestReport = current?.reports[0]?.dir ?? null;
  const latestImport = current?.imports[0]?.dir ?? null;

  useEffect(() => installPaletteKeys(), []);

  const toggleMode = () => {
    if (modes.length < 2 || !activeMode) return;
    const next = modes[(modes.indexOf(activeMode) + 1) % modes.length];
    select({ mode: next });
  };

  return (
    <header class="topbar" data-testid="topbar">
      <span class="logo" title="Protodactyl">
        <Logo />
      </span>
      <span class="project" data-testid="project-name">
        {current?.manifest.name ?? ""}
      </span>
      <span class="crumb" aria-hidden="true" />
      <Picker>
        <select
          class="picker"
          aria-label="Screen"
          data-testid="screen-picker"
          value={picked.screen ?? ""}
          disabled={screens.length === 0}
          onChange={(event) => openScreen(event.currentTarget.value || null)}
        >
          <option value="">Screen</option>
          {screens.map((id) => (
            <option key={id} value={id}>
              {id}
            </option>
          ))}
        </select>
      </Picker>
      <Picker>
        <select
          class="picker"
          aria-label="State"
          data-testid="state-picker"
          value={picked.state ?? ""}
          disabled={!screen}
          onChange={(event) => select({ state: event.currentTarget.value || null })}
        >
          <option value="">@default</option>
          {states.map((id) => (
            <option key={id} value={id}>
              @{id}
            </option>
          ))}
        </select>
      </Picker>
      <nav class="views" aria-label="Views">
        <button
          class={view.value === "screen" || view.value === "component" || view.value === "tokens" ? "view-tab active" : "view-tab"}
          data-testid="design-button"
          onClick={() => {
            if (view.value !== "screen") navigate({ view: "screen", dir: null });
          }}
        >
          <Icon name="frame" size={14} />
          <span>Design</span>
        </button>
        <button
          class={view.value === "flows" ? "view-tab active" : "view-tab"}
          data-testid="flows-button"
          onClick={() => (view.value === "flows" ? navigate({ view: "screen" }) : navigate({ view: "flows" }))}
        >
          <Icon name="workflow" size={14} />
          <span>Flows</span>
        </button>
        <button
          class={view.value === "compare" ? "view-tab active" : "view-tab"}
          data-testid="compare-button"
          onClick={() =>
            view.value === "compare" ? navigate({ view: "screen", dir: null }) : navigate({ view: "compare", dir: latestReport })
          }
        >
          <Icon name="git-compare" size={14} />
          <span>Compare</span>
        </button>
        <button
          class={view.value === "import" ? "view-tab active" : "view-tab"}
          data-testid="import-button"
          onClick={() =>
            view.value === "import" ? navigate({ view: "screen", dir: null }) : navigate({ view: "import", dir: latestImport })
          }
        >
          <Icon name="import" size={14} />
          <span>Import</span>
        </button>
      </nav>
      <PlatformSwitch />
      <Picker>
        <select
          class="picker"
          aria-label="Device"
          data-testid="device-picker"
          value={picked.device ?? screen?.device ?? current?.manifest.defaultDevice ?? ""}
          disabled={!screen}
          onChange={(event) => select({ device: event.currentTarget.value || null })}
        >
          {devices.map((id) => (
            <option key={id} value={id}>
              {id}
            </option>
          ))}
        </select>
      </Picker>
      <button
        class="ghost-icon"
        aria-label="Toggle light and dark"
        title={activeMode ? `Mockup mode: ${activeMode}` : "This mockup has no modes"}
        data-testid="mode-toggle"
        disabled={modes.length < 2}
        onClick={toggleMode}
      >
        <Icon name="contrast" />
      </button>
      <span class="topbar-sep" aria-hidden="true" />
      <button
        class="ghost-icon"
        aria-label={`Editor theme: ${themeChoice.value}`}
        title={`Editor theme: ${themeChoice.value}`}
        data-testid="theme-toggle"
        data-theme-choice={themeChoice.value}
        onClick={() => chooseTheme(nextTheme(themeChoice.value))}
      >
        <Icon name={THEME_ICON[themeChoice.value]} />
      </button>
      <button class="search-button" title={`Command palette (${PALETTE_KEYS})`} aria-label="Command palette" aria-haspopup="dialog" data-testid="palette" onClick={openPalette}>
        <Icon name="search" size={14} />
        <kbd>{PALETTE_KEYS}</kbd>
      </button>
      <Palette />
    </header>
  );
}
