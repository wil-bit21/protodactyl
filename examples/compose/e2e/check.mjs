import { readFileSync } from "node:fs";

const [mode, file] = process.argv.slice(2);
const json = JSON.parse(readFileSync(file, "utf8").replace(/^\uFEFF/, ""));
const fail = (message) => {
  console.error(`e2e check failed: ${message}`);
  console.error(JSON.stringify(json, null, 2));
  process.exit(1);
};

if (mode === "clean") {
  const reports = json.data.reports;
  const expected = [
    "account@default",
    "home@default",
    "login@default",
    "login@error",
    "login@loading",
  ];
  const seen = reports.map((r) => `${r.screen}@${r.state}`).sort();
  if (JSON.stringify(seen) !== JSON.stringify(expected)) {
    fail(`compared ${seen.join(", ")}, expected ${expected.join(", ")}`);
  }
  for (const r of reports) {
    if (r.status !== "ok") fail(`report status ${r.status}`);
    if (r.summary.pass !== true) fail("report did not pass");
    for (const k of ["errors", "warnings", "missing", "infos", "matchedByHeuristic"]) {
      if (r.summary[k] !== 0) fail(`${r.screen}@${r.state}: ${k} is ${r.summary[k]}`);
    }
  }
  if (json.data.summary.errored !== 0) fail("errored screens");
} else if (mode === "import") {
  if (json.ok !== true) fail("import did not succeed");
  if (json.data.screen !== "promo-banner") fail("imported screen");
  if (!json.data.report || json.data.report.length === 0) fail("no report");
} else if (mode === "bug") {
  const findings = json.data.findings;
  if (findings.length !== 1) fail(`expected 1 finding, got ${findings.length}`);
  if (json.data.summary.errors !== 1) fail("expected 1 error");
  const f = findings[0];
  if (f.kind !== "size") fail("kind");
  if (f.node !== "submit") fail("node");
  if (f.severity !== "error") fail("severity");
  const near = (value, target) => Math.abs(value - target) <= 0.25;
  if (!near(f.delta.h, -4) || !near(f.delta.w, 0)) fail("delta");
  if (f.expected.h !== 48 || !near(f.actual.h, 44)) fail("sizes");
  if (!f.hint.includes("increase height of `submit` by")) fail("hint");
} else if (mode === "colour-bug") {
  const errors = json.data.findings.filter((f) => f.severity === "error");
  if (errors.length !== 1) fail(`expected 1 error finding, got ${errors.length}`);
  if (json.data.summary.errors !== 1) fail("expected 1 error");
  const f = errors[0];
  if (f.kind !== "color") fail("kind");
  if (f.node !== "submit") fail("node");
  if (!f.actual || f.actual.sampled !== true) fail("sampled");
  if (typeof f.actual.color !== "string" || f.actual.color.toUpperCase() !== "#FF0000") fail("colour");
} else {
  fail(`unknown mode ${mode}`);
}
