import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import { addReports } from "./support/large";

const BUDGET_MS = 50;

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

function percentile(values: number[], share: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.ceil(sorted.length * share) - 1)];
}

const LARGE_PROJECT_SCREENS = Array.from({ length: 17 }, (_, index) => `s-${String(index + 1).padStart(2, "0")}`);

const cases = [
  { name: "canvas_budget_300_nodes", fixture: "large", screen: "dense", node: "t-0-0", edits: 10, prepare: (_project: string) => {} },
  {
    name: "canvas_budget_large_project",
    fixture: "large-project",
    screen: "dense",
    node: "t-0-0",
    edits: 10,
    prepare: (project: string) => addReports(project, ["dense", ...LARGE_PROJECT_SCREENS]),
  },
  { name: "m10_canvas_budget_300_nodes", fixture: "render", screen: "m10-perf", node: "title-0", edits: 20, prepare: (_project: string) => {} },
];

for (const { name, fixture, screen, node, edits, prepare } of cases) {
  test.describe(name, () => {
    let server: RunningServer | null = null;
    let project: string | null = null;

    test.beforeAll(async () => {
      project = copyFixture(fixture);
      prepare(project);
      server = await startServer(project);
    });

    test.afterAll(() => {
      cleanup(server, project);
    });

    test(`${name} @perf`, async ({ page }) => {
      await page.addInitScript(() => {
        (globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__ = true;
      });
      await page.goto(`${server!.url}#/screen/${screen}`);
      await expect(page.getByTestId("canvas-image")).toBeVisible();
      await expect(page.getByTestId(`layer-${node}`)).toBeVisible();
      await page.waitForFunction(() => performance.getEntriesByName("protodactyl:painted").length > 0);
      await page.waitForTimeout(500);

      const samples: number[] = [];
      for (let index = 0; index < edits; index += 1) {
        const before = await page.evaluate(() => performance.getEntriesByName("protodactyl:painted").length);
        const result = runCli(project!, ["node", "set", `${screen}/${node}`, `text=Edit ${index}`]);
        expect(result.status, result.stderr).toBe(0);
        await page.waitForFunction((count) => performance.getEntriesByName("protodactyl:painted").length > count, before, { timeout: 10000 });
        await page.waitForTimeout(400);
        const sample = await page.evaluate((count) => {
          const changed = performance.getEntriesByName("protodactyl:changed");
          const painted = performance.getEntriesByName("protodactyl:painted");
          const lastPaint = painted[painted.length - 1].startTime;
          const previous = count > 0 ? painted[count - 1].startTime : 0;
          const start = changed.find((entry) => entry.startTime > previous && entry.startTime <= lastPaint);
          return start ? lastPaint - start.startTime : -1;
        }, before);
        expect(sample).toBeGreaterThanOrEqual(0);
        samples.push(sample);
      }
      const middle = median(samples);
      console.log(`${name} samples=${samples.map((value) => value.toFixed(1)).join(",")} median=${middle.toFixed(1)}ms`);
      expect(middle).toBeLessThan(BUDGET_MS);
    });
  });
}

interface Probe {
  moves: number[];
  keys: number[];
  memory: () => number;
}

async function installProbe(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const scope = globalThis as unknown as Record<string, unknown>;
    scope.__PROTODACTYL_PERF__ = true;
    let memory: WebAssembly.Memory | null = null;
    const keep = (instance: WebAssembly.Instance) => {
      if (instance.exports.memory instanceof WebAssembly.Memory) memory = instance.exports.memory;
    };
    const streaming = WebAssembly.instantiateStreaming.bind(WebAssembly);
    WebAssembly.instantiateStreaming = async (source, imports) => {
      const made = await streaming(source, imports);
      keep(made.instance);
      return made;
    };
    const plain = WebAssembly.instantiate.bind(WebAssembly) as (...args: unknown[]) => Promise<unknown>;
    (WebAssembly as unknown as Record<string, unknown>).instantiate = async (...args: unknown[]) => {
      const made = (await plain(...args)) as WebAssembly.Instance | WebAssembly.WebAssemblyInstantiatedSource;
      keep("instance" in made ? made.instance : made);
      return made;
    };
    const probe = { moves: [] as number[], keys: [] as number[], memory: () => memory?.buffer.byteLength ?? 0 };
    scope.__PROBE__ = probe;
    addEventListener("pointermove", () => probe.moves.push(performance.now()), true);
    addEventListener("keydown", (event) => event.key === "Enter" && probe.keys.push(performance.now()), true);
  });
}

