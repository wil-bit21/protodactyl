import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { Palette, installPaletteKeys, openPalette } from "../palette/Palette";
import { navigate, openScreen, project, select, selection, view } from "../store";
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
      <span class="logo">◆ protodactyl</span>
      <span class="project" data-testid="project-name">
        {current?.manifest.name ?? ""}
      </span>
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
      <span class="spacer" />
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
        aria-label="Toggle light and dark"
        title={activeMode ? `Mode: ${activeMode}` : "No modes"}
        data-testid="mode-toggle"
        disabled={modes.length < 2}
        onClick={toggleMode}
      >
        ◐
      </button>
      <button title="Command palette (Ctrl+K)" aria-haspopup="dialog" data-testid="palette" onClick={openPalette}>
        ⌘K
      </button>
      <button
        class={view.value === "flows" ? "compare active" : "compare"}
        data-testid="flows-button"
        onClick={() => (view.value === "flows" ? navigate({ view: "screen" }) : navigate({ view: "flows" }))}
      >
        Flows
      </button>
      <button
        class={view.value === "import" ? "compare active" : "compare"}
        data-testid="import-button"
        onClick={() =>
          view.value === "import" ? navigate({ view: "screen", dir: null }) : navigate({ view: "import", dir: latestImport })
        }
      >
        Import
      </button>
      <button
        class={view.value === "compare" ? "compare active" : "compare"}
        data-testid="compare-button"
        onClick={() =>
          view.value === "compare" ? navigate({ view: "screen", dir: null }) : navigate({ view: "compare", dir: latestReport })
        }
      >
        Compare
      </button>
      <Palette />
    </header>
  );
}
