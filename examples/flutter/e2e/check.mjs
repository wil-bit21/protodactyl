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
  if (reports.length !== 5) fail(`expected 5 reports, got ${reports.length}`);
  for (const r of reports) {
    if (r.status !== "ok") fail(`report status ${r.status}`);
    if (r.summary.pass !== true) fail("report did not pass");
    for (const k of ["errors", "warnings", "missing"]) {
      if (r.summary[k] !== 0) fail(`${k} is ${r.summary[k]}`);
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
  if (f.delta.h !== -4 || f.delta.w !== 0) fail("delta");
  if (f.expected.h !== 48 || f.actual.h !== 44) fail("sizes");
  if (!f.hint.includes("height of `submit` by 4")) fail("hint");
} else {
  fail(`unknown mode ${mode}`);
}
