import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { editable, NOT_AVAILABLE_HERE, type EditTarget } from "../edit-target";
import { sendPlan, view as senderView } from "../ops";
import { shownTree } from "../state-tree";
import { project, pulses, select, selection } from "../store";
import { EDIT_THE_COMPONENT, type RawNode } from "../tools/drop";
import { isValidId } from "../tools/ids";
import { planMove, planRename, planSetId, planVisible, RENAME_IN_BASE } from "../tools/plans";
import { componentOf, duplicateNode, frameQueue, perform, refusalAlert, removeNode, shownOf } from "../tools/select";
import { showAlert } from "../tools/tool-state";
import { typingTarget } from "../typing";
import { CanvasAlert } from "./CanvasAlert";
import { currentLayout } from "./layout-state";
import { layerMenu, renameRequest } from "./layer-menu";
import { openMenu } from "../shell/ContextMenu";
import { LayerRow, type Editing, type RowActions } from "./LayerRow";
import { HiddenForPlatform } from "./PlatformLayers";
import { layoutForm, withoutOtherForm } from "./platform-model";
import { addedIds, dropForRow, indexRawNames, parentsOf, isInstanceChild, keyNavigate, mergeHidden, rowKind, visibleRows, zoneFor, type DropZone, type NavKey } from "./tree";
import "../tools/tools.css";

const DRAG_START = 4;
const ID_RULE = 'IDs are lowercase letters and digits separated by single hyphens, e.g. "sign-in-button"';

export function nodePathOf(details: unknown): string | null {
  if (!details || typeof details !== "object") return null;
  const record = details as Record<string, unknown>;
  for (const key of ["nodePath", "path", "node"]) {
    if (typeof record[key] === "string" && record[key]) return record[key] as string;
  }
  const diagnostics = record.diagnostics;
  if (Array.isArray(diagnostics)) {
    for (const entry of diagnostics) {
      const path = (entry as { path?: unknown } | null)?.path;
      if (typeof path === "string" && path) return path;
    }
  }
  return null;
}

interface Hover {
  id: string;
  zone: DropZone;
}

