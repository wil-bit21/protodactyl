import { h, render } from "preact";
import { readFileSync, rmSync } from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  boxOnCapture,
  boxOnMockup,
  groupFindings,
  importRows,
  loadImportReport,
  loadReport,
  lowConfidenceIds,
  summaryLine,
  findingValue,
} from "../../src/panels/compare-model";
import { Compare } from "../../src/panels/Compare";
import { Imports } from "../../src/panels/Imports";
import { resetStore, viewDir } from "../../src/store";
import { generateCompare, generateImport, type Generated } from "../e2e/support/reports";

describe("summary line", () => {
  let generated: Generated;
  beforeEach(() => {
    generated = generateCompare();
  });
  afterEach(() => {
    rmSync(generated.project, { recursive: true, force: true });
  });

  it("summary_line_matches_report_md", () => {
    const json = JSON.parse(readFileSync(path.join(generated.reportDir, "report.json"), "utf8"));
    const markdown = readFileSync(path.join(generated.reportDir, "report.md"), "utf8");
    expect(summaryLine(json.summary)).toBe(markdown.split("\n")[0]);
    expect(summaryLine(json.summary)).toMatch(/^FAIL · 1 error · 0 warnings · match 100% \(6 by id, 0 heuristic, 0 missing\)$/);
  });

  it("passing and plural forms", () => {
    expect(
      summaryLine({ errors: 0, warnings: 2, infos: 0, matchedById: 3, matchedByHeuristic: 1, missing: 0, matchRate: 0.285, pass: true }),
    ).toBe("PASS · 0 errors · 2 warnings · match 28% (3 by id, 1 heuristic, 0 missing)");
  });
});

describe("outline scaling", () => {
  it("box_scales_by_density_ratio", () => {
    const box: [number, number, number, number] = [24, 136, 300, 80];
    expect(boxOnMockup(box, 1)).toEqual([24, 136, 300, 80]);
    expect(boxOnMockup(box, 2)).toEqual([48, 272, 600, 160]);
    expect(boxOnCapture(boxOnMockup(box, 1), 1, 2.625)).toEqual([63, 357, 787.5, 210]);
    expect(boxOnCapture(boxOnMockup(box, 2.625), 2.625, 2.625)).toEqual([63, 357, 787.5, 210]);
    expect(boxOnCapture([48, 272, 600, 160], 2, 1)).toEqual([24, 136, 300, 80]);
  });
});

describe("findings", () => {
  const findings = [
    { severity: "info", kind: "missing", node: "a", expected: "x", actual: null, hint: "h", tokenExpected: null, tokenActual: null },
    { severity: "error", kind: "position", node: "card", expected: { x: 24, y: 136 }, actual: { x: 32, y: 136 }, hint: "move", tokenExpected: null, tokenActual: null },
    { severity: "warn", kind: "color", node: "b", expected: "#FFFFFF", actual: "#FEFEFE", hint: "", tokenExpected: "color.surface", tokenActual: null },
    { severity: "error", kind: "size", expected: 1, actual: 2, hint: "", tokenExpected: null, tokenActual: null },
  ];

  it("groups_by_severity_in_order", () => {
    const groups = groupFindings(findings as never);
    expect(groups.map((group) => [group.severity, group.items.length])).toEqual([
      ["error", 2],
      ["warn", 1],
      ["info", 1],
    ]);
    expect(groups[0].items.map((item) => item.index)).toEqual([1, 3]);
  });

  it("formats values like report.md", () => {
    expect(findingValue({ x: 24, y: 136 }, null)).toBe('{"x":24,"y":136}');
    expect(findingValue("#FFFFFF", "color.surface")).toBe("#FFFFFF (color.surface)");
    expect(findingValue(null, null)).toBe("");
  });
});

describe("loading", () => {
  const notFound = Object.assign(new Error("not found"), { status: 404 });

  it("missing_folder_gives_message", async () => {
    const result = await loadReport("gone", { json: () => Promise.reject(notFound) });
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.message).toContain("gone");
  });

  it("unreadable_json_gives_message", async () => {
    const result = await loadReport("odd", { json: () => Promise.resolve("nope") });
    expect(result.ok).toBe(false);
    const broken = await loadImportReport("odd", { json: () => Promise.resolve({ screen: 1 }) });
    expect(broken.ok).toBe(false);
  });

  it("capture json is optional", async () => {
    const report = { screen: "login", state: "default", summary: {}, findings: [], notes: [], device: "pixel-8", mode: null };
    const result = await loadReport("ok", {
      json: (file) => (file === "report.json" ? Promise.resolve(report) : Promise.reject(notFound)),
    });
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.capture).toBeNull();
  });
});

describe("compare view", () => {
  let host: HTMLElement;
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
  });
  afterEach(() => {
    render(null, host);
    host.remove();
    vi.unstubAllGlobals();
  });

  it("missing_report_folder_shows_message", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ error: { code: "NOT_FOUND", message: "no such file" } }), { status: 404 })),
    );
    viewDir.value = "gone";
    render(h(Compare, {}), host);
    await vi.waitFor(() => expect(host.querySelector("[data-testid=compare-error]")).not.toBeNull());
    expect(host.querySelector("[data-testid=compare-error]")!.textContent).toContain("gone");
  });

  it("no_dir_and_no_reports_shows_empty_message", async () => {
    viewDir.value = null;
    render(h(Compare, {}), host);
    await vi.waitFor(() => expect(host.querySelector("[data-testid=compare-empty]")).not.toBeNull());
  });

  it("import_missing_folder_shows_message", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("broken", { status: 500 })));
    viewDir.value = "gone";
    render(h(Imports, {}), host);
    await vi.waitFor(() => expect(host.querySelector("[data-testid=import-error]")).not.toBeNull());
  });
});

describe("import model", () => {
  const report = {
    screen: "welcome",
    source: "web",
    adapter: "x",
    created: "t",
    containers: [
      { node: "root", layout: {}, confidence: "high", note: null },
      { node: "row", layout: {}, confidence: "low", note: "guessed" },
    ],
    generatedIds: [{ id: "sign-in", nativeType: "text", text: "Sign in", bounds: [24, 368, 364, 48] }],
    tagAliases: [],
    tokens: {
      matched: 12,
      unmatched: [{ node: "banner", field: "fill", value: "#FACC15" }],
      inferred: [{ path: "color.x", value: "#111111", uses: 2 }],
      collisions: [],
    },
    sampled: [],
    shadows: [],
    candidates: [{ signature: "button", count: 2, nodes: ["a", "b"] }],
    assets: [],
    notes: [],
  };

  it("low_confidence_ids", () => {
    expect(lowConfidenceIds(report as never)).toEqual(["row"]);
  });

  it("rows_carry_node_ids", () => {
    const rows = importRows(report as never);
    expect(rows.generated.map((row) => row.node)).toEqual(["sign-in"]);
    expect(rows.unmatched.map((row) => row.node)).toEqual(["banner"]);
    expect(rows.inferred[0].path).toBe("color.x");
    expect(rows.candidates[0].nodes).toEqual(["a", "b"]);
    expect(rows.low.map((row) => row.node)).toEqual(["row"]);
  });

  it("real report parses", () => {
    const generated = generateImport();
    try {
      const raw = JSON.parse(readFileSync(path.join(generated.reportDir, "report.json"), "utf8"));
      expect(lowConfidenceIds(raw)).toEqual([]);
      expect(importRows(raw).generated[0].node).toBe("sign-in");
    } finally {
      rmSync(generated.project, { recursive: true, force: true });
    }
  });
});
