import { computed } from "@preact/signals";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { send, sendPlan, view } from "../ops";
import { rendererRev } from "../session";
import { notify, openScreen, project, selection, status, statusHold, viewDir, type StatusLevel } from "../store";
import { findBaseNode } from "../component-target";
import { componentLayoutState, layoutNodeFor } from "./ComponentCanvas";
import {
  componentFocus,
  focusNode,
  parseDefault,
  parseValues,
  planAddProp,
  planAddVariant,
  planRemoveProp,
  planRemoveVariant,
  PROP_TYPES,
  removeComponentBatch,
} from "./components-model";
import type { ComponentDoc } from "./Properties";
import { Properties } from "./Properties";
import { AlertLine, alertOf, type Alert } from "./Tokens";
import "./components.css";

const NAME = /^[A-Za-z][A-Za-z0-9_-]*$/;
const NAME_HINT = "Use letters, digits, - or _, starting with a letter.";

function useAlerts(): [Record<string, Alert>, (key: string, alert: Alert | null) => void] {
  const [alerts, setAlerts] = useState<Record<string, Alert>>({});
  const mounted = useRef(true);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const current = selection.value;
  const focus = componentFocus.value;
  useLayoutEffect(() => {
    setAlerts((existing) => (Object.keys(existing).length ? {} : existing));
  }, [current.screen, current.node, current.state, focus.node]);
  const set = (key: string, alert: Alert | null) => {
    if (!mounted.current) return;
    setAlerts((existing) => {
      if (!alert && !(key in existing)) return existing;
      const next = { ...existing };
      if (alert) next[key] = alert;
      else delete next[key];
      return next;
    });
  };
  return [alerts, set];
}

export function ComponentHeader(props: { id: string }) {
  const [alerts, setAlert] = useAlerts();
  const remove = async () => {
    setAlert("remove", null);
    const gesture = removeComponentBatch(props.id);
    const result = await send(gesture.batch, gesture.label);
    if (!result.ok) {
      setAlert("remove", alertOf(result));
      return;
    }
    if (viewDir.value === props.id) openScreen(selection.value.screen);
  };
  return (
    <section class="component-header" data-testid="component-header">
      <div class="component-header-row">
        <span class="node-id" data-testid="component-id">
          {props.id}
        </span>
        <button type="button" class="component-remove" data-testid="component-remove" title="Remove this component" onClick={() => void remove()}>
          Remove component
        </button>
      </div>
      {alerts.remove && <AlertLine alert={alerts.remove} testid="component-alert" list />}
    </section>
  );
}

