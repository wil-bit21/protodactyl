import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, repoRoot, startServer, type RunningServer } from "./support/server";
import { withoutFrame } from "./support/manipulate";

const PHOTO_PATH = "/api/files/.protodactyl/photos/";

interface Traffic {
  requests: string[];
  failed: string[];
}

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeAll(async () => {
  project = copyFixture("photos");
  server = await startServer(project);
});

test.afterAll(() => {
  cleanup(server, project);
});

function watch(page: Page): Traffic {
  const traffic: Traffic = { requests: [], failed: [] };
  page.on("request", (request) => {
    const pathname = new URL(request.url()).pathname;
    if (pathname.startsWith(PHOTO_PATH)) traffic.requests.push(pathname);
  });
  page.on("response", (response) => {
    if (response.status() >= 400) traffic.failed.push(`${response.status()} ${new URL(response.url()).pathname}`);
  });
  return traffic;
}

async function waitForRender(page: Page, width: number, height: number): Promise<void> {
  await page.waitForFunction(
    ([w, h]) => {
      const last = (globalThis as { __PROTODACTYL_LAST_RENDER__?: { width: number; height: number } }).__PROTODACTYL_LAST_RENDER__;
      return Boolean(last) && last!.width === w && last!.height === h;
    },
    [width, height],
  );
}

async function differingPixels(page: Page, golden: Buffer): Promise<number> {
  return page.evaluate(async (base64) => {
    const scope = globalThis as unknown as {
      __PROTODACTYL_LAST_RENDER__: { width: number; height: number; rgba: Uint8ClampedArray };
      __PROTODACTYL_DECODE_PNG__: (bytes: Uint8Array) => Promise<{ width: number; height: number; rgba: Uint8ClampedArray }>;
    };
    const binary = atob(base64);
    const raw = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) raw[index] = binary.charCodeAt(index);
    const expected = await scope.__PROTODACTYL_DECODE_PNG__(raw);
    const actual = scope.__PROTODACTYL_LAST_RENDER__;
    if (actual.width !== expected.width || actual.height !== expected.height) return -1;
    let differing = 0;
    for (let index = 0; index < actual.rgba.length; index += 4) {
      if ([0, 1, 2, 3].some((channel) => actual.rgba[index + channel] !== expected.rgba[index + channel])) differing += 1;
    }
    return differing;
  }, golden.toString("base64"));
}

test("the canvas draws bundled photos like the CLI and fetches each once", async ({ browser }) => {
  const golden = readFileSync(path.join(repoRoot, "crates", "protodactyl-render", "tests", "golden", "m11-photos@2x.png"));
  const width = golden.readUInt32BE(16);
  const height = golden.readUInt32BE(20);
  const context = await browser.newContext({ deviceScaleFactor: 2, viewport: { width: 1440, height: 900 } });
  try {
    const page = await context.newPage();
    await page.addInitScript(() => {
      (globalThis as { __PROTODACTYL_TEST__?: boolean }).__PROTODACTYL_TEST__ = true;
    });
    const traffic = watch(page);
    await page.goto(`${server!.url}#/screen/m11-photos`);
    await expect(page.getByTestId("canvas-image")).toBeVisible();
    await withoutFrame(page);
    await waitForRender(page, width, height);
    expect(await differingPixels(page, golden)).toBe(0);
    expect(traffic.requests.length).toBeGreaterThan(8);
    expect(new Set(traffic.requests).size).toBe(traffic.requests.length);
    expect(traffic.failed).toEqual([]);

    const before = traffic.requests.length;
    await page.getByTestId("device-picker").selectOption("pixel-8");
    await waitForRender(page, 824, 1830);
    await page.waitForTimeout(500);
    expect(traffic.requests.length).toBe(before);
    expect(traffic.failed).toEqual([]);
  } finally {
    await context.close();
  }
});
