import { useContext } from "preact/hooks";
import { Panel } from "./context";
import { Section } from "./fields";
import { FitField, SourceEditor } from "./source";

export function ImageSection() {
  const { raw } = useContext(Panel);
  return (
    <Section title="Image" testid="image">
      <SourceEditor field="src" src={raw.src} />
      <FitField field="fit" raw={raw.fit} />
    </Section>
  );
}
