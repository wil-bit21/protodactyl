import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test } from "@playwright/test";
import { cleanup, copyFixture, repoRoot, startServer, type RunningServer } from "./support/server";

interface Case {
  golden: string;
  fixture: "render" | "basic";
  screen: string;
  state: string | null;
  scale: number;
  frame: boolean;
}

function parse(golden: string, fixture: "render" | "basic"): Case {
  const at = golden.lastIndexOf("@");
  const scale = Number(golden.slice(at + 1).replace("x", ""));
  let head = golden.slice(0, at);
  const frame = head.endsWith(".frame");
  if (frame) head = head.slice(0, -".frame".length);
  const [screen, state = null] = head.split("@");
  return { golden, fixture, screen, state, scale, frame };
}

const cases: Case[] = [
  ...[
    "m10-layout@1x",
    "m10-scroll@1x",
    "m10-scroll@scrolled@1x",
    "m10-icons@2x",
    "m10-images@2x",
    "frame-ios.frame@1x",
    "frame-android.frame@1x",
    "frame-buttons.frame@1x",
  ].map((name) => parse(name, "render")),
  parse("login.frame@1x", "basic"),
];

function goldenBytes(name: string): Buffer {
  return readFileSync(path.join(repoRoot, "crates", "protodactyl-render", "tests", "golden", `${name}.png`));
}

function pngSize(bytes: Buffer): { width: number; height: number } {
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

for (const fixture of ["render", "basic"] as const) {
  test.describe(`parity_${fixture}`, () => {
    let server: RunningServer | null = null;
    let project: string | null = null;

    test.beforeAll(async () => {
      project = copyFixture(fixture);
      server = await startServer(project);
    });

    test.afterAll(() => {
      cleanup(server, project);
    });

    for (const entry of cases.filter((candidate) => candidate.fixture === fixture)) {
      test(`canvas_matches_cli_render_for_m10_cases ${entry.golden}`, async ({ browser }) => {
        const bytes = goldenBytes(entry.golden);
        const size = pngSize(bytes);
        const context = await browser.newContext({ deviceScaleFactor: entry.scale, viewport: { width: 1440, height: 900 } });
        try {
          const page = await context.newPage();
          await page.addInitScript(() => {
            (globalThis as { __PROTODACTYL_TEST__?: boolean }).__PROTODACTYL_TEST__ = true;
          });
          await page.goto(`${server!.url}#/screen/${entry.screen}${entry.state ? `@${entry.state}` : ""}`);
          await expect(page.getByTestId("canvas-image")).toBeVisible();
          if (!entry.frame) await page.getByTestId("frame-toggle").click();
          await page.waitForFunction(
            ([width, height]) => {
              const last = (globalThis as { __PROTODACTYL_LAST_RENDER__?: { width: number; height: number } }).__PROTODACTYL_LAST_RENDER__;
              return Boolean(last) && last!.width === width && last!.height === height;
            },
            [size.width, size.height],
          );
          await page.waitForTimeout(200);
          const result = await page.evaluate(
            async ({ base64, frame }) => {
              const scope = globalThis as unknown as {
                __PROTODACTYL_LAST_RENDER__: { width: number; height: number; rgba: Uint8ClampedArray };
                __PROTODACTYL_DECODE_PNG__: (bytes: Uint8Array) => Promise<{ width: number; height: number; rgba: Uint8ClampedArray }>;
              };
              const binary = atob(base64);
              const raw = new Uint8Array(binary.length);
              for (let index = 0; index < binary.length; index += 1) raw[index] = binary.charCodeAt(index);
              const golden = await scope.__PROTODACTYL_DECODE_PNG__(raw);
              const hook = scope.__PROTODACTYL_LAST_RENDER__;
              let hookDiff = 0;
              let firstDiff = -1;
              if (hook.width !== golden.width || hook.height !== golden.height) hookDiff = -1;
              else {
                for (let index = 0; index < hook.rgba.length; index += 4) {
                  if (
                    hook.rgba[index] !== golden.rgba[index] ||
                    hook.rgba[index + 1] !== golden.rgba[index + 1] ||
                    hook.rgba[index + 2] !== golden.rgba[index + 2] ||
                    hook.rgba[index + 3] !== golden.rgba[index + 3]
                  ) {
                    hookDiff += 1;
                    if (firstDiff < 0) firstDiff = index / 4;
                  }
                }
              }
              const canvas = document.querySelector('[data-testid="canvas-image"]') as HTMLCanvasElement;
              const painted = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
              let opaqueDiff = 0;
              let translucentOver = 0;
              if (painted.width !== hook.width || painted.height !== hook.height) opaqueDiff = -1;
              else {
                for (let index = 0; index < hook.rgba.length; index += 4) {
                  const alpha = hook.rgba[index + 3];
                  if (alpha === 255) {
                    if (
                      painted.data[index] !== hook.rgba[index] ||
                      painted.data[index + 1] !== hook.rgba[index + 1] ||
                      painted.data[index + 2] !== hook.rgba[index + 2] ||
                      painted.data[index + 3] !== 255
                    )
                      opaqueDiff += 1;
                  } else {
                    for (let channel = 0; channel < 4; channel += 1) {
                      if (Math.abs(painted.data[index + channel] - hook.rgba[index + channel]) > 1) {
                        translucentOver += 1;
                        break;
                      }
                    }
                  }
                }
              }
              return {
                frame,
                width: hook.width,
                height: hook.height,
                goldenWidth: golden.width,
                goldenHeight: golden.height,
                hookDiff,
                firstDiff,
                opaqueDiff,
                translucentOver,
              };
            },
            { base64: bytes.toString("base64"), frame: entry.frame },
          );
          expect(`${result.width}x${result.height}`).toBe(`${result.goldenWidth}x${result.goldenHeight}`);
          expect(result.hookDiff, `first differing pixel index ${result.firstDiff}`).toBe(0);
          expect(result.opaqueDiff).toBe(0);
          expect(result.translucentOver).toBe(0);
        } finally {
          await context.close();
        }
      });
    }
  });
}