const memoryOf = (page: Page) => page.evaluate(() => (globalThis as unknown as { __PROBE__: Probe }).__PROBE__.memory());

async function paintAfter(page: Page, kind: "moves" | "keys", count: number): Promise<number> {
  const found = await page.waitForFunction(
    ([list, wanted]) => {
      const events = (globalThis as unknown as { __PROBE__: Probe }).__PROBE__[list as "moves" | "keys"];
      if (events.length < (wanted as number)) return null;
      const at = events[events.length - 1];
      const paint = performance.getEntriesByName("protodactyl:painted").find((entry) => entry.startTime > at);
      return paint ? { ms: paint.startTime - at } : null;
    },
    [kind, count] as const,
    { timeout: 10000 },
  );
  return ((await found.jsonValue()) as { ms: number }).ms;
}

async function framesOf(page: Page, from: { x: number; y: number }, step: (index: number) => { x: number; y: number }, count: number): Promise<{ first: number; frames: number[] }> {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.waitForTimeout(200);
  const forget = () => page.evaluate(() => (globalThis as unknown as { __PROBE__: Probe }).__PROBE__.moves.splice(0));
  await forget();
  await page.mouse.move(from.x + 6, from.y + 6);
  const first = await paintAfter(page, "moves", 1);
  await page.waitForTimeout(300);
  await forget();
  const frames: number[] = [];
  for (let index = 0; index < count; index += 1) {
    const next = step(index);
    await page.mouse.move(next.x, next.y);
    frames.push(await paintAfter(page, "moves", index + 1));
  }
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await page.waitForTimeout(200);
  return { first, frames };
}

const spread = (values: number[]) => `median=${median(values).toFixed(1)}ms p90=${percentile(values, 0.9).toFixed(1)}ms worst=${Math.max(...values).toFixed(1)}ms`;

const edits = [
  { name: "edit_budget_300_nodes", fixture: "render", screen: "m10-perf", layer: "row-0", sized: "photo-0", text: "title-0", prepare: (_project: string) => {} },
  {
    name: "edit_budget_large_project",
    fixture: "large-project",
    screen: "dense",
    layer: "row-0",
    sized: "b-0-3",
    text: "t-0-0",
    prepare: (project: string) => addReports(project, ["dense", ...LARGE_PROJECT_SCREENS]),
  },
];

