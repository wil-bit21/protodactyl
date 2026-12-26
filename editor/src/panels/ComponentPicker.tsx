import { useEffect, useRef, useState } from "preact/hooks";
import { project } from "../store";
import { trapTab } from "./picker-keys";
import { pickComponent } from "../tools/instance";
import { componentPickerOpen, setTool } from "../tools/tool-state";
import "../tools/tools.css";

export function ComponentPicker() {
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const ids = Object.keys(project.value?.components ?? {}).sort();
  const shown = ids.filter((id) => id.includes(query.trim().toLowerCase()));

  useEffect(() => {
    input.current?.focus();
  }, []);

  const close = () => {
    componentPickerOpen.value = false;
    setTool("select");
  };

  const choose = (id: string) => {
    componentPickerOpen.value = false;
    pickComponent(id);
  };

  return (
    <div
      ref={root}
      class="tool-popover"
      role="dialog"
      aria-label="Choose a component"
      data-popover
      data-testid="component-picker"
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          close();
        } else if (event.key === "Tab") trapTab(event, root.current);
        else if (event.key === "Enter" && event.target === input.current && shown.length) {
          event.preventDefault();
          choose(shown[0]);
        }
      }}
    >
      <input
        ref={input}
        type="text"
        class="mono"
        aria-label="Filter components"
        placeholder="Filter components"
        autocomplete="off"
        spellcheck={false}
        data-testid="component-filter"
        value={query}
        onInput={(event) => setQuery(event.currentTarget.value)}
      />
      {shown.length === 0 && <div class="tool-popover-head">{ids.length ? "No component matches" : "This project has no components yet"}</div>}
      {shown.map((id) => (
        <button type="button" class="tool-menu-item" data-testid={`component-option-${id}`} onClick={() => choose(id)}>
          <span class="mono">{id}</span>
        </button>
      ))}
      <button type="button" class="tool-menu-item" data-testid="component-close" onClick={close}>
        Cancel
      </button>
    </div>
  );
}
