import { activityRows } from "../store";
import { ago } from "./time";

export function Activity(props: { now: number }) {
  const rows = activityRows.value;
  return (
    <div class="activity" role="list" aria-label="Recent activity" data-testid="activity-list">
      {rows.length === 0 && <div class="empty">No edits yet</div>}
      {rows.map((row) => (
        <div class={row.undone ? "row undone" : "row"} key={row.id} role="listitem" title={row.title} data-testid="activity-row">
          <span class="who">{row.who}</span>
          <span class="what">{row.what}</span>
          {row.undone && <span class="tag">undone</span>}
          <span class="when">{ago(props.now - row.time)}</span>
        </div>
      ))}
    </div>
  );
}
