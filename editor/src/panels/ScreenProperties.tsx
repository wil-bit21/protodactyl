import type { ComponentChildren } from "preact";
import { Icon } from "../icons";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import { getApiJson } from "../api";
import { send, sendPlan, view } from "../ops";
import type { SendResult } from "../ops";
import { CHANGED_BY_ANOTHER } from "../refusal";
import { rendererRev } from "../session";
import { findNode } from "../state-overrides";
import { stateNodeOf } from "../state-target";
import { project } from "../store";
import { currentLayout } from "./layout-state";
import {
  goneState,
  isPerMode,
  type ScreenField,
  setScreenLabel,
  setScreenOps,
  STATUS_BAR_STYLES,
  type StatusBarEdit,
  statusBarPlan,
} from "./screens-edit";
import "./screens.css";

type Raw = Record<string, any>;

interface Device {
  id: string;
  width: number;
  height: number;
  density?: number;
  platform?: string;
  statusBar?: number;
  navBar?: number;
  source?: string;
  effectiveCutout?: string;
  effectiveNavStyle?: string;
}

interface Held {
  message: string;
  hint: string | null;
}

const DEFAULT_MODES = ["light", "dark"];

export function rawFor(screen: Raw | null | undefined, state: string | null, id: string): any {
  if (!screen) return null;
  return state === null ? findNode(screen.root, id) : stateNodeOf(screen, state, id);
}

function sizeText(device: Device): string {
  return `${device.width}\u00d7${device.height}`;
}

function factsOf(device: Device): string {
  const parts = [sizeText(device)];
  if (device.density) parts.push(`${device.density}x`);
  if (device.platform) parts.push(device.platform);
  if (device.statusBar) parts.push(`status bar ${device.statusBar}`);
  if (device.navBar) parts.push(`nav bar ${device.navBar}`);
  if (device.effectiveCutout && device.effectiveCutout !== "none") parts.push(`cutout ${device.effectiveCutout}`);
  if (device.effectiveNavStyle && device.effectiveNavStyle !== "none") parts.push(`nav ${device.effectiveNavStyle}`);
  return parts.join(" \u00b7 ");
}

function useDevices(): { devices: Device[]; failed: boolean } {
  const [devices, setDevices] = useState<Device[]>([]);
  const [failed, setFailed] = useState(false);
  const manifest = project.value?.manifest;
  useEffect(() => {
    const controller = new AbortController();
    getApiJson<Device[]>("/api/devices", controller.signal)
      .then((list) => {
        if (controller.signal.aborted) return;
        setDevices(Array.isArray(list) ? list : []);
        setFailed(!Array.isArray(list));
      })
      .catch(() => {
        if (!controller.signal.aborted) setFailed(true);
      });
    return () => controller.abort();
  }, [manifest]);
  return { devices, failed };
}

