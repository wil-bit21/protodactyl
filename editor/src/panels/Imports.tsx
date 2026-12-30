import { signal } from "@preact/signals";
import { useEffect } from "preact/hooks";
import { navigate, project, select, selection, viewDir } from "../store";
import { ScreenCanvas } from "./Canvas";
import { importRows, loadImportReport, lowConfidenceIds, type ImportReport } from "./compare-model";
import { currentLayout } from "./layout-state";

type Load = { status: "idle" } | { status: "loading"; dir: string } | { status: "error"; dir: string; message: string } | { status: "ready"; dir: string; report: ImportReport };

export const importLoad = signal<Load>({ status: "idle" });

export function Imports() {
  const dir = viewDir.value;
  const entries = project.value?.imports ?? [];
  const latest = entries[0]?.dir ?? null;
  const load = importLoad.value;

  useEffect(() => {
    if (!dir && latest) navigate({ dir: latest });
  }, [dir, latest]);

  useEffect(() => {
    if (!dir) {
      importLoad.value = { status: "idle" };
      return;
    }
    let live = true;
    importLoad.value = { status: "loading", dir };
    void loadImportReport(dir).then((result) => {
      if (!live) return;
      importLoad.value = result.ok ? { status: "ready", dir, report: result.report } : { status: "error", dir, message: result.message };
    });
    return () => {
      live = false;
    };
  }, [dir]);

  const report = load.status === "ready" && load.dir === dir ? load.report : null;

  useEffect(() => {
    if (!report) return;
    select({ screen: report.screen, state: null, node: selection.value.screen === report.screen ? selection.value.node : null });
  }, [report]);

  if (!dir) {
    return (
      <div class="compare-message empty" data-testid="import-empty">
        <p>No import reports yet. Run <code>protodactyl import web &lt;screen&gt; --capture &lt;dir&gt;</code> to create one.</p>
      </div>
    );
  }
  if (load.status === "error" && load.dir === dir) {
    return (
      <div class="compare-message error" role="alert" data-testid="import-error">
        {load.message}
      </div>
    );
  }
  if (!report) {
    return (
      <div class="compare-message empty" data-testid="import-loading">
        Loading import report {dir}
      </div>
    );
  }
  const ready = currentLayout.value?.screen === report.screen;
  return (
    <div class="import-view" data-testid="import-view" data-ready={ready ? "true" : "false"}>
      <ScreenCanvas markIds={lowConfidenceIds(report)} editing={false} />
    </div>
  );
}

function Row(props: { id: string; node: string; children: preact.ComponentChildren }) {
  const active = selection.value.node === props.node;
  return (
    <button
      class={`import-row ${active ? "active" : ""}`}
      aria-pressed={active}
      data-testid={`import-row-${props.id}`}
      onClick={() => select({ node: props.node })}
    >
      {props.children}
    </button>
  );
}

export function ImportPanel() {
  const load = importLoad.value;
  const dir = viewDir.value;
  const report = load.status === "ready" && load.dir === dir ? load.report : null;
  if (!report) {
    return (
      <div class="report-panel" data-testid="import-panel">
        <div class="panel-head label">Import</div>
        <div class="empty">{load.status === "error" ? "Report unavailable" : "No report"}</div>
      </div>
    );
  }
  const rows = importRows(report);
  return (
    <div class="report-panel" data-testid="import-panel">
      <div class="panel-head label">Import</div>
      <div class="report-meta">
        {report.screen} · {report.source}
        {report.adapter ? ` · ${report.adapter}` : ""}
      </div>
      <section data-testid="import-low">
        <div class="finding-group label sev-warn">Low-confidence containers ({rows.low.length})</div>
        {rows.low.length === 0 && <div class="empty">None.</div>}
        {rows.low.map((row) => (
          <Row key={row.node} id={`low-${row.node}`} node={row.node}>
            <span class="mono finding-node">{row.node}</span>
            {row.note && <span class="finding-hint">{row.note}</span>}
          </Row>
        ))}
      </section>
      <section data-testid="import-generated">
        <div class="finding-group label">Generated ids ({rows.generated.length})</div>
        {rows.generated.length === 0 && <div class="empty">None.</div>}
        {rows.generated.map((row) => (
          <Row key={row.node} id={`generated-${row.node}`} node={row.node}>
            <span class="mono finding-node">{row.node}</span>
            <span class="finding-hint">{row.source}</span>
          </Row>
        ))}
      </section>
      <section data-testid="import-tokens">
        <div class="finding-group label">
          Tokens ({report.tokens.matched} matched, {rows.unmatched.length} unmatched, {rows.inferred.length} inferred)
        </div>
        {rows.unmatched.map((row) => (
          <Row key={`${row.node}.${row.field}`} id={`unmatched-${row.node}`} node={row.node}>
            <span class="mono finding-node">{row.node}</span>
            <span class="mono finding-values">
              {row.field}: {row.value}
            </span>
            <span class="finding-hint">unmatched</span>
          </Row>
        ))}
        {rows.inferred.map((row) => (
          <div class="import-static" key={row.path} data-testid={`import-inferred-${row.path}`}>
            <span class="mono finding-node">{row.path}</span>
            <span class="mono finding-values">{row.value}</span>
            <span class="finding-hint">inferred, {row.uses} uses</span>
          </div>
        ))}
      </section>
      <section data-testid="import-candidates">
        <div class="finding-group label">Component candidates ({rows.candidates.length})</div>
        {rows.candidates.length === 0 && <div class="empty">None.</div>}
        {rows.candidates.map((candidate) => (
          <div class="import-static" key={candidate.signature}>
            <span class="mono finding-node">{candidate.signature}</span>
            <span class="finding-hint">{candidate.count} uses</span>
            <span class="candidate-nodes">
              {candidate.nodes.map((node) => (
                <Row key={node} id={`candidate-${node}`} node={node}>
                  <span class="mono finding-node">{node}</span>
                </Row>
              ))}
            </span>
          </div>
        ))}
      </section>
      {report.notes.length > 0 && (
        <section>
          <div class="finding-group label">Notes</div>
          {report.notes.map((note, index) => (
            <div class="report-note" key={index}>
              {note}
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
