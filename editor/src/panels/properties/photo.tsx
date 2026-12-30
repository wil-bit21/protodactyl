import { Icon } from "../../icons";
import { useContext, useRef, useState } from "preact/hooks";
import { problemsState } from "../../shell/problems";
import { PhotoPicker } from "../PhotoPicker";
import { describePhoto, preloadPhoto, replaceWithPhoto, unknownPhoto } from "../photo-model";
import { SOURCE_PHOTO_PREFIX } from "./choices";
import { Panel } from "./context";

interface PhotoProps {
  field: "src" | "fill.src";
  src: string;
}

interface OwnPick {
  place: string;
  over: string;
  src: string;
}

export function PhotoSource(props: PhotoProps) {
  const { node, target } = useContext(Panel);
  const shown = describePhoto(props.src, node.photo);
  const file = target.component ? `components/${target.component}.json` : `screens/${target.screen}.json`;
  const problem = shown ? null : unknownPhoto(problemsState.value.items, file, props.src);
  return (
    <div class="photo-source">
      <div class="prop-readonly prop-wrap" title={props.src} data-testid={`source-photo-${props.field}`}>
        {shown && <span>{`${shown.title} \u00b7 `}</span>}
        <span class="mono">{`bundled photo ${shown?.request ?? props.src}`}</span>
      </div>
      {problem && (
        <div class="prop-error" role="alert" data-testid={`photo-problem-${props.field}`}>
          <Icon name="triangle-alert" size={13} />
          <span class="prop-error-message">{problem.message}</span>
          {problem.hint && <span class="prop-error-hint">{problem.hint}</span>}
        </div>
      )}
    </div>
  );
}

export function PickPhoto(props: PhotoProps) {
  const ctx = useContext(Panel);
  const [seen, setSeen] = useState<string | null>(null);
  const last = useRef<OwnPick | null>(null);
  const { component, screen, state, node } = ctx.target;
  const place = JSON.stringify([component ?? null, screen, state, node, props.field]);
  const pick = async (src: string) => {
    const over = seen ?? "";
    const own = last.current?.place === place && last.current.over === over ? last.current.src : null;
    const spec = replaceWithPhoto(props.field, over, src, own);
    setSeen(null);
    await preloadPhoto(src);
    const mine: OwnPick = { place, over, src };
    const before = last.current;
    last.current = mine;
    if (!(await ctx.commit(`${props.field}.kind`, spec)) && last.current === mine) last.current = before;
  };
  return (
    <>
      <button type="button" class="text-button" aria-haspopup="dialog" data-testid={`pick-photo-${props.field}`} onClick={() => setSeen(props.src)}>
        Pick photo
      </button>
      {seen !== null && (
        <PhotoPicker current={ctx.node.photo?.id ?? (seen.startsWith(SOURCE_PHOTO_PREFIX) ? seen.slice(SOURCE_PHOTO_PREFIX.length) : null)} onPick={(src) => void pick(src)} onClose={() => setSeen(null)} />
      )}
    </>
  );
}