export function Layers() {
  const current = selection.value;
  const layout = currentLayout.value;
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [editing, setEditing] = useState<Editing | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const [hover, setHover] = useState<Hover | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const press = useRef<{ id: string; x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const finished = useRef(false);
  const settled = useRef(false);
  const root = layout && layout.screen === current.screen ? layout.layout.root : null;
  const rawScreen = current.screen ? senderView().file(`screens/${current.screen}.json`) : undefined;
  const rawRoot = shownTree(rawScreen, current.state) as RawNode | null;
  const shown = root && layout?.state === current.state ? mergeHidden(root, rawRoot) : root;
  const rows = shown ? visibleRows(withoutOtherForm(shown, rawRoot, layoutForm()), collapsed) : [];
  const names = indexRawNames(rawRoot);
  const badged = new Set<string>();
  let markedAt: number | null = null;
  for (const row of rows) {
    if (markedAt !== null && row.depth > markedAt) continue;
    markedAt = null;
    if (row.node.offscreen) {
      badged.add(row.id);
      markedAt = row.depth;
    }
  }
  const stateRaw = current.screen ? project.value?.files[`screens/${current.screen}.json`] : undefined;
  const added = addedIds(stateRaw as Parameters<typeof addedIds>[0], current.state);
  const pulsing = new Set(pulses.value.filter((entry) => entry.screen === current.screen).flatMap((entry) => entry.ids));
  const targetOf = (id: string): EditTarget | null => (current.screen ? { screen: current.screen, node: id, state: current.state } : null);
  const rootId = shown?.id ?? null;

  const toggle = (id: string, open: boolean) => {
    const next = new Set(collapsed);
    if (open) next.delete(id);
    else next.add(id);
    setCollapsed(next);
  };

  const guard = (id: string): boolean => {
    const target = targetOf(id);
    if (!target) return false;
    if (id.includes(".")) {
      showAlert("layers", refusalAlert(`This node is inside an instance: ${EDIT_THE_COMPONENT}`, id));
      return false;
    }
    if (!editable(target)) {
      showAlert("layers", { message: NOT_AVAILABLE_HERE });
      return false;
    }
    return true;
  };

  const beginEdit = (id: string, mode: "name" | "id") => {
    if (!guard(id)) return;
    if (mode === "id" && current.state !== null) {
      showAlert("layers", { message: RENAME_IN_BASE });
      return;
    }
    showAlert("layers", null);
    settled.current = false;
    const raw = names.get(id);
    setEditing({ id, mode, value: mode === "name" ? (typeof raw?.name === "string" ? raw.name : "") : id, error: null });
  };

  const asked = renameRequest.value;
  useLayoutEffect(() => {
    if (!asked) return;
    renameRequest.value = null;
    beginEdit(asked.id, asked.mode);
  }, [asked]);

  const shownFor = useRef<string | null>(null);
  const wanted = current.node && shown ? `${current.screen}/${current.state ?? ""}/${current.node}` : null;
  useLayoutEffect(() => {
    if (!wanted || !current.node || !shown) {
      if (!current.node) shownFor.current = null;
      return;
    }
    if (shownFor.current === wanted) return;
    const parents = parentsOf(shown, current.node);
    if (!parents) return;
    if (parents.some((id) => collapsed.has(id))) {
      setCollapsed(new Set([...collapsed].filter((id) => !parents.includes(id))));
      return;
    }
    shownFor.current = wanted;
    listRef.current?.querySelector<HTMLElement>(`[data-layer-id="${current.node}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [wanted, shown, collapsed]);

  const commitEdit = async (edit: Editing) => {
    const target = targetOf(edit.id);
    if (!target) return;
    const value = edit.value.trim();
    if (edit.mode === "name") {
      setEditing(null);
      await perform("layers", planRename(target, value));
      return;
    }
    if (!isValidId(value)) {
      setEditing({ ...edit, error: ID_RULE });
      return;
    }
    if (value === edit.id) {
      setEditing(null);
      return;
    }
    const result = await sendPlan(planSetId(target, value));
    if (result.ok) {
      setEditing(null);
      select({ node: value });
      return;
    }
    const path = result.conflict ? null : nodePathOf(result.details);
    const hint = result.conflict ? "" : result.hint ? `. ${result.hint}` : "";
    setEditing({ ...edit, error: `${result.message}${hint}${path ? ` (${path})` : ""}` });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (editing || typingTarget(event.target)) return;
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(event.key)) {
      event.preventDefault();
      const result = keyNavigate(rows, collapsed, current.node, event.key as NavKey);
      if (result.collapse) toggle(result.collapse, false);
      if (result.expand) toggle(result.expand, true);
      if (result.select) select({ node: result.select });
      return;
    }
    if (!current.node) return;
    if (event.key === "F2" || (event.key === "Enter" && !(event.target as HTMLElement).closest("button"))) {
      event.preventDefault();
      beginEdit(current.node, "name");
    } else if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      void removeNode(current.node, "layers");
    } else if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "d") {
      event.preventDefault();
      void duplicateNode(current.node, "layers");
    }
  };

  const onMenuKey = (event: MouseEvent) => {
    if (event.button === 2 || event.target !== event.currentTarget || !current.node || editing) return;
    event.preventDefault();
    const row = listRef.current?.querySelector(".layer-row.active")?.getBoundingClientRect();
    if (row) openMenu({ x: row.left + 24, y: row.bottom }, current.node, layerMenu(current.node, "layers"));
  };

  const rowAt = (x: number, y: number): { id: string; zone: DropZone } | null => {
    const element = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-layer-id]");
    if (!element || !listRef.current?.contains(element)) return null;
    const id = element.dataset.layerId!;
    const box = element.getBoundingClientRect();
    return { id, zone: zoneFor((y - box.top) / (box.height || 1), rowKind(names.get(id))) };
  };

  const live = useRef({ rowAt, guard, targetOf, rawRoot, rootId });
  live.current = { rowAt, guard, targetOf, rawRoot, rootId };

  useEffect(() => {
    const frames = frameQueue();
    const abandon = () => {
      frames.drop();
      press.current = null;
      dragged.current = false;
      setDragging(null);
      setHover(null);
    };
    const move = (event: MouseEvent) => {
      if (!press.current) return;
      if (event.buttons === 0) {
        abandon();
        return;
      }
      frames.schedule(() => step(event));
    };
    const step = (event: MouseEvent) => {
      const start = press.current;
      if (!start) return;
      if (!dragged.current) {
        if (Math.hypot(event.clientX - start.x, event.clientY - start.y) < DRAG_START) return;
        if (!live.current.guard(start.id) || start.id === live.current.rootId) {
          press.current = null;
          return;
        }
        dragged.current = true;
        showAlert("layers", null);
        setDragging(start.id);
      }
      setHover(live.current.rowAt(event.clientX, event.clientY));
    };
    const up = (event: MouseEvent) => {
      frames.flush();
      const start = press.current;
      press.current = null;
      if (!start || !dragged.current) return;
      const at = live.current.rowAt(event.clientX, event.clientY);
      const { rawRoot, targetOf } = live.current;
      setDragging(null);
      setHover(null);
      finished.current = true;
      setTimeout(() => {
        finished.current = false;
        dragged.current = false;
      }, 0);
      if (!at || !rawRoot) return;
      const drop = dropForRow(rawRoot, start.id, at.id, at.zone);
      if ("noop" in drop) return;
      if ("refused" in drop) {
        showAlert("layers", refusalAlert(drop.refused, drop.node ?? start.id));
        return;
      }
      const target = targetOf(start.id);
      if (!target) return;
      void perform("layers", planMove(target, { id: start.id, parent: drop.parent, anchor: drop.anchor, shown: shownOf(target.screen) }), { component: componentOf(start.id) });
    };
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !press.current) return;
      abandon();
    };
    const lost = () => {
      if (press.current) abandon();
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    window.addEventListener("keydown", cancel, true);
    window.addEventListener("blur", lost);
    window.addEventListener("pointercancel", lost);
    window.addEventListener("contextmenu", lost);
    return () => {
      frames.drop();
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("keydown", cancel, true);
      window.removeEventListener("blur", lost);
      window.removeEventListener("pointercancel", lost);
      window.removeEventListener("contextmenu", lost);
    };
  }, []);

  const inputRef = useRef<HTMLInputElement>(null);
  const editKey = editing ? `${editing.id}:${editing.mode}` : null;
  useLayoutEffect(() => {
    if (editKey === null) return;
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [editKey]);

  const now: RowActions = {
    press: (id, event) => {
      if (editing) listRef.current?.focus();
      event.preventDefault();
      press.current = { id, x: event.clientX, y: event.clientY };
      dragged.current = false;
    },
    choose: (id) => {
      if (finished.current) return;
      select({ node: id });
      listRef.current?.focus();
    },
    open: beginEdit,
    menu: (id, at) => {
      if (editing) return;
      select({ node: id });
      listRef.current?.focus();
      openMenu(at, id, layerMenu(id, "layers"));
    },
    toggle,
    show: (id, visible) => {
      if (!guard(id)) return;
      const target = targetOf(id);
      if (target) void perform("layers", planVisible(target, visible));
    },
    type: (value) => {
      if (editing) setEditing({ ...editing, value, error: null });
    },
    commit: () => {
      if (!editing) return;
      settled.current = editing.mode === "name";
      void commitEdit(editing);
    },
    cancel: () => {
      settled.current = true;
      setEditing(null);
      listRef.current?.focus();
    },
    leave: (id) => {
      if (settled.current || editing?.id !== id || editing.error) return;
      settled.current = true;
      const typed = editing.value.trim();
      const name = names.get(id)?.name;
      if (editing.mode === "name" && typed && typed !== (typeof name === "string" ? name : "")) void commitEdit(editing);
      else setEditing(null);
    },
  };
  const latest = useRef(now);
  latest.current = now;
  const [act] = useState<RowActions>(() => ({
    press: (id, event) => latest.current.press(id, event),
    choose: (id) => latest.current.choose(id),
    open: (id, mode) => latest.current.open(id, mode),
    menu: (id, at) => latest.current.menu(id, at),
    toggle: (id, open) => latest.current.toggle(id, open),
    show: (id, visible) => latest.current.show(id, visible),
    type: (value) => latest.current.type(value),
    commit: () => latest.current.commit(),
    cancel: () => latest.current.cancel(),
    leave: (id) => latest.current.leave(id),
  }));

  return (
    <section data-testid="layers-panel">
      <CanvasAlert place="layers" />
      <div class="rows" ref={listRef} role="tree" tabIndex={0} aria-label="Layers" onKeyDown={onKeyDown} onContextMenu={onMenuKey} onDragStart={(event) => event.preventDefault()}>
        {rows.length === 0 && <div class="empty">{current.screen ? "No layout" : "Select a screen"}</div>}
        {rows.map((row) => {
          const raw = names.get(row.id);
          return (
            <LayerRow
              key={row.id}
              id={row.id}
              type={row.node.type}
              depth={row.depth}
              hasChildren={row.hasChildren}
              expanded={row.expanded}
              active={current.node === row.id}
              child={isInstanceChild(row.id)}
              root={row.id === rootId}
              dimmed={row.hidden}
              hidden={row.hidden || raw?.visible === false}
              pulsing={pulsing.has(row.id)}
              dragging={dragging === row.id}
              zone={hover?.id === row.id ? hover.zone : null}
              added={added.has(row.id)}
              platform={row.node.platform ?? raw?.platform}
              offscreen={badged.has(row.id)}
              name={typeof raw?.name === "string" && raw.name ? raw.name : null}
              edit={editing?.id === row.id ? editing : null}
              input={inputRef}
              act={act}
            />
          );
        })}
      </div>
      <HiddenForPlatform />
    </section>
  );
}
