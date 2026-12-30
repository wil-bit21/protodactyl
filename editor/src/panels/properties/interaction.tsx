import { Icon } from "../../icons";
import { useContext, useId, useRef, useState } from "preact/hooks";
import type { Op } from "../../api";
import { send, sendPlan, view } from "../../ops";
import type { Plan, SendResult } from "../../ops";
import { editable, type EditTarget } from "../../edit-target";
import { newLinkPlan } from "../../flow-links";
import { CHANGED_BY_ANOTHER } from "../../refusal";
import { rendererRev } from "../../session";
import { project } from "../../store";
import "../screens.css";
import { Panel } from "./context";
import { Row, Section } from "./fields";
import { EASING_OPTIONS } from "./motion";

type Raw = Record<string, any>;

export interface LinkForm {
  on: string;
  action: string;
  to: string;
  url: string;
  state: string;
  position: string;
  transition: string;
  duration: string;
  easing?: string;
  direction?: string;
  delay: string;
}

const TRIGGERS: [string, string][] = [
  ["tap", "Tap"],
  ["long-press", "Long press"],
  ["swipe-left", "Swipe left"],
  ["swipe-right", "Swipe right"],
  ["after-delay", "After a delay"],
];

const ACTIONS: [string, string][] = [
  ["navigate", "Go to a screen"],
  ["back", "Go back"],
  ["overlay", "Open as overlay"],
  ["close-overlay", "Close overlay"],
  ["open-url", "Open a URL"],
  ["set-state", "Show a state"],
];

const POSITIONS: [string, string][] = [
  ["", "Default (center)"],
  ["center", "Center"],
  ["top", "Top"],
  ["bottom", "Bottom"],
];

const TRANSITIONS: [string, string][] = [
  ["", "Default"],
  ["push", "Push"],
  ["slide", "Slide"],
  ["modal", "Rise from below"],
  ["dissolve", "Dissolve"],
  ["smart", "Move matching layers"],
  ["expand", "Expand from layer"],
  ["zoom", "Zoom"],
  ["shared-axis", "Shared axis"],
  ["fade-through", "Fade through"],
  ["instant", "Instant"],
];

const DIRECTED = ["push", "slide", "modal", "shared-axis"];

const DIRECTION_OPTIONS: [string, string][] = [
  ["", "Default direction"],
  ["left", "Moves left"],
  ["right", "Moves right"],
  ["up", "Moves up"],
  ["down", "Moves down"],
];

const DEFAULT_DURATION = 250;
const WHOLE = /^\d+$/;

const MOVES = ["navigate", "overlay", "set-state"];
const CUSTOM = "custom";
const CONTROLLED = ["to", "url", "state", "position", "transition"];

function nodeOf(from: string): string {
  return from.slice(from.indexOf("/") + 1);
}

export function buildLink(from: string, form: LinkForm, existing: Raw | null): Op | string {
  const link: Raw = existing ? { ...existing } : {};
  for (const key of CONTROLLED) delete link[key];
  link.from = from;
  link.on = form.on;
  link.action = form.action;
  if (form.action === "navigate" || form.action === "overlay") {
    if (!form.to) return "Choose the screen to go to";
    link.to = form.to;
    if (form.action === "overlay" && form.position) link.position = form.position;
  } else if (form.action === "open-url") {
    if (!form.url.trim()) return "Enter the address to open";
    link.url = form.url.trim();
  } else if (form.action === "set-state") {
    if (!form.state) return "Choose the state to show";
    link.state = form.state;
  }
  if (form.transition && MOVES.includes(form.action)) {
    const text = form.duration.trim();
    if (text && !WHOLE.test(text)) return "Enter the transition time in milliseconds as a whole number";
    const kept = (existing?.transition as Raw | undefined)?.easing;
    const easing = form.easing === CUSTOM ? kept : form.easing;
    link.transition = {
      type: form.transition,
      duration: text ? Number(text) : DEFAULT_DURATION,
      ...(easing ? { easing } : {}),
      ...(form.direction && DIRECTED.includes(form.transition) ? { direction: form.direction } : {}),
    };
  }
  if (form.on === "after-delay") {
    const text = form.delay.trim();
    if (text && !WHOLE.test(text)) return "Enter the delay in milliseconds as a whole number";
    if (text) link.delay = Number(text);
    else delete link.delay;
  }
  return { op: "flow.link", ...link };
}

export function unlinkOps(from: string, on: string): Op[] {
  return [{ op: "flow.unlink", from, on }];
}