export function ComponentSchema(props: { id: string }) {
  void rendererRev.value;
  const file = view().file(`components/${props.id}.json`) as { variants?: Record<string, unknown[]>; props?: Record<string, { type?: string; default?: unknown }> } | null;
  const variants = Object.entries(file?.variants ?? {});
  const propDefs = Object.entries(file?.props ?? {});
  const [alerts, setAlert] = useAlerts();
  const [variantForm, setVariantForm] = useState({ name: "", values: "" });
  const [propForm, setPropForm] = useState({ name: "", type: "text", value: "" });
  const mounted = useRef(true);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const addVariant = async () => {
    const name = variantForm.name.trim();
    const values = parseValues(variantForm.values);
    if (!NAME.test(name)) return setAlert("variant", { message: "That is not a usable variant name.", hint: NAME_HINT });
    if (!values.length) return setAlert("variant", { message: "Enter at least one value, separated by commas.", hint: "The first one is the default." });
    setAlert("variant", null);
    const result = await sendPlan(planAddVariant(props.id, name, values));
    if (!result.ok) return setAlert("variant", alertOf(result));
    if (mounted.current) setVariantForm({ name: "", values: "" });
  };

  const addProp = async () => {
    const name = propForm.name.trim();
    if (!NAME.test(name)) return setAlert("prop", { message: "That is not a usable prop name.", hint: NAME_HINT });
    const value = parseDefault(propForm.type, propForm.value);
    if (typeof value === "number" && !Number.isFinite(value)) return setAlert("prop", { message: "Enter a number for the default." });
    setAlert("prop", null);
    const result = await sendPlan(planAddProp(props.id, name, propForm.type, value));
    if (!result.ok) return setAlert("prop", alertOf(result));
    if (mounted.current) setPropForm({ name: "", type: propForm.type, value: "" });
  };

  const removeVariant = async (name: string) => {
    setAlert("variant", null);
    const result = await sendPlan(planRemoveVariant(props.id, name));
    if (!result.ok) setAlert("variant", alertOf(result));
  };

  const removeProp = async (name: string) => {
    setAlert("prop", null);
    const result = await sendPlan(planRemoveProp(props.id, name));
    if (!result.ok) setAlert("prop", alertOf(result));
  };

  return (
    <div class="component-schema" data-testid="component-schema">
      <section class="props-section" data-testid="component-variants">
        <div class="props-head">
          <h3 class="label">Variants</h3>
        </div>
        {variants.length === 0 && <div class="prop-empty">No variants</div>}
        {variants.map(([name, values]) => (
          <div class="schema-row" key={name} data-testid={`variant-row-${name}`}>
            <span class="schema-name">{name}</span>
            <span class="schema-values mono">{(Array.isArray(values) ? values : []).map(String).join(", ")}</span>
            <button type="button" class="schema-remove" data-testid={`variant-remove-${name}`} aria-label={`Remove variant ${name}`} onClick={() => void removeVariant(name)}>
              Remove
            </button>
          </div>
        ))}
        <form
          class="schema-form"
          onSubmit={(event) => {
            event.preventDefault();
            void addVariant();
          }}
        >
          <input
            class="mono"
            data-testid="variant-add-name"
            aria-label="New variant name"
            placeholder="kind"
            spellcheck={false}
            value={variantForm.name}
            onInput={(event) => {
              setAlert("variant", null);
              const value = event.currentTarget.value;
              setVariantForm((current) => ({ ...current, name: value }));
            }}
          />
          <input
            class="mono"
            data-testid="variant-add-values"
            aria-label="New variant values"
            placeholder="primary, secondary"
            spellcheck={false}
            value={variantForm.values}
            onInput={(event) => {
              setAlert("variant", null);
              const value = event.currentTarget.value;
              setVariantForm((current) => ({ ...current, values: value }));
            }}
          />
          <button type="submit" data-testid="variant-add-submit">
            Add variant
          </button>
        </form>
        {alerts.variant && <AlertLine alert={alerts.variant} testid="variant-alert" />}
      </section>
      <section class="props-section" data-testid="component-props">
        <div class="props-head">
          <h3 class="label">Props</h3>
        </div>
        {propDefs.length === 0 && <div class="prop-empty">No props</div>}
        {propDefs.map(([name, def]) => (
          <div class="schema-row" key={name} data-testid={`prop-row-${name}`}>
            <span class="schema-name">{name}</span>
            <span class="schema-values mono">
              {def?.type ?? ""} · {JSON.stringify(def?.default ?? null)}
            </span>
            <button type="button" class="schema-remove" data-testid={`prop-remove-${name}`} aria-label={`Remove prop ${name}`} onClick={() => void removeProp(name)}>
              Remove
            </button>
          </div>
        ))}
        <form
          class="schema-form"
          onSubmit={(event) => {
            event.preventDefault();
            void addProp();
          }}
        >
          <input
            class="mono"
            data-testid="prop-add-name"
            aria-label="New prop name"
            placeholder="label"
            spellcheck={false}
            value={propForm.name}
            onInput={(event) => {
              setAlert("prop", null);
              const value = event.currentTarget.value;
              setPropForm((current) => ({ ...current, name: value }));
            }}
          />
          <span class="select"><select data-testid="prop-add-type" aria-label="New prop type" value={propForm.type} onChange={(event) => { const value = event.currentTarget.value; setPropForm((current) => ({ ...current, type: value })); }}>
            {PROP_TYPES.map((type) => (
              <option key={type} value={type}>
                {type}
              </option>
            ))}
          </select></span>
          <input
            class="mono"
            data-testid="prop-add-default"
            aria-label="New prop default"
            placeholder="default"
            spellcheck={false}
            value={propForm.value}
            onInput={(event) => {
              setAlert("prop", null);
              const value = event.currentTarget.value;
              setPropForm((current) => ({ ...current, value }));
            }}
          />
          <button type="submit" data-testid="prop-add-submit">
            Add prop
          </button>
        </form>
        {alerts.prop && <AlertLine alert={alerts.prop} testid="prop-alert" />}
      </section>
    </div>
  );
}

const TOUCH_WINDOW_MS = 4000;

interface Held {
  key: string;
  wanted: string;
  baseRoot: string;
  cell: number;
  raw: Record<string, any>;
}

function firstScreen(files: Record<string, unknown> | undefined): string | null {
  return Object.keys(files ?? {})
    .map((path) => /^screens\/(.+)\.json$/.exec(path)?.[1])
    .find((id): id is string => id !== undefined && id !== "component-preview") ?? null;
}

const NOTICE_MS = 3000;
let stopNotice: (() => void) | null = null;

const messageLine = computed<{ message?: string; level?: StatusLevel }>(() => (statusHold.value.held ? (statusHold.value.later ?? {}) : status.value));

