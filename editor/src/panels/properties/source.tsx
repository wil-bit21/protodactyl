import { type ComponentType } from "preact";
import { useState } from "preact/hooks";
import { SEED_LIMIT } from "../../defaults";
import { type ChangeSpec, setAssetPath, setPaintKey, setPlaceholderSeed, switchSourceToPlaceholder, unsetPaintKey } from "../../edit-target";
import { IMAGE_FITS, SOURCE_PHOTO_PREFIX, SOURCE_PLACEHOLDER_PREFIX } from "./choices";
import { SelectField, setOf, TextField, unsetOf } from "./fields";
import { PhotoSource, PickPhoto } from "./photo";

export type SourceField = "src" | "fill.src";

interface KindProps {
  field: SourceField;
  src: string;
  fresh: boolean;
}

interface SourceKind {
  id: string;
  label: string;
  offered: boolean;
  matches: (src: string) => boolean;
  enter: (field: SourceField) => ChangeSpec | null;
  Editor: ComponentType<KindProps>;
}

export function seedProblem(text: string): string | null {
  const length = [...text].length;
  if (length === 0) return `Enter a seed of 1 to ${SEED_LIMIT} characters, such as smash-burger`;
  if (length > SEED_LIMIT) return `Use ${SEED_LIMIT} characters or fewer (this is ${length})`;
  return null;
}

function PlaceholderSource(props: KindProps) {
  const seed = props.src.slice(SOURCE_PLACEHOLDER_PREFIX.length);
  return (
    <TextField
      field={`${props.field}.seed`}
      label="Seed"
      raw={seed}
      fallback="smash-burger"
      path
      validate={seedProblem}
      set={(value) => setPlaceholderSeed(props.field, value)}
    />
  );
}

function AssetSource(props: KindProps) {
  return (
    <TextField
      field={props.field}
      label="Path"
      raw={props.fresh ? undefined : props.src}
      fallback="images/hero.png"
      path
      validate={(text) => (text.trim() === "" ? "Enter an asset path such as images/hero.png" : null)}
      set={(value) => setAssetPath(props.field, value.trim(), props.src)}
    />
  );
}

export const SOURCE_KINDS: SourceKind[] = [
  {
    id: "placeholder",
    label: "Placeholder",
    offered: true,
    matches: (src) => src.startsWith(SOURCE_PLACEHOLDER_PREFIX),
    enter: switchSourceToPlaceholder,
    Editor: PlaceholderSource,
  },
  {
    id: "photo",
    label: "Bundled photo",
    offered: false,
    matches: (src) => src.startsWith(SOURCE_PHOTO_PREFIX),
    enter: () => null,
    Editor: PhotoSource,
  },
  {
    id: "asset",
    label: "Asset path",
    offered: true,
    matches: () => true,
    enter: () => null,
    Editor: AssetSource,
  },
];

function kindOf(src: string): SourceKind {
  return SOURCE_KINDS.find((kind) => kind.matches(src)) ?? SOURCE_KINDS[SOURCE_KINDS.length - 1];
}

export function SourceEditor(props: { field: SourceField; src: unknown }) {
  const src = typeof props.src === "string" ? props.src : "";
  const [pending, setPending] = useState<{ kind: string; base: string } | null>(null);
  const chosen = pending && pending.base === src ? SOURCE_KINDS.find((kind) => kind.id === pending.kind) : undefined;
  const current = chosen ?? kindOf(src);
  const options: [string, string][] = SOURCE_KINDS.filter((kind) => kind.offered || kind === current).map((kind) => [kind.id, kind.label]);
  const Editor = current.Editor;
  return (
    <>
      <SelectField
        field={`${props.field}.kind`}
        label="Source"
        value={current.id}
        options={options}
        pick={(value) => {
          const next = SOURCE_KINDS.find((kind) => kind.id === value) ?? current;
          const spec = next.enter(props.field);
          setPending(spec === null ? { kind: next.id, base: src } : null);
          return spec ?? [];
        }}
      />
      <Editor field={props.field} src={src} fresh={chosen !== undefined && chosen !== kindOf(src)} />
      <PickPhoto field={props.field} src={src} />
    </>
  );
}

export function FitField(props: { field: "fit" | "fill.fit"; raw: unknown }) {
  const fill = props.field === "fill.fit";
  return (
    <SelectField
      field={props.field}
      label="Fit"
      value={typeof props.raw === "string" ? props.raw : "cover"}
      rawSet={props.raw !== undefined}
      options={IMAGE_FITS}
      pick={(value) => (fill ? setPaintKey("image", "fit", value) : setOf("fit", value))}
      unset={fill ? unsetPaintKey("image", "fit") : unsetOf("fit")}
    />
  );
}