for (const { name, fixture, screen, layer, sized, text, prepare } of edits) {
  test(`${name} @perf`, async ({ page }) => {
    const project = copyFixture(fixture);
    let server: RunningServer | null = null;
    try {
      prepare(project);
      server = await startServer(project);
      await installProbe(page);
      await page.goto(`${server.url}#/screen/${screen}`);
      await expect(page.getByTestId("canvas-image")).toBeVisible();
      await page.waitForFunction(() => performance.getEntriesByName("protodactyl:painted").length > 0);
      await page.waitForTimeout(500);
      const started = await memoryOf(page);
      expect(started).toBeGreaterThan(0);

      await page.getByTestId(`layer-${layer}`).click();
      const box = (await page.getByTestId("outline-selected").boundingBox())!;
      const grab = { x: box.x + 3, y: box.y + box.height / 2 };
      await page.keyboard.down("Control");
      const moved = await framesOf(page, grab, (index) => ({ x: grab.x + 10 + index, y: grab.y + 10 + index }), 40);
      await page.keyboard.up("Control");

      await page.getByTestId(`layer-${sized}`).click();
      const handle = (await page.getByTestId("handle-se").boundingBox())!;
      const corner = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
      const resized = await framesOf(page, corner, (index) => ({ x: corner.x + 10 + index, y: corner.y + 10 + index }), 40);

      await page.getByTestId(`layer-${text}`).click();
      const field = page.getByTestId("input-text");
      const commits: number[] = [];
      for (let index = 0; index < 15; index += 1) {
        await field.fill(`Edit ${index}`);
        await field.press("Enter");
        commits.push(await paintAfter(page, "keys", index + 1));
        await page.waitForTimeout(350);
      }
      const ended = await memoryOf(page);
      const mebibytes = (bytes: number) => (bytes / 1048576).toFixed(1);
      console.log(`${name} free_move first=${moved.first.toFixed(1)}ms ${spread(moved.frames)}`);
      console.log(`${name} resize first=${resized.first.toFixed(1)}ms ${spread(resized.frames)}`);
      console.log(`${name} commit_to_canvas ${spread(commits)}`);
      console.log(`${name} wasm_memory before=${mebibytes(started)}MiB after=${mebibytes(ended)}MiB`);
      expect([moved.frames.length, resized.frames.length, commits.length]).toEqual([40, 40, 15]);
      expect([moved.first, resized.first, ...moved.frames, ...resized.frames, ...commits].every((value) => value > 0)).toBe(true);
    } finally {
      cleanup(server, project);
    }
  });
}

test.describe("preview_budget_large_project", () => {
  let server: RunningServer | null = null;
  let project: string | null = null;

  test.beforeAll(async () => {
    project = copyFixture("large-project");
    addReports(project, ["dense", ...LARGE_PROJECT_SCREENS]);
    server = await startServer(project);
  });

  test.afterAll(() => {
    cleanup(server, project);
  });

  test("preview_budget_large_project @perf", async ({ page }) => {
    await page.addInitScript(() => {
      (globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__ = true;
    });
    await page.route("**/api/ops", () => {});
    await page.goto(`${server!.url}#/screen/dense`);
    await expect(page.getByTestId("canvas-image")).toBeVisible();
    await expect(page.getByTestId("layer-t-0-0")).toBeVisible();
    await page.waitForFunction(() => performance.getEntriesByName("protodactyl:painted").length > 0);
    await page.waitForTimeout(500);

    const samples = await page.evaluate(async () => {
      type Hook = { send: (batch: unknown[], label: string) => Promise<unknown>; preview: (batch: unknown[]) => void; cancelPreview: () => void };
      const hook = (globalThis as { __PROTODACTYL_OPS__?: Hook }).__PROTODACTYL_OPS__!;
      const painted = () => performance.getEntriesByName("protodactyl:painted").length;
      const yieldNow = () =>
        new Promise<void>((resolve) => {
          const channel = new MessageChannel();
          channel.port1.onmessage = () => resolve();
          channel.port2.postMessage(null);
        });
      const edit = (text: string) => [{ op: "node.set", screen: "dense", id: "t-0-0", set: { text } }];
      for (let index = 0; index < 3; index += 1) void hook.send(edit(`Pending ${index}`), `pending ${index}`);
      await new Promise((resolve) => setTimeout(resolve, 300));
      const out: { sync: number; total: number }[] = [];
      for (let index = 0; index < 60; index += 1) {
        const count = painted();
        const start = performance.now();
        hook.preview(edit(`Drag ${index}`));
        const applied = performance.now();
        while (painted() <= count) await yieldNow();
        out.push({ sync: applied - start, total: performance.now() - start });
      }
      hook.cancelPreview();
      return out;
    });
    const totals = samples.map((sample) => sample.total);
    const syncs = samples.map((sample) => sample.sync);
    const middle = median(totals);
    console.log(
      `preview_budget_large_project median=${middle.toFixed(1)}ms p90=${percentile(totals, 0.9).toFixed(1)}ms worst=${Math.max(...totals).toFixed(1)}ms apply_median=${median(syncs).toFixed(1)}ms apply_worst=${Math.max(...syncs).toFixed(1)}ms`,
    );
    expect(middle).toBeLessThan(BUDGET_MS);
  });
});
