import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { getFileBytes } from "../api";
import { renderer } from "../renderer";
import type { RenderImage } from "../renderer";
import { assetRev, rendererRev } from "../session";
import { navigate, project, select, selection, viewDir } from "../store";
import { CanvasView } from "./Canvas";
import {
  REPORTS_ROOT,
  boxOnCapture,
  boxOnMockup,
  dateText,
  findingValue,
  groupFindings,
  loadReport,
  reportFile,
  reportName,
  stateOf,
  summaryLine,
  type CaptureInfo,
  type CompareReport,
  type Finding,
} from "./compare-model";
import { findNode, type Box, type LayoutResult } from "./geometry";
import { currentLayout } from "./layout-state";
import { decodePng } from "./png";

export type CompareMode = "side-by-side" | "overlay" | "heatmap";

interface Ready {
  dir: string;
  report: CompareReport;
  capture: CaptureInfo | null;
  mockup: RenderImage | null;
  captureImage: RenderImage | null;
  heatmap: RenderImage | null;
}

type Load = { status: "idle" } | { status: "loading"; dir: string } | { status: "error"; dir: string; message: string } | ({ status: "ready" } & Ready);

export const compareLoad = signal<Load>({ status: "idle" });
export const findingIndex = signal<number | null>(null);

const GUTTER_PX = 16;

async function optionalImage(dir: string, file: string): Promise<RenderImage | null> {
  try {
    return await decodePng(await getFileBytes(reportFile(REPORTS_ROOT, dir, file)));
  } catch {
    return null;
  }
}

async function loadAll(dir: string): Promise<Load> {
  const result = await loadReport(dir);
  if (!result.ok) return { status: "error", dir, message: result.message };
  const [mockup, captureImage, heatmap] = await Promise.all([
    optionalImage(dir, "mockup.png"),
    optionalImage(dir, "capture.png"),
    optionalImage(dir, "heatmap.png"),
  ]);
  return { status: "ready", dir, report: result.report, capture: result.capture, mockup, captureImage, heatmap };
}

export function severityClass(severity: string): string {
  return `sev-${severity}`;
}

function PaneCanvas(props: { image: RenderImage; density: number; testId: string; left: number; opacity?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    canvas.width = props.image.width;
    canvas.height = props.image.height;
    canvas.getContext("2d")?.putImageData(new ImageData(props.image.rgba as Uint8ClampedArray<ArrayBuffer>, props.image.width, props.image.height), 0, 0);
  }, [props.image]);
  return (
    <canvas
      ref={ref}
      class="compare-pane"
      data-testid={props.testId}
      style={{
        left: `${props.left}px`,
        width: `${props.image.width / props.density}px`,
        height: `${props.image.height / props.density}px`,
        opacity: props.opacity === undefined ? undefined : String(props.opacity),
      }}
    />
  );
}

function OutlineLayer(props: { image: RenderImage; density: number; left: number; box: Box; severity: string; testId: string }) {
  const [x, y, w, h] = props.box;
  return (
    <svg
      class="compare-outline-layer"
      aria-hidden="true"
      viewBox={`0 0 ${props.image.width} ${props.image.height}`}
      preserveAspectRatio="none"
      style={{ left: `${props.left}px`, width: `${props.image.width / props.density}px`, height: `${props.image.height / props.density}px` }}
    >
      <rect class={`outline ${severityClass(props.severity)}`} data-testid={props.testId} x={x} y={y} width={w} height={h} />
    </svg>
  );
}

function activeFinding(report: CompareReport, node: string | null): Finding | null {
  const index = findingIndex.value;
  if (index !== null && report.findings[index]?.node === node) return report.findings[index];
  return report.findings.find((finding) => finding.node === node) ?? null;
}

