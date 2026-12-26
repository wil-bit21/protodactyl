import { useContext } from "preact/hooks";
import { TEXT_DECORATIONS } from "./choices";
import { Panel, type Raw } from "./context";
import { BoundChip, isReference, Row, Section, SelectField, setOf, TextField, unsetOf, ValueField } from "./fields";

export function TextSection() {
  const ctx = useContext(Panel);
  const { raw, node } = ctx;
  const style = raw.style;
  const reference = isReference(style) ? style : null;
  const inline: Raw = style && typeof style === "object" ? style : {};
  const resolvedStyle = (node.resolved.textStyle ?? {}) as Raw;
  const weights: [string, string][] = [100, 200, 300, 400, 500, 600, 700, 800, 900].map((weight) => [String(weight), String(weight)]);
  const detach = (value: unknown) => {
    if (value && typeof value === "object") ctx.commit("style", setOf("style", value));
  };
  return (
    <Section title="Text" testid="text">
      <TextField
        field="text"
        label="Content"
        raw={raw.text}
        multiline
        allowEmpty
        set={(value) => setOf("text", value)}
      />
      <Row
        label="Style"
        field="style"
        token={{
          type: "typography",
          current: reference,
          onBind: (value) => void ctx.commit("style", setOf("style", value)),
          onDetach: detach,
        }}
        reset={style !== undefined ? () => void ctx.commit("style", unsetOf("style")) : undefined}
      >
        {reference ? <BoundChip reference={reference} type="typography" /> : <span class="prop-muted">{style ? "Custom" : "Default"}</span>}
      </Row>
      {!reference && (
        <>
          <TextField
            field="style.fontFamily"
            label="Font"
            raw={inline.fontFamily}
            fallback={typeof resolvedStyle.fontFamily === "string" ? resolvedStyle.fontFamily : undefined}
            set={(value) => setOf("style.fontFamily", value)}
            unset={unsetOf("style.fontFamily")}
          />
          <ValueField
            field="style.fontSize"
            label="Size"
            raw={inline.fontSize}
            fallback={typeof resolvedStyle.fontSize === "number" ? resolvedStyle.fontSize : undefined}
            min={1}
            set={(value) => setOf("style.fontSize", value)}
            unset={unsetOf("style.fontSize")}
          />
          <SelectField
            field="style.fontWeight"
            label="Weight"
            value={inline.fontWeight === undefined ? "" : String(inline.fontWeight)}
            rawSet={inline.fontWeight !== undefined}
            options={[["", "Default"], ...weights]}
            pick={(value) => (value === "" ? unsetOf("style.fontWeight") : setOf("style.fontWeight", Number(value)))}
            unset={unsetOf("style.fontWeight")}
          />
          <ValueField
            field="style.lineHeight"
            label="Line height"
            raw={inline.lineHeight}
            fallback={typeof resolvedStyle.lineHeight === "number" ? resolvedStyle.lineHeight : undefined}
            min={0}
            set={(value) => setOf("style.lineHeight", value)}
            unset={unsetOf("style.lineHeight")}
          />
          <ValueField
            field="style.letterSpacing"
            label="Letter spacing"
            raw={inline.letterSpacing}
            fallback={0}
            set={(value) => setOf("style.letterSpacing", value)}
            unset={unsetOf("style.letterSpacing")}
          />
        </>
      )}
      <SelectField
        field="align"
        label="Align"
        value={raw.align ?? ""}
        rawSet={raw.align !== undefined}
        options={[
          ["", "Default"],
          ["left", "Left"],
          ["center", "Center"],
          ["right", "Right"],
          ["justify", "Justify"],
        ]}
        pick={(value) => (value === "" ? unsetOf("align") : setOf("align", value))}
        unset={unsetOf("align")}
      />
      <ValueField
        field="maxLines"
        label="Max lines"
        raw={raw.maxLines}
        min={1}
        integer
        set={(value) => setOf("maxLines", value)}
        unset={unsetOf("maxLines")}
      />
      <SelectField
        field="overflow"
        label="Overflow"
        value={raw.overflow ?? ""}
        rawSet={raw.overflow !== undefined}
        options={[
          ["", "Default"],
          ["clip", "Clip"],
          ["ellipsis", "Ellipsis"],
        ]}
        pick={(value) => (value === "" ? unsetOf("overflow") : setOf("overflow", value))}
        unset={unsetOf("overflow")}
      />
      <SelectField
        field="textDecoration"
        label="Decoration"
        value={typeof raw.textDecoration === "string" ? raw.textDecoration : ""}
        rawSet={raw.textDecoration !== undefined}
        options={[["", "Not set"], ...TEXT_DECORATIONS]}
        pick={(value) => (value === "" ? unsetOf("textDecoration") : setOf("textDecoration", value))}
        unset={unsetOf("textDecoration")}
      />
    </Section>
  );
}
