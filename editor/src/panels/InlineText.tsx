import { useLayoutEffect, useRef } from "preact/hooks";
import type { TextLook } from "../tools/text";
import "../tools/tools.css";

const ROUNDING = 1;

function drawnStyle(look: TextLook, zoom: number): Record<string, string> {
  return {
    width: "max-content",
    maxWidth: `${look.maxWidth * zoom + ROUNDING}px`,
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
    fontFamily: `"${look.family.replace(/["\\]/g, "")}", var(--font-ui)`,
    fontWeight: `${look.weight}`,
    lineHeight: `${look.line * zoom}px`,
    letterSpacing: `${look.spacing * zoom}px`,
    textAlign: look.align,
  };
}

export interface InlineTextProps {
  left: number;
  top: number;
  width: number;
  height: number;
  fontSize: number;
  look?: TextLook;
  zoom?: number;
  initial: string;
  testid: string;
  onCommit: (text: string) => void;
  onCancel: () => void;
}

export function InlineText(props: InlineTextProps) {
  const ref = useRef<HTMLDivElement>(null);
  const done = useRef(false);

  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    element.textContent = props.initial;
    element.focus();
    const range = document.createRange();
    range.selectNodeContents(element);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  }, []);

  const finish = (commit: boolean) => {
    if (done.current) return;
    done.current = true;
    const text = ref.current?.textContent ?? "";
    if (commit) props.onCommit(text);
    else props.onCancel();
  };

  return (
    <div
      ref={ref}
      class="tool-inline"
      role="textbox"
      aria-label="Edit text"
      contentEditable
      spellcheck={false}
      data-testid={props.testid}
      style={{ left: `${props.left}px`, top: `${props.top}px`, minWidth: `${Math.max(24, props.width)}px`, minHeight: `${Math.max(12, props.height)}px`, fontSize: `${props.fontSize}px`, ...(props.look ? drawnStyle(props.look, props.zoom ?? 1) : {}) }}
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => event.stopPropagation()}
      onDblClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          finish(true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          finish(false);
        }
      }}
      onBlur={() => finish(true)}
    />
  );
}