function announce(text: string): void {
  stopNotice?.();
  const prior = messageLine.peek().message;
  notify(prior && /^(Undo|Redo):/.test(prior) ? `${prior}. ${text}` : text, "info");
  let first = true;
  let done = false;
  const stop = messageLine.subscribe((current) => {
    if (first) {
      first = false;
      return;
    }
    if (done || !current.message || current.level === "error" || current.message.includes(text)) return;
    const { message, level } = current;
    queueMicrotask(() => {
      if (!done) notify(`${message}. ${text}`, level);
    });
  });
  const timer = setTimeout(() => {
    done = true;
    stop();
  }, NOTICE_MS);
  stopNotice = () => {
    done = true;
    stop();
    clearTimeout(timer);
  };
}

export function ComponentInspector() {
  const id = viewDir.value;
  void rendererRev.value;
  const data = project.value;
  const focus = componentFocus.value;
  const layout = componentLayoutState.value;
  const touchedAt = useRef(0);
  const [touch, setTouch] = useState(0);
  const last = useRef<Held | null>(null);
  const file = id ? (view().file(`components/${id}.json`) as { base?: Record<string, any> } | null) : null;

  useLayoutEffect(() => {
    touchedAt.current = 0;
  }, [id, focus.node]);

  const gone = Boolean(id && data && !file?.base);
  useLayoutEffect(() => {
    if (!gone || !id) return;
    const leave = () => {
      announce(`Component ${id} no longer exists, so the screen is shown.`);
      openScreen(selection.value.screen ?? firstScreen(project.value?.files));
    };
    const wait = TOUCH_WINDOW_MS - (Date.now() - touchedAt.current);
    if (wait <= 0) {
      leave();
      return;
    }
    const timer = setTimeout(leave, wait);
    return () => clearTimeout(timer);
  }, [gone, id, touch]);

  if (!id || !data) return <div class="empty" data-testid="component-inspector-empty">Select a component</div>;

  const here = focus.component === id ? focus : { component: id, node: null, cell: 0 };
  const key = `${id}/${here.node ?? ""}`;
  let held: Held | null = null;
  let nodeGone = false;
  if (file?.base) {
    const baseRoot = String(file.base.id);
    const found = here.node ? findBaseNode(file.base, here.node) : null;
    if (here.node && !found && last.current?.key === key && last.current.wanted === here.node) {
      held = last.current;
      nodeGone = true;
    } else {
      const wanted = found && here.node ? here.node : baseRoot;
      held = { key, wanted, baseRoot, cell: here.cell, raw: found ?? file.base };
      last.current = held;
    }
  } else if (last.current?.key === key) {
    held = last.current;
  }

  const markTouched = () => {
    touchedAt.current = Date.now();
    if (gone) setTouch((count) => count + 1);
  };
  const node = held ? layoutNodeFor(layout, id, held.wanted, held.baseRoot, held.cell, held.raw) : null;
  const cell = held?.cell ?? 0;

  return (
    <div class="inspector-body" data-testid="component-inspector">
      {file?.base ? (
        <ComponentHeader id={id} />
      ) : (
        <div class="component-notice" role="note" data-testid="component-missing">
          Component {id} was not found.
        </div>
      )}
      {nodeGone && (
        <div class="component-notice" role="note" data-testid="component-node-gone">
          This node is no longer in the component.
        </div>
      )}
      {held && node && (
        <section class="inspector-section" onClickCapture={markTouched} onInputCapture={markTouched} onChangeCapture={markTouched} onKeyDownCapture={markTouched}>
          <div class="node-kind" data-testid="component-node-kind">
            <span class="mono" data-testid="component-node-id">
              {held.wanted}
            </span>
            <span> · {held.raw.type === "instance" ? `instance · ${held.raw.component ?? ""}` : String(held.raw.type)}</span>
            {held.wanted !== held.baseRoot && (
              <button type="button" class="component-root-button" data-testid="component-select-root" onClick={() => focusNode(id, null, cell)}>
                Select base
              </button>
            )}
          </div>
          <Properties
            key={`${id}/${held.wanted}`}
            node={node}
            raw={held.raw}
            target={{ screen: "", node: held.wanted, state: null, component: id }}
            tokens={data.tokens}
            mode={layout?.layout.mode ?? null}
            component={held.raw.component ? ((data.components[held.raw.component] as ComponentDoc | undefined) ?? null) : null}
            isRoot={held.wanted === held.baseRoot}
            insets={layout?.layout.insets}
          />
        </section>
      )}
      {file?.base && <ComponentSchema id={id} />}
    </div>
  );
}