function Select(props: { id: string; testid: string; value: string; options: [string, string][]; onPick: (value: string) => void }) {
  const known = props.options.some(([value]) => value === props.value);
  const options = known ? props.options : [...props.options, [props.value, props.value] as [string, string]];
  return (
    <span class="select">
      <select id={props.id} value={props.value} data-testid={props.testid} onChange={(event) => props.onPick(event.currentTarget.value)}>
        {options.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </span>
  );
}

function Alert(props: { error: Held | undefined; testid: string }) {
  if (!props.error) return null;
  return (
    <div class="prop-error" role="alert" data-testid={props.testid}>
      <Icon name="triangle-alert" size={13} />
      <span class="prop-error-message">{props.error.message}</span>
      {props.error.hint && <span class="prop-error-hint">{props.error.hint}</span>}
    </div>
  );
}

function FieldRow(props: { label: string; id: string; children: ComponentChildren; error?: Held; errorId: string; below?: ComponentChildren }) {
  return (
    <div class="prop-row">
      <label class="prop-label" for={props.id}>
        {props.label}
      </label>
      <div class="prop-control">{props.children}</div>
      {props.below}
      <Alert error={props.error} testid={props.errorId} />
    </div>
  );
}

export function ScreenProperties(props: { screen: string; state: string | null }) {
  const { screen, state } = props;
  const ids = [useId(), useId(), useId(), useId(), useId()];
  const key = `${screen}/${state}`;
  const [held, setHeld] = useState<{ at: string; fields: Record<string, Held> } | null>(null);
  const [pending, setPending] = useState<Record<string, string>>({});
  const [notesDraft, setNotesDraft] = useState<{ at: string; text: string } | null>(null);
  const tail = useRef<Promise<unknown>>(Promise.resolve());
  const { devices, failed } = useDevices();

  void rendererRev.value;
  const path = `screens/${screen}.json`;
  const doc = (view().file(path) ?? project.value?.files[path]) as Raw | undefined;
  const errors = held && held.at === key ? held.fields : {};
  const layout = currentLayout.value;
  const resolvedBar = layout && layout.screen === screen && layout.state === state ? layout.layout.statusBar : undefined;
  const modeList = (() => {
    const declared = project.value?.tokens?.$modes;
    const base = Array.isArray(declared) && declared.every((mode) => typeof mode === "string") && declared.length ? (declared as string[]) : DEFAULT_MODES;
    const extra = [doc?.mode, ...(isPerMode((state ? doc?.states?.[state] : doc)?.statusBar) ? Object.keys((state ? doc?.states?.[state] : doc)?.statusBar) : [])];
    return [...base, ...extra.filter((mode): mode is string => typeof mode === "string" && !base.includes(mode))].filter((mode, at, all) => all.indexOf(mode) === at);
  })();

  const exec = async (field: string, shown: string | null, call: () => Promise<SendResult>, at: string): Promise<boolean> => {
    setHeld(null);
    if (shown !== null) setPending((current) => ({ ...current, [field]: shown }));
    try {
      const result = await call();
      if (!result.ok) {
        const hint = "hint" in result && result.hint ? result.hint : null;
        setHeld({ at, fields: { [field]: { message: result.message, hint } } });
      }
      return result.ok;
    } finally {
      setPending((current) => {
        const { [field]: _gone, ...rest } = current;
        return rest;
      });
    }
  };

  const run = (field: string, shown: string | null, call: () => Promise<SendResult>): Promise<boolean> => {
    const job = tail.current.then(() => exec(field, shown, call, key));
    tail.current = job.catch(() => false);
    return job;
  };

  const writeField = (field: ScreenField, value: string | null, same: boolean) => {
    if (same) return;
    void run(field, value ?? "", () => send(setScreenOps(screen, field, value), setScreenLabel(screen, field)));
  };

  const current = state === null ? doc?.statusBar : doc?.states?.[state]?.statusBar;
  const perMode = isPerMode(current);

  const writeBar = (edit: StatusBarEdit, shown: string | null) => {
    if (state === null && edit.kind === "style") {
      if ((typeof current === "string" ? current : null) === edit.style && !perMode) return;
      void run("statusBar", shown, () => send(setScreenOps(screen, "statusBar", edit.style), setScreenLabel(screen, "statusBar")));
      return;
    }
    void run("statusBar", shown, () => sendPlan(statusBarPlan(screen, state, edit, modeList)));
  };

  const shownOf = (field: string, value: string): string => pending[field] ?? value;
  const defaultDevice = typeof project.value?.manifest?.defaultDevice === "string" ? project.value.manifest.defaultDevice : null;
  const deviceId = typeof doc?.device === "string" ? doc.device : "";
  const deviceOptions: [string, string][] = [["", defaultDevice ? `Project default (${defaultDevice})` : "Project default"]];
  for (const device of devices) deviceOptions.push([device.id, `${device.id} \u00b7 ${sizeText(device)}${device.source === "project" ? " \u00b7 custom" : ""}`]);
  const chosen = devices.find((device) => device.id === (deviceId || defaultDevice));
  const notes = typeof doc?.notes === "string" ? doc.notes : "";
  const notesText = notesDraft && notesDraft.at === key ? notesDraft.text : notes;

  const commitNotes = async () => {
    if (!notesDraft || notesDraft.at !== key) return;
    const text = notesDraft.text;
    if (text === notes) {
      setNotesDraft(null);
      return;
    }
    const ok = await run("notes", null, () => send(setScreenOps(screen, "notes", text === "" ? null : text), setScreenLabel(screen, "notes")));
    if (ok) setNotesDraft(null);
  };

  return (
    <section class="inspector-section screen-props" data-testid="inspector-screen">
      <div class="node-id mono">{screen}</div>
      {state === null && goneState.value?.screen === screen && (
        <div class="prop-error" role="alert" data-testid="screen-state-gone">
          <Icon name="triangle-alert" size={13} />
          {goneState.value.refused ? (
            <>
              <span class="prop-error-message">{CHANGED_BY_ANOTHER}</span>
              <span class="prop-error-hint">{`The state @${goneState.value.state} no longer exists, so the base screen is shown.`}</span>
            </>
          ) : goneState.value.never ? (
            <span class="prop-error-message">{`This screen has no state called @${goneState.value.state}; the base screen is shown.`}</span>
          ) : (
            <span class="prop-error-message">{`The state @${goneState.value.state} was removed, so the base screen is shown.`}</span>
          )}
        </div>
      )}
      {doc?.name && (
        <div class="node-kind screen-name" data-testid="screen-name">
          {doc.name}
        </div>
      )}
      {state !== null && (
        <div class="prop-notice screen-state-note" role="note" data-testid="screen-state-note">
          Editing state @{state}: its status bar is kept with the state. Select a layer to change it in this state.
        </div>
      )}
      {state === null && (
        <>
          <FieldRow label="Device" id={ids[0]} error={errors.device} errorId="screen-error-device">
            <Select
              id={ids[0]}
              testid="screen-device"
              value={shownOf("device", deviceId)}
              options={deviceOptions}
              onPick={(value) => writeField("device", value === "" ? null : value, value === deviceId)}
            />
          </FieldRow>
          {failed && (
            <div class="device-facts" data-testid="screen-device-note">
              Could not load the device list.
            </div>
          )}
          {chosen && (
            <div class="device-facts" data-testid="screen-device-facts">
              {factsOf(chosen)}
            </div>
          )}
          <FieldRow label="Mode" id={ids[1]} error={errors.mode} errorId="screen-error-mode">
            <Select
              id={ids[1]}
              testid="screen-mode"
              value={shownOf("mode", typeof doc?.mode === "string" ? doc.mode : "")}
              options={[["", "Not set"], ...modeList.map((mode): [string, string] => [mode, mode])]}
              onPick={(value) => writeField("mode", value === "" ? null : value, value === (typeof doc?.mode === "string" ? doc.mode : ""))}
            />
          </FieldRow>
          <FieldRow label="Notes" id={ids[2]} error={errors.notes} errorId="screen-error-notes">
            <textarea
              id={ids[2]}
              rows={2}
              value={notesText}
              placeholder="What this screen is for"
              data-testid="screen-notes"
              onInput={(event) => setNotesDraft({ at: key, text: event.currentTarget.value })}
              onBlur={() => void commitNotes()}
              onKeyDown={(event) => {
                if (event.key === "Escape" && notesDraft) {
                  event.preventDefault();
                  event.stopPropagation();
                  setNotesDraft(null);
                } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
                  event.preventDefault();
                  void commitNotes();
                }
              }}
            />
          </FieldRow>
        </>
      )}
      <FieldRow label="Status bar" id={ids[3]} error={errors.statusBar} errorId="screen-error-statusBar">
        {perMode ? (
          <div class="status-bar-modes">
            {modeList.map((mode) => (
              <label class="status-bar-mode" key={mode}>
                <span>{mode}</span>
                <Select
                  id={`${ids[3]}-${mode}`}
                  testid={`screen-status-bar-${mode}`}
                  value={shownOf(`statusBar-${mode}`, typeof current[mode] === "string" ? current[mode] : "auto")}
                  options={STATUS_BAR_STYLES}
                  onPick={(value) => writeBar({ kind: "mode", mode, style: value }, value)}
                />
              </label>
            ))}
          </div>
        ) : (
          <Select
            id={ids[3]}
            testid="screen-status-bar"
            value={shownOf("statusBar", typeof current === "string" ? current : "")}
            options={[["", "Not set"], ...STATUS_BAR_STYLES]}
            onPick={(value) => writeBar({ kind: "style", style: value === "" ? null : value }, value)}
          />
        )}
      </FieldRow>
      <div class="prop-row">
        <label class="prop-label" for={ids[4]}>
          Per mode
        </label>
        <div class="prop-control">
          <input
            id={ids[4]}
            type="checkbox"
            class="check"
            checked={perMode}
            data-testid="screen-status-bar-per-mode"
            onChange={(event) => writeBar({ kind: "per-mode", on: event.currentTarget.checked }, null)}
          />
        </div>
      </div>
      {resolvedBar && (
        <div class="field" data-testid="inspector-status-bar">
          <span class="field-label label">Shown status bar</span>
          <span class="field-value mono">{resolvedBar}</span>
        </div>
      )}
      <div class="empty-line">Select a layer or click the canvas</div>
    </section>
  );
}