function stable(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(stable).join(",")}]`;
  if (value && typeof value === "object") {
    const entries = Object.entries(value as Raw)
      .filter(([, entry]) => entry !== undefined)
      .sort(([a], [b]) => (a < b ? -1 : 1));
    return `{${entries.map(([key, entry]) => `${JSON.stringify(key)}:${stable(entry)}`).join(",")}}`;
  }
  return JSON.stringify(value);
}

function linksOf(doc: unknown): Raw[] {
  const links = (doc as Raw | null | undefined)?.links;
  return Array.isArray(links) ? links.filter((entry) => entry && typeof entry === "object") : [];
}

export function linkPlan(from: string, on: string, form: LinkForm): Plan {
  const label = `change ${on} link of ${nodeOf(from)}`;
  return (planView) => {
    const existing = linksOf(planView.file("flows.json")).find((link) => link.from === from && link.on === on);
    if (!existing) return { refused: CHANGED_BY_ANOTHER, label };
    const built = buildLink(from, { ...form, on }, existing);
    if (typeof built === "string") return { refused: built, label };
    const { op: _op, ...next } = built;
    if (stable(existing) === stable(next)) return { batch: [], label };
    return { batch: [built], label };
  };
}

function formOf(link: Raw | null, on: string): LinkForm {
  const transition = link?.transition as Raw | undefined;
  return {
    on,
    action: typeof link?.action === "string" ? link.action : "navigate",
    to: typeof link?.to === "string" ? link.to : "",
    url: typeof link?.url === "string" ? link.url : "",
    state: typeof link?.state === "string" ? link.state : "",
    position: typeof link?.position === "string" ? link.position : "",
    transition: typeof transition?.type === "string" ? transition.type : "",
    duration: typeof transition?.duration === "number" ? String(transition.duration) : "",
    easing: Array.isArray(transition?.easing) ? CUSTOM : typeof transition?.easing === "string" ? transition.easing : "",
    direction: typeof transition?.direction === "string" ? transition.direction : "",
    delay: typeof link?.delay === "number" ? String(link.delay) : "",
  };
}

function summaryOf(link: Raw): string {
  const detail = link.to ?? link.url ?? link.state;
  const delay = link.on === "after-delay" && typeof link.delay === "number" ? ` ${link.delay} ms` : "";
  return `${link.on}${delay} \u2192 ${link.action}${detail ? ` ${detail}` : ""}`;
}

interface Held {
  message: string;
  hint: string | null;
}

function Choice(props: { id: string; testid: string; value: string; options: [string, string][]; onPick: (value: string) => void }) {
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

function InteractionForm() {
  const ctx = useContext(Panel);
  const ids = [useId(), useId(), useId(), useId(), useId(), useId(), useId(), useId(), useId(), useId()];
  const [on, setOn] = useState("tap");
  const [draft, setDraft] = useState<{ key: string; form: LinkForm } | null>(null);
  const [held, setHeld] = useState<Held | null>(null);
  const busy = useRef(false);
  const { screen, node } = ctx.target;
  const from = `${screen}/${node}`;

  void rendererRev.value;
  const doc = view().file("flows.json") ?? (project.value?.files["flows.json"] as unknown);
  const mine = linksOf(doc).filter((link) => link.from === from);
  const existing = mine.find((link) => link.on === on) ?? null;
  const key = `${on}|${stable(existing)}`;
  const form = draft && draft.key === key ? draft.form : formOf(existing, on);
  const change = (patch: Partial<LinkForm>) => {
    setHeld(null);
    setDraft({ key, form: { ...form, ...patch } });
  };

  const screens = project.value?.screens ?? {};
  const targets: [string, string][] = [["", "Choose a screen"]];
  for (const id of Object.keys(screens).sort()) {
    targets.push([id, id]);
    for (const state of Object.keys(screens[id]?.states ?? {}).sort()) targets.push([`${id}@${state}`, `${id}@${state}`]);
  }
  const states: [string, string][] = [["", "Choose a state"]];
  for (const state of Object.keys(screens[screen]?.states ?? {}).sort()) states.push([state, state]);

  const run = async (call: () => Promise<SendResult>) => {
    if (busy.current) return;
    busy.current = true;
    setHeld(null);
    try {
      const result = await call();
      if (!result.ok) setHeld({ message: result.message, hint: "hint" in result && result.hint ? result.hint : null });
    } finally {
      busy.current = false;
    }
  };

  const apply = () => {
    const built = buildLink(from, form, existing);
    if (typeof built === "string") {
      setHeld({ message: built, hint: null });
      return;
    }
    if (existing) void run(() => sendPlan(linkPlan(from, on, form)));
    else void run(() => sendPlan(newLinkPlan(built, `link ${node} on ${on}`)));
  };

  const remove = (trigger: string) => void run(() => send(unlinkOps(from, trigger), `remove ${trigger} link of ${node}`));

  return (
    <Section title="Interaction" testid="interaction">
      {held && (
        <div class="prop-error" role="alert" data-testid="interaction-error">
          <Icon name="triangle-alert" size={13} />
          <span class="prop-error-message">{held.message}</span>
          {held.hint && <span class="prop-error-hint">{held.hint}</span>}
        </div>
      )}
      {mine.length > 0 && (
        <ul class="interaction-list">
          {mine.map((link) => (
            <li class="interaction-item" key={String(link.on)} data-testid={`interaction-link-${link.on}`}>
              <span class="summary">{summaryOf(link)}</span>
              <button type="button" class="text-button" aria-label={`Remove ${link.on} interaction`} data-testid={`interaction-remove-${link.on}`} onClick={() => remove(String(link.on))}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        class="interaction"
        onSubmit={(event) => {
          event.preventDefault();
          apply();
        }}
        onInput={() => setHeld(null)}
      >
        <Row label="Trigger" field="interaction.on" controlId={ids[0]} testid="interaction-row-on">
          <Choice id={ids[0]} testid="interaction-trigger" value={on} options={TRIGGERS} onPick={(value) => {
            setHeld(null);
            setOn(value);
          }} />
        </Row>
        <Row label="Action" field="interaction.action" controlId={ids[1]} testid="interaction-row-action">
          <Choice id={ids[1]} testid="interaction-action" value={form.action} options={ACTIONS} onPick={(value) => change({ action: value })} />
        </Row>
        {(form.action === "navigate" || form.action === "overlay") && (
          <Row label="Screen" field="interaction.to" controlId={ids[2]} testid="interaction-row-to">
            <Choice id={ids[2]} testid="interaction-to" value={form.to} options={targets} onPick={(value) => change({ to: value })} />
          </Row>
        )}
        {form.action === "overlay" && (
          <Row label="Position" field="interaction.position" controlId={ids[3]} testid="interaction-row-position">
            <Choice id={ids[3]} testid="interaction-position" value={form.position} options={POSITIONS} onPick={(value) => change({ position: value })} />
          </Row>
        )}
        {form.action === "open-url" && (
          <Row label="Address" field="interaction.url" controlId={ids[5]} testid="interaction-row-url">
            <input
              id={ids[5]}
              type="text"
              class="mono"
              autocomplete="off"
              spellcheck={false}
              placeholder="Web address to open"
              value={form.url}
              data-testid="interaction-url"
              onInput={(event) => change({ url: event.currentTarget.value })}
            />
          </Row>
        )}
        {form.action === "set-state" && (
          <Row label="State" field="interaction.state" controlId={ids[6]} testid="interaction-row-state">
            <Choice id={ids[6]} testid="interaction-state" value={form.state} options={states} onPick={(value) => change({ state: value })} />
          </Row>
        )}
        {MOVES.includes(form.action) && (
          <Row label="Transition" field="interaction.transition" controlId={ids[4]} testid="interaction-row-transition">
            <Choice id={ids[4]} testid="interaction-transition" value={form.transition} options={TRANSITIONS} onPick={(value) => change({ transition: value })} />
            {form.transition && (
              <input
                type="text"
                inputMode="numeric"
                class="value"
                autocomplete="off"
                aria-label="Transition time in milliseconds"
                placeholder={String(DEFAULT_DURATION)}
                value={form.duration}
                data-testid="interaction-duration"
                onInput={(event) => change({ duration: event.currentTarget.value })}
              />
            )}
            {form.transition && <span class="prop-suffix">ms</span>}
          </Row>
        )}
        {MOVES.includes(form.action) && form.transition && form.transition !== "instant" && (
          <Row label="Curve" field="interaction.easing" controlId={ids[8]} testid="interaction-row-easing">
            <Choice id={ids[8]} testid="interaction-easing" value={form.easing ?? ""} options={form.easing === CUSTOM ? [...EASING_OPTIONS, [CUSTOM, "Custom"]] : EASING_OPTIONS} onPick={(value) => change({ easing: value })} />
          </Row>
        )}
        {MOVES.includes(form.action) && DIRECTED.includes(form.transition) && (
          <Row label="Direction" field="interaction.direction" controlId={ids[9]} testid="interaction-row-direction">
            <Choice id={ids[9]} testid="interaction-direction" value={form.direction ?? ""} options={DIRECTION_OPTIONS} onPick={(value) => change({ direction: value })} />
          </Row>
        )}
        {on === "after-delay" && (
          <Row label="Delay" field="interaction.delay" controlId={ids[7]} testid="interaction-row-delay">
            <input
              id={ids[7]}
              type="text"
              inputMode="numeric"
              class="value"
              autocomplete="off"
              value={form.delay}
              data-testid="interaction-delay"
              onInput={(event) => change({ delay: event.currentTarget.value })}
            />
            <span class="prop-suffix">ms</span>
          </Row>
        )}
        <div class="interaction-form-actions">
          <button type="submit" class="text-button" data-testid="interaction-apply">
            {existing ? "Update" : "Link"}
          </button>
          {existing && (
            <button type="button" class="text-button" data-testid="interaction-remove" onClick={() => remove(on)}>
              Remove
            </button>
          )}
        </div>
      </form>
    </Section>
  );
}

export function InteractionSection() {
  const ctx = useContext(Panel);
  if (ctx.target.component) return null;
  return <InteractionForm key={`${ctx.target.screen}/${ctx.target.node}`} />;
}

export function StateNotice(props: { target: EditTarget }) {
  const { target } = props;
  if (target.state === null || target.component || !editable(target)) return null;
  return (
    <div class="prop-notice state-note" role="note" data-testid="properties-state-note">
      Editing state @{target.state}: changes are written as overrides of this state, not of the base screen.
    </div>
  );
}
