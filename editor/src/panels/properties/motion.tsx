import { useContext } from "preact/hooks";
import { removeChanges, resetChanges } from "../../edit-target";
import { EASINGS } from "../flows-model";
import { Panel, type Raw } from "./context";
import { Section, SelectField, setOf, ValueField } from "./fields";

const ENTER: [string, string][] = [
  ["", "None"],
  ["fade", "Fade in"],
  ["slide-up", "Slide up"],
  ["slide-down", "Slide down"],
  ["slide-left", "Slide left"],
  ["slide-right", "Slide right"],
  ["scale", "Grow"],
  ["pop", "Pop"],
];
const LOOP: [string, string][] = [
  ["", "None"],
  ["spin", "Spin"],
  ["pulse", "Pulse"],
  ["shimmer", "Shimmer"],
  ["bounce", "Bounce"],
  ["blink", "Blink"],
  ["slide", "Slide across"],
];
const PRESS: [string, string][] = [
  ["", "Platform default"],
  ["highlight", "Highlight"],
  ["ripple", "Ripple"],
  ["scale", "Shrink"],
  ["none", "None"],
];

export const EASING_LABELS: Record<string, string> = {
  standard: "Standard",
  emphasized: "Emphasized",
  "ease-out": "Ease out",
  "ease-in": "Ease in",
  "ease-in-out": "Ease in and out",
  linear: "Linear",
  spring: "Spring",
  bounce: "Bounce",
};

export const EASING_OPTIONS: [string, string][] = [["", "Default curve"], ...EASINGS.map((name) => [name, EASING_LABELS[name]] as [string, string])];

const ENTER_MS: Record<string, number> = { fade: 250, scale: 250, pop: 450 };
const LOOP_MS: Record<string, number> = { spin: 900, bounce: 900, pulse: 1600, shimmer: 1400, blink: 1060, slide: 1500 };
const LONGEST = 10000;

function Time(props: { field: string; label: string; raw: unknown; fallback: number }) {
  return (
    <ValueField
      field={props.field}
      label={props.label}
      raw={props.raw}
      fallback={props.fallback}
      placeholder={String(props.fallback)}
      min={0}
      max={LONGEST}
      integer
      step={10}
      bigStep={100}
      suffix="ms"
      set={(value) => setOf(props.field, value)}
      unset={resetChanges(props.field)}
    />
  );
}

export function MotionSection() {
  const { raw } = useContext(Panel);
  const motion: Raw = raw.motion ?? {};
  const enter: Raw | undefined = motion.enter;
  const loop: Raw | undefined = motion.loop;
  const curve = enter?.easing;
  const custom = Array.isArray(curve);
  const holdsLayers = Array.isArray(raw.children) && raw.children.length > 0;
  return (
    <Section title="Motion" testid="motion">
      <SelectField
        field="motion.enter.type"
        label="Appears"
        value={enter?.type ?? ""}
        options={ENTER}
        pick={(value) => (value ? setOf("motion.enter.type", value) : removeChanges("motion.enter"))}
      />
      {enter && (
        <>
          <Time field="motion.enter.duration" label="Duration" raw={enter.duration} fallback={ENTER_MS[enter.type] ?? 350} />
          <Time field="motion.enter.delay" label="Delay" raw={enter.delay} fallback={0} />
          {(holdsLayers || enter.stagger) && <Time field="motion.enter.stagger" label="Stagger" raw={enter.stagger} fallback={0} />}
          <SelectField
            field="motion.enter.easing"
            label="Curve"
            value={custom ? "custom" : (curve ?? "")}
            options={custom ? [...EASING_OPTIONS, ["custom", `Custom (${(curve as number[]).join(", ")})`]] : EASING_OPTIONS}
            pick={(value) => {
              if (value === "custom") return [];
              return value ? setOf("motion.enter.easing", value) : resetChanges("motion.enter.easing");
            }}
          />
        </>
      )}
      <SelectField
        field="motion.loop.type"
        label="Repeats"
        value={loop?.type ?? ""}
        options={LOOP}
        pick={(value) => (value ? setOf("motion.loop.type", value) : removeChanges("motion.loop"))}
      />
      {loop && <Time field="motion.loop.duration" label="One round" raw={loop.duration} fallback={LOOP_MS[loop.type] ?? 1000} />}
      <SelectField
        field="motion.press"
        label="When pressed"
        value={motion.press ?? ""}
        options={PRESS}
        pick={(value) => (value ? setOf("motion.press", value) : removeChanges("motion.press"))}
      />
      <p class="prop-muted prop-note">Plays in Flows preview.</p>
    </Section>
  );
}
