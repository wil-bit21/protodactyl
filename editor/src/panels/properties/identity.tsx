import { useContext } from "preact/hooks";
import { Panel } from "./context";
import { ROLES } from "./choices";
import { Section, SelectField, setOf, TextField, unsetOf } from "./fields";

export function IdentitySection() {
  const { raw } = useContext(Panel);
  return (
    <Section title="Identity" testid="identity">
      <TextField field="name" label="Name" raw={raw.name} set={(value) => setOf("name", value)} unset={unsetOf("name")} />
      <SelectField
        field="role"
        label="Role"
        value={typeof raw.role === "string" ? raw.role : ""}
        rawSet={raw.role !== undefined}
        options={[["", "Not set"], ...ROLES]}
        pick={(value) => (value === "" ? unsetOf("role") : setOf("role", value))}
        unset={unsetOf("role")}
      />
      <TextField
        field="notes"
        label="Notes"
        raw={raw.notes}
        multiline
        newlineOnEnter
        set={(value) => setOf("notes", value)}
        unset={unsetOf("notes")}
      />
      {raw.idSource && (
        <div class="prop-readonly" data-testid="readonly-id-source">
          Id made by the import ({String(raw.idSource)})
        </div>
      )}
    </Section>
  );
}
