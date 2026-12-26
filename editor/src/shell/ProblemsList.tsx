import { useLayoutEffect } from "preact/hooks";
import { goTo, locate, problemsOpen, problemsState, summaryOf, type Problem } from "./problems";

function where(problem: Problem): string {
  return problem.at ? `${problem.file} ${problem.at}` : problem.file;
}

export function Problems() {
  const state = problemsState.value;
  useLayoutEffect(() => {
    const close = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      problemsOpen.value = false;
      document.querySelector<HTMLElement>('[data-testid="problems-toggle"]')?.focus();
    };
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, []);
  return (
    <div class="problems" role="list" aria-label="Problems found by validate" data-popover data-testid="problems-list">
      {state.status === "failed" && (
        <div class="empty" role="status" data-testid="problems-failed">
          {state.message}
        </div>
      )}
      {state.status === "idle" && <div class="empty">Checking the project</div>}
      {state.status === "ready" && state.items.length === 0 && (
        <div class="empty" data-testid="problems-empty">
          {summaryOf(state)}
        </div>
      )}
      {state.items.map((problem, index) => {
        const reachable = locate(problem) !== null;
        return (
          <div role="listitem" key={`${problem.code}:${problem.file}:${problem.at}:${index}`}>
            <button
              type="button"
              class={`problem ${problem.severity}`}
              data-testid="problem-row"
              data-severity={problem.severity}
              data-code={problem.code}
              disabled={!reachable}
              title={reachable ? "Go to it" : "Nothing to open for this file"}
              onClick={() => goTo(problem)}
            >
              <span class="severity">{problem.severity}</span>
              <span class="body">
                <span class="message">{problem.message}</span>
                <span class="where mono">{where(problem)}</span>
                {problem.hint && <span class="hint">{problem.hint}</span>}
              </span>
            </button>
          </div>
        );
      })}
    </div>
  );
}