export function Compare() {
  const dir = viewDir.value;
  const reports = project.value?.reports ?? [];
  const latest = reports[0]?.dir ?? null;
  const load = compareLoad.value;
  const revision = rendererRev.value;
  const assets = assetRev.value;
  const [mode, setMode] = useState<CompareMode>("side-by-side");
  const [opacity, setOpacity] = useState(50);
  const [layout, setLayout] = useState<LayoutResult | null>(null);
  const [layoutError, setLayoutError] = useState<string | null>(null);

  useEffect(() => {
    if (!dir && latest) navigate({ dir: latest });
  }, [dir, latest]);

  useEffect(() => {
    if (!dir) {
      compareLoad.value = { status: "idle" };
      return;
    }
    let live = true;
    findingIndex.value = null;
    compareLoad.value = { status: "loading", dir };
    void loadAll(dir).then((result) => {
      if (live) compareLoad.value = result;
    });
    return () => {
      live = false;
    };
  }, [dir]);

  const report = load.status === "ready" && load.dir === dir ? load.report : null;

  useEffect(() => {
    if (!report) return;
    select({ screen: report.screen, state: stateOf(report), node: selection.value.screen === report.screen ? selection.value.node : null });
  }, [report]);

  useEffect(() => {
    if (!report || revision === null) {
      setLayout(null);
      return;
    }
    try {
      const result = renderer.layout({ screen: report.screen, state: stateOf(report), mode: report.mode, device: report.device }) as LayoutResult;
      setLayout(result);
      setLayoutError(null);
      currentLayout.value = { screen: report.screen, state: stateOf(report), layout: result };
    } catch (failure) {
      setLayout(null);
      const detail = failure as { message?: string };
      setLayoutError(detail?.message ?? String(failure));
    }
  }, [report, revision, assets]);

  if (!dir) {
    return (
      <div class="compare-message empty" data-testid="compare-empty">
        <p>No compare reports yet. Run <code>protodactyl compare &lt;screen&gt; --capture &lt;dir&gt;</code> to create one.</p>
      </div>
    );
  }
  if (load.status === "error" && load.dir === dir) {
    return (
      <div class="compare-message error" role="alert" data-testid="compare-error">
        {load.message}
      </div>
    );
  }
  if (!report || load.status !== "ready") {
    return (
      <div class="compare-message empty" data-testid="compare-loading">
        Loading report {dir}
      </div>
    );
  }

  const mockup = load.mockup;
  if (!mockup) {
    return (
      <div class="compare-message error" role="alert" data-testid="compare-error">
        Compare report "{dir}" has no readable mockup.png.
      </div>
    );
  }

  const captureImage = load.captureImage;
  const heatmap = load.heatmap;
  const captureDensity = load.capture?.viewport?.density ?? (layout ? mockup.width / layout.width : 1);
  const mockupDensity = captureDensity;
  const mockupWidth = mockup.width / mockupDensity;
  const mockupHeight = mockup.height / mockupDensity;
  const gutter = GUTTER_PX / mockupDensity;
  const captureWidth = captureImage ? captureImage.width / captureDensity : 0;
  const captureHeight = captureImage ? captureImage.height / captureDensity : 0;
  const effective: CompareMode = mode === "overlay" && !captureImage ? "side-by-side" : mode === "heatmap" && !heatmap ? "side-by-side" : mode;
  const sideBySide = effective === "side-by-side" && captureImage !== null;
  const baseImage = effective === "heatmap" && heatmap ? heatmap : mockup;
  const extent = sideBySide
    ? { width: mockupWidth + gutter + captureWidth, height: Math.max(mockupHeight, captureHeight) }
    : { width: mockupWidth, height: mockupHeight };

  const node = selection.value.node;
  const target = findNode(layout?.root ?? null, node);
  const finding = activeFinding(report, node);
  const severity = finding?.severity ?? "accent";
  const mockupBox = target ? boxOnMockup(target.box, mockupDensity) : null;
  const captureBox = mockupBox ? boxOnCapture(mockupBox, mockupDensity, captureDensity) : null;
  const captureLeft = sideBySide ? mockupWidth + gutter : 0;
  const showCapture = captureImage !== null && effective !== "heatmap";

  const modes: { id: CompareMode; label: string; disabled: boolean }[] = [
    { id: "side-by-side", label: "Side by side", disabled: false },
    { id: "overlay", label: "Overlay", disabled: !captureImage },
    { id: "heatmap", label: "Heatmap", disabled: !heatmap },
  ];

  return (
    <div class="compare-view" data-testid="compare-view" data-ready="true" data-mode={effective} data-density={String(captureDensity)}>
      <CanvasView
        image={baseImage}
        scale={mockupDensity}
        offset={0}
        layout={layout?.root ?? null}
        selectedId={null}
        pulseIds={[]}
        fitKey={`${dir}|${effective}`}
        extent={extent}
        onSelect={(id) => {
          const index = report.findings.findIndex((entry) => entry.node === id);
          findingIndex.value = index === -1 ? null : index;
          select({ node: id });
        }}
        toolbar={
          <div
            class="canvas-toolbar compare-toolbar"
            role="group"
            aria-label="Compare mode"
            onClick={(event) => event.stopPropagation()}
            onPointerDown={(event) => event.stopPropagation()}
          >
            <span class="select">
              <select
                class="picker"
                aria-label="Report"
                data-testid="compare-report"
                value={dir}
                onChange={(event) => navigate({ dir: event.currentTarget.value })}
              >
                {!reports.some((entry) => entry.dir === dir) && <option value={dir}>{dir}</option>}
                {reports.map((entry) => (
                  <option key={entry.dir} value={entry.dir}>
                    {reportName(entry)}
                  </option>
                ))}
              </select>
            </span>
            {modes.map((entry) => (
              <button
                key={entry.id}
                class={effective === entry.id ? "active" : ""}
                aria-pressed={effective === entry.id}
                disabled={entry.disabled}
                data-testid={`compare-mode-${entry.id === "side-by-side" ? "side" : entry.id}`}
                onClick={() => setMode(entry.id)}
              >
                {entry.label}
              </button>
            ))}
            {effective === "overlay" && (
              <label class="opacity">
                <span class="percent">{opacity}%</span>
                <input
                  type="range"
                  class="slider"
                  min="0"
                  max="100"
                  value={opacity}
                  aria-label="Capture opacity"
                  data-testid="compare-opacity"
                  onInput={(event) => setOpacity(Number(event.currentTarget.value))}
                />
              </label>
            )}
          </div>
        }
        stage={
          <>
            <span class="compare-pane-name" data-testid="compare-name-mockup" style={{ left: "0px", top: `${mockupHeight}px` }}>
              {effective === "heatmap" ? "Differences" : effective === "overlay" ? "App over mockup" : "Mockup"}
            </span>
            {sideBySide && (
              <span class="compare-pane-name" data-testid="compare-name-app" style={{ left: `${captureLeft}px`, top: `${captureHeight}px` }}>
                App
              </span>
            )}
            {showCapture && captureImage && (
              <div data-testid="compare-capture-pane" class="compare-capture" style={{ opacity: effective === "overlay" ? String(opacity / 100) : undefined }}>
                <PaneCanvas image={captureImage} density={captureDensity} testId="compare-capture-image" left={captureLeft} />
              </div>
            )}
            {mockupBox && <OutlineLayer image={baseImage} density={mockupDensity} left={0} box={mockupBox} severity={severity} testId="compare-outline-mockup" />}
            {mockupBox && captureBox && showCapture && captureImage && (
              <OutlineLayer image={captureImage} density={captureDensity} left={captureLeft} box={captureBox} severity={severity} testId="compare-outline-capture" />
            )}
          </>
        }
      />
      {layoutError && (
        <div class="canvas-error" data-testid="compare-layout-error">
          {layoutError}
        </div>
      )}
      {!captureImage && (
        <div class="compare-note" data-testid="compare-no-capture">
          This report has no capture image (structural capture).
        </div>
      )}
    </div>
  );
}

