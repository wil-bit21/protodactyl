import { Component, type RefObject } from "preact";
import { Icon, type IconName } from "../icons";
import { OffscreenBadge } from "./OffscreenBadge";
import { PlatformBadge } from "./PlatformLayers";
import type { DropZone } from "./tree";

export interface Editing {
  id: string;
  mode: "name" | "id";
  value: string;
  error: string | null;
}

export interface RowActions {
  press: (id: string, event: MouseEvent) => void;
  choose: (id: string) => void;
  open: (id: string, mode: "name" | "id") => void;
  menu: (id: string, at: { x: number; y: number }) => void;
  toggle: (id: string, open: boolean) => void;
  show: (id: string, visible: boolean) => void;
  type: (value: string) => void;
  commit: () => void;
  cancel: () => void;
  leave: (id: string) => void;
}

export interface LayerRowProps {
  id: string;
  type: string;
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
  active: boolean;
  child: boolean;
  root: boolean;
  dimmed: boolean;
  hidden: boolean;
  pulsing: boolean;
  dragging: boolean;
  zone: DropZone | null;
  added: boolean;
  platform: unknown;
  offscreen: boolean;
  name: string | null;
  edit: Editing | null;
  input: RefObject<HTMLInputElement | null>;
  act: RowActions;
}

export const TYPE_ICON: Record<string, IconName> = {
  frame: "frame",
  text: "type",
  icon: "star",
  image: "image",
  rect: "square",
  ellipse: "circle",
  path: "pen-tool",
  instance: "component",
};

function classesOf(props: LayerRowProps): string {
  const classes = ["layer-row"];
  if (props.active) classes.push("active");
  if (props.child) classes.push("instance-child");
  if (props.pulsing) classes.push("pulse");
  if (props.dimmed) classes.push("layer-hidden");
  if (props.dragging) classes.push("dragging");
  if (props.zone) classes.push(`drop-${props.zone}`);
  if (props.added) classes.push("state-added");
  return classes.join(" ");
}

function onControl(event: MouseEvent): boolean {
  return (event.target as HTMLElement).closest("input, button, .twisty") !== null;
}

function LayerInput(props: { edit: Editing; input: RefObject<HTMLInputElement | null>; act: RowActions }) {
  const { edit, act } = props;
  return (
    <span class="layer-edit-wrap">
      <input
        class="layer-edit mono"
        type="text"
        ref={props.input}
        spellcheck={false}
        autocomplete="off"
        aria-label={edit.mode === "name" ? "Layer name" : "Layer id"}
        aria-invalid={edit.error ? "true" : undefined}
        data-testid={edit.mode === "name" ? "layer-name-input" : "layer-id-input"}
        value={edit.value}
        onFocus={(event) => event.currentTarget.select()}
        onInput={(event) => act.type(event.currentTarget.value)}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") {
            event.preventDefault();
            act.commit();
          } else if (event.key === "Escape") {
            event.preventDefault();
            act.cancel();
          }
        }}
        onBlur={() => act.leave(edit.id)}
      />
      {edit.error && (
        <span class="layer-edit-error" role="alert" data-testid="layer-edit-error">
          {edit.error}
        </span>
      )}
    </span>
  );
}

export class LayerRow extends Component<LayerRowProps> {
  shouldComponentUpdate(next: LayerRowProps): boolean {
    const now = this.props;
    return (Object.keys(next) as (keyof LayerRowProps)[]).some((key) => next[key] !== now[key]);
  }

  render() {
    const props = this.props;
    const { id, act, edit, hidden } = props;
    return (
      <div
        role="treeitem"
        aria-selected={props.active}
        aria-expanded={props.hasChildren ? props.expanded : undefined}
        class={classesOf(props)}
        data-testid={`layer-${id}`}
        data-layer-id={id}
        data-pulse={props.pulsing ? "true" : undefined}
        style={{ paddingLeft: `${12 + props.depth * 12}px` }}
        onMouseDown={(event) => {
          if (event.button === 0 && !edit && !onControl(event)) act.press(id, event);
        }}
        onClick={() => act.choose(id)}
        onContextMenu={(event) => {
          if (edit) return;
          event.preventDefault();
          act.menu(id, { x: event.clientX, y: event.clientY });
        }}
        onDblClick={(event) => {
          if (!onControl(event)) act.open(id, event.altKey ? "id" : "name");
        }}
      >
        <span
          class="twisty"
          onClick={(event) => {
            if (!props.hasChildren) return;
            event.stopPropagation();
            act.toggle(id, !props.expanded);
          }}
        >
          {props.hasChildren && <Icon name={props.expanded ? "chevron-down" : "chevron-right"} size={12} />}
        </span>
        <span class="kind" title={props.type}>
          <Icon name={TYPE_ICON[props.type] ?? "box"} size={13} />
          <span class="sr-only">{props.type}</span>
        </span>
        {edit ? (
          <LayerInput edit={edit} input={props.input} act={act} />
        ) : (
          <span class="layer-label">
            {props.name && (
              <span class="layer-title" data-testid={`layer-title-${id}`}>
                {props.name}
              </span>
            )}
            <span class="name" title={id}>
              {id}
            </span>
          </span>
        )}
        {props.added && <span class="added-badge">+</span>}
        <PlatformBadge id={id} platform={props.platform} />
        {props.offscreen && <OffscreenBadge testid={`layer-offscreen-${id}`} />}
        {!props.child && !props.root && (
          <button
            type="button"
            class="layer-eye"
            tabIndex={props.active ? 0 : -1}
            aria-pressed={!hidden}
            aria-label={`${hidden ? "Show" : "Hide"} ${id}`}
            title={hidden ? "Show" : "Hide"}
            data-testid={`layer-eye-${id}`}
            onClick={(event) => {
              event.stopPropagation();
              act.show(id, hidden);
            }}
          >
            <Icon name={hidden ? "eye-off" : "eye"} size={13} />
          </button>
        )}
      </div>
    );
  }
}
