import { useEffect, useState } from "preact/hooks";
import { activity, dismissError, navigate, project, status, statusHold } from "../store";
import { Icon } from "../icons";
import { Activity } from "./Activity";
import { activityOpen } from "./activity-state";
import { Problems } from "./ProblemsList";
import { countsOf, problemsOpen, problemsState, startProblems, summaryOf } from "./problems";
import { ago, compareSummary } from "./time";

export function StatusBar() {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => startProblems(), []);

  const state = status.value;
  const last = activity.value[0];
  const summary = compareSummary(project.value?.reports[0]?.summary);
  const hold = statusHold.value;
  const holding = hold.held && state.level === "error" && !state.authFailed;
  const line = state.level === "error" ? (holding ? (hold.later ?? null) : null) : state;
  const found = problemsState.value;
  const counts = countsOf(found.items);
  const tone = found.status !== "ready" ? "unknown" : counts.errors ? "errors" : counts.warnings ? "warnings" : "clean";

  return (
    <footer class="statusbar" data-testid="statusbar">
      {state.live ? (
        <span class="live" data-testid="live-indicator">
          <span class="dot" aria-hidden="true" />
          live
        </span>
      ) : (
        <span class="reconnecting" data-testid="live-indicator">
          <span class="dot" aria-hidden="true" />
          {state.authFailed ? "disconnected" : "reconnecting"}
        </span>
      )}
      {state.level === "error" && state.message && (
        <>
          <span class="sep" aria-hidden="true" />
          <span class="error" role="alert" data-testid="status-error">
            {state.message}
          </span>
          {holding && (
            <button class="link dismiss" aria-label="Dismiss this message" title="Dismiss" data-testid="status-error-dismiss" onClick={dismissError}>
              <Icon name="x" size={12} />
            </button>
          )}
        </>
      )}
      {line && (last || line.message) && (
        <>
          <span class="sep" aria-hidden="true" />
          <span role="status" data-testid="last-activity">
            {line.message ?? "edited"}
            {line.message ? (line.at !== undefined ? ` ${ago(now - line.at)}` : "") : last ? ` ${ago(now - last.time)}` : ""}
          </span>
        </>
      )}
      {summary && (
        <>
          <span class="sep" aria-hidden="true" />
          <button
            class="link"
            data-testid="compare-summary"
            title="Open the newest compare report"
            onClick={() => navigate({ view: "compare", dir: project.value?.reports[0]?.dir ?? null })}
          >
            last compare: {summary}
          </button>
        </>
      )}
      {project.value?.folder && (
        <span class="folder" title={project.value.folder} data-testid="project-folder">
          <bdi>{project.value.folder}</bdi>
        </span>
      )}
      <button
        class={`problems-toggle ${tone}`}
        aria-expanded={problemsOpen.value}
        title="Problems found by validate"
        data-testid="problems-toggle"
        data-errors={counts.errors}
        data-warnings={counts.warnings}
        onClick={() => (problemsOpen.value = !problemsOpen.value)}
      >
        {summaryOf(found)}
      </button>
      <button
        class="activity-toggle"
        aria-expanded={activityOpen.value}
        data-testid="activity-toggle"
        onClick={() => (activityOpen.value = !activityOpen.value)}
      >
        Activity
      </button>
      {activityOpen.value && <Activity now={now} />}
      {problemsOpen.value && <Problems />}
    </footer>
  );
}