export function CompareFindings() {
  const load = compareLoad.value;
  const dir = viewDir.value;
  const report = load.status === "ready" && load.dir === dir ? load.report : null;
  const node = selection.value.node;

  return (
    <div class="report-panel" data-testid="findings-panel">
      <div class="panel-head label">Findings</div>
      {!report && <div class="empty">{load.status === "error" ? "Report unavailable" : "No report"}</div>}
      {report && (
        <>
          <div class={`summary-line ${report.summary.pass ? "pass" : "fail"}`} data-testid="compare-summary-line">
            {summaryLine(report.summary)}
          </div>
          <div class="report-meta">
            {report.screen}@{report.state || "default"} · {report.device}
            {report.created && ` · ${dateText(report.created)}`}
          </div>
          {report.findings.length === 0 && <div class="empty">No findings.</div>}
          {groupFindings(report.findings).map((group) => (
            <section key={group.severity} data-testid={`findings-${group.severity}`}>
              <div class={`finding-group label ${severityClass(group.severity)}`}>
                {group.title} ({group.items.length})
              </div>
              {group.items.map(({ finding, index }) => (
                <button
                  key={index}
                  class={`finding-row ${findingIndex.value === index || (findingIndex.value === null && finding.node === node && node) ? "active" : ""}`}
                  aria-pressed={findingIndex.value === index}
                  data-testid="finding-row"
                  data-severity={finding.severity}
                  onClick={() => {
                    findingIndex.value = index;
                    select({ node: finding.node ?? null });
                  }}
                >
                  <span class="finding-head">
                    <span class={`finding-kind ${severityClass(finding.severity)}`}>{finding.kind}</span>
                    {finding.node && <span class="mono finding-node">{finding.node}</span>}
                  </span>
                  <span class="mono finding-values">
                    {findingValue(finding.expected, finding.tokenExpected)} → {findingValue(finding.actual, finding.tokenActual)}
                  </span>
                  {finding.hint && <span class="finding-hint">{finding.hint}</span>}
                </button>
              ))}
            </section>
          ))}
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
        </>
      )}
    </div>
  );
}
