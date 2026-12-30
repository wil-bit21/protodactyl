import { type ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { editable, type EditTarget, isPlanned, nodeFor, planEdit, planOf, routeFor } from "../edit-target";
import { send, sendPlan, view } from "../ops";
import { rendererRev } from "../session";
import { type LayoutNode } from "./geometry";
import { anchorOf, type ComponentDoc, failureOf, type FieldError, Panel, type PanelContext, type Raw, type SectionError } from "./properties/context";
import { IdentitySection } from "./properties/identity";
import { LayoutSection } from "./properties/layout";
import { IconSection } from "./properties/icon";
import { ImageSection } from "./properties/image";
import { SizeSection } from "./properties/size";
import { PositionSection } from "./properties/position";
import { FillSection } from "./properties/fill";
import { ScrollSection } from "./properties/scroll";
import { StrokeSection } from "./properties/stroke";
import { RadiusSection } from "./properties/radius";
import { EffectsSection } from "./properties/effects";
import { TextSection } from "./properties/text";
import { VisibilitySection } from "./properties/visibility";
import { noteRefusal, resetFailure } from "../state-overrides";
import { InteractionSection } from "./properties/interaction";
import { MotionSection } from "./properties/motion";
import { StateNotice } from "./properties/interaction";
import { CompareSection } from "./properties/compare";
import { ComponentSection, SlotSection } from "./properties/component";
export type { ComponentDoc } from "./properties/context";

export interface PropertiesProps {
  node: LayoutNode;
  raw: Raw;
  target: EditTarget;
  tokens: Record<string, unknown> | undefined;
  mode: string | null;
  component?: ComponentDoc | null;
  isRoot?: boolean;
  extras?: ComponentChildren;
  insets?: number[];
}

const NO_FILL = new Set(["instance", "group"]);
const NO_STROKE = new Set(["instance", "group", "text", "icon"]);
const RADIUS_TYPES = new Set(["frame", "rect", "image"]);
const LAYOUT_TYPES = new Set(["frame", "group"]);

export function sectionsFor(type: string, isRoot: boolean): string[] {
  const list: string[] = ["identity"];
  if (LAYOUT_TYPES.has(type)) list.push("layout");
  if (type === "frame") list.push("scroll");
  list.push("size");
  if (!isRoot) list.push("position");
  if (type === "image") list.push("image");
  if (type === "icon") list.push("icon");
  if (!NO_FILL.has(type)) list.push("fill");
  if (!NO_STROKE.has(type)) list.push("stroke");
  if (RADIUS_TYPES.has(type)) list.push("radius");
  if (type !== "instance") list.push("effects");
  if (type === "text") list.push("text");
  list.push("visibility", "motion");
  list.push("interaction");
  if (type === "instance") list.push("component");
  list.push("compare");
  return list;
}

export function Properties(props: PropertiesProps) {
  const [errors, setErrors] = useState<Record<string, FieldError>>({});
  const [sectionErrors, setSectionErrors] = useState<Record<string, SectionError>>({});
  const [, setTick] = useState(0);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const readOnly = !editable(props.target);
  const rows = useRef<Set<string>>(new Set()).current;
  const placed = useRef<string | null>(null);

  const setError = (field: string, error: FieldError | null) => {
    if (!mounted.current) return;
    setErrors((current) => {
      if (!error && !(field in current)) return current;
      const next = { ...current };
      if (error) next[field] = error;
      else delete next[field];
      return next;
    });
  };

  const clearSection = (section: string) => {
    if (!mounted.current) return;
    setSectionErrors((current) => {
      if (!(section in current)) return current;
      const next = { ...current };
      delete next[section];
      return next;
    });
    setErrors((current) => {
      const stale = Object.keys(current).filter((key) => current[key].section === section);
      if (!stale.length) return current;
      const next = { ...current };
      for (const key of stale) delete next[key];
      return next;
    });
  };

  const context: PanelContext = {
    node: props.node,
    raw: props.raw,
    target: props.target,
    tokens: props.tokens,
    mode: props.mode,
    errors,
    sectionErrors,
    clearSection,
    touch: () => {
      if (mounted.current) setTick((tick) => tick + 1);
    },
    setError,
    rows,
    insets: props.insets,
    live: () => {
      void rendererRev.value;
      return (nodeFor(view(), props.target) as Raw | null) ?? props.raw;
    },
    commit: async (field, changes, label, section) => {
      let planned = null as ReturnType<typeof planEdit> | null;
      if (!isPlanned(changes) && routeFor(props.target) === null) {
        planned = planEdit(props.target, changes, label);
        if (!planned.batch.length) return true;
      }
      if (section) clearSection(section);
      setError(field, null);
      if (placed.current) setError(placed.current, null);
      placed.current = null;
      const result = planned ? await send(planned.batch, planned.label) : await sendPlan(planOf(props.target, changes, label, field));
      if (!result.ok) {
        noteRefusal(props.target, result);
        const first = failureOf(result, field);
        const failure = { ...first, error: resetFailure(props.target, changes, first.error, nodeFor(view(), props.target) as Raw | null) };
        const where = failure.field && rows.has(failure.field) ? failure.field : field;
        placed.current = where;
        const anchor = anchorOf(nodeFor(view(), props.target), where);
        const stored = anchor === undefined ? failure.error : { ...failure.error, anchor };
        setError(where, section ? { ...stored, section } : stored);
        if (section) {
          setSectionErrors((current) => ({ ...current, [section]: { error: failure.error, field: where, anchor } }));
        }
        return false;
      }
      return true;
    },
  };

  const type = props.raw.type === "instance" ? "instance" : String(props.raw.type ?? props.node.type);
  const sections = sectionsFor(type, props.isRoot === true);
  const has = (name: string) => sections.includes(name);

  return (
    <Panel.Provider value={context}>
      <div class="properties" data-testid="properties">
        {readOnly && (
          <div class="prop-notice" role="note" data-testid="properties-readonly">
            Editing a screen state is not available yet. Select the base screen to change this node.
          </div>
        )}
        <StateNotice target={props.target} />
        <fieldset class="properties-fields" disabled={readOnly}>
          <legend class="sr-only">Properties of {props.target.node}</legend>
          {has("identity") && <IdentitySection />}
          {has("layout") && <LayoutSection />}
          {has("scroll") && <ScrollSection />}
          {has("size") && <SizeSection />}
          {has("position") && <PositionSection />}
          {has("image") && <ImageSection />}
          {has("icon") && <IconSection />}
          {has("fill") && <FillSection />}
          {has("stroke") && <StrokeSection />}
          {has("radius") && <RadiusSection />}
          {has("effects") && <EffectsSection />}
          {has("text") && <TextSection />}
          {has("visibility") && <VisibilitySection isRoot={props.isRoot === true} />}
          {has("motion") && <MotionSection />}
          {has("interaction") && <InteractionSection />}
          {has("component") && <ComponentSection component={props.component} />}
          <SlotSection isRoot={props.isRoot === true} />
          {has("compare") && <CompareSection />}
        </fieldset>
        {props.extras}
      </div>
    </Panel.Provider>
  );
}
