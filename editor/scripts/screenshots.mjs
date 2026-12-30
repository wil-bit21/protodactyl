import { chromium } from "@playwright/test";
import { spawn, spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const media = process.argv[2] ?? join(root, "media");
const binary = process.env.PROTODACTYL_BIN ?? join(root, "target", "debug", process.platform === "win32" ? "protodactyl.exe" : "protodactyl");
const work = mkdtempSync(join(tmpdir(), "protodactyl-shots-"));
const examples = join(work, "examples");

const MISTAKES = [
  ["h1 { font: 600 28px/36px Inter; }", "h1 { font: 600 22px/36px Inter; }"],
  ["background: #2563EB;", "background: #7C3AED;"],
  [".cards { display: flex; gap: 24px; }", ".cards { display: flex; gap: 12px; }"],
];

function cli(project, args, allowed = [0]) {
  const result = spawnSync(binary, [...args, "--project", project], { encoding: "utf8" });
  if (result.error) throw result.error;
  if (!allowed.includes(result.status)) throw new Error(`protodactyl ${args.join(" ")}: ${result.stderr || result.stdout}`);
}

function serve(project) {
  const child = spawn(binary, ["serve", "--no-open", "--json", "--port", "0", "--project", project], { stdio: ["ignore", "pipe", "inherit"] });
  return new Promise((resolve, reject) => {
    let text = "";
    const timer = setTimeout(() => reject(new Error("the server printed no address")), 20000);
    child.on("exit", (code) => reject(new Error(`the server stopped with ${code}`)));
    child.stdout.on("data", (chunk) => {
      text += chunk;
      if (!text.includes("\n")) return;
      clearTimeout(timer);
      resolve({ child, url: JSON.parse(text.split("\n")[0]).data.url });
    });
  });
}

async function painted(page, selector) {
  await page.waitForFunction((query) => {
    const found = [...document.querySelectorAll(query)];
    return found.length > 0 && found.every((canvas) => canvas.width > 0 && canvas.getContext("2d").getImageData(canvas.width >> 1, canvas.height >> 1, 1, 1).data[3] > 0);
  }, selector);
  await page.waitForTimeout(400);
}

// The folder in the status bar would show the name of whoever takes the pictures.
async function withoutFolder(page) {
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () => {
      const style = document.createElement("style");
      style.textContent = '[data-testid="project-folder"] { visibility: hidden; }';
      document.head.append(style);
    });
  });
  return page;
}

const shot = (target, name) => target.screenshot({ path: join(media, name) });
const picture = (file) => `data:image/png;base64,${readFileSync(file).toString("base64")}`;

async function sheet(browser, name, body) {
  const page = await withoutFolder(await browser.newPage({ deviceScaleFactor: 2, viewport: { width: 1600, height: 1200 } }));
  await page.setContent(`<body style="margin:0"><div id="sheet" style="display:inline-flex;align-items:center;gap:48px;padding:40px;background:#2A2A2A">${body}</div>`);
  await shot(page.locator("#sheet"), name);
  await page.close();
}

const browser = await chromium.launch();
const servers = [];
try {
  cpSync(join(root, "examples", "showcase"), join(examples, "showcase"), { recursive: true, filter: (source) => basename(source) !== ".protodactyl" });
  cpSync(join(root, "examples", "web", "fonts"), join(examples, "web", "fonts"), { recursive: true });
  const food = join(examples, "showcase", "food");
  const store = join(examples, "showcase", "store");

  const foodServer = await serve(food);
  servers.push(foodServer.child);
  const page = await withoutFolder(await browser.newPage({ deviceScaleFactor: 2, viewport: { width: 1440, height: 900 } }));
  await page.setViewportSize({ width: 1680, height: 1050 });
  await page.goto(foodServer.url);
  await page.getByTestId("screen-home").click();
  await page.mouse.move(840, 1040);
  await painted(page, '[data-testid="canvas-image"]');
  await shot(page, "editor-light.png");
  await page.emulateMedia({ colorScheme: "dark" });
  await page.getByTestId("canvas-mode-toggle").click();
  await page.mouse.move(840, 1040);
  await painted(page, '[data-testid="canvas-image"]');
  await shot(page, "editor-dark.png");
  await page.getByTestId("canvas-mode-toggle").click();
  await page.emulateMedia({ colorScheme: "light" });

  await page.getByTestId("flows-button").click();
  await page.getByTestId("flow-fit").click();
  await painted(page, ".flow-thumb canvas");
  const cards = await page.locator(".flow-card").evaluateAll((all) => all.map((card) => card.getBoundingClientRect().toJSON()));
  const bar = await page.locator(".flows-bar").boundingBox();
  const right = Math.max(...cards.map((card) => card.right)) + 24;
  const bottom = Math.max(...cards.map((card) => card.bottom)) + 24;
  await page.screenshot({ path: join(media, "app-flows.png"), clip: { x: bar.x, y: bar.y, width: Math.min(bar.width, right - bar.x), height: Math.min(1050, bottom) - bar.y } });

  const frames = [];
  for (const screen of ["home", "dish", "basket"]) {
    const file = join(work, `${screen}.png`);
    cli(food, ["render", screen, "--frame", "--scale", "2", "--out", file]);
    frames.push(picture(file));
  }
  await sheet(browser, "app-screens.png", frames.map((src) => `<img src="${src}" style="width:360px">`).join(""));
  const arrow = '<svg width="80" height="24"><path d="M0 12H64" stroke="#A3A3A3" stroke-width="3"/><path d="M62 2L80 12L62 22z" fill="#A3A3A3"/></svg>';
  await sheet(browser, "app-preview.png", [frames[0], frames[1]].map((src) => `<img src="${src}" style="width:360px">`).join(arrow));

  const links = join(food, "design", "flows.json");
  const flows = JSON.parse(readFileSync(links, "utf8"));
  flows.links[0].transition = { type: "expand", duration: 350 };
  writeFileSync(links, `${JSON.stringify(flows, null, 2)}\n`);
  cli(food, ["play", "home/ramen-card", "--frames", "5", "--out", join(media, "app-motion.png")]);

  const storeServer = await serve(store);
  servers.push(storeServer.child);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(storeServer.url);
  await page.getByTestId("screen-dashboard").click();
  await page.mouse.move(720, 890);
  await painted(page, '[data-testid="canvas-image"]');
  await shot(page, "web-editor.png");
  storeServer.child.kill();

  const file = join(store, "dashboard.html");
  let html = readFileSync(file, "utf8");
  for (const [good, bad] of MISTAKES) {
    if (html.split(good).length !== 2) throw new Error(`dashboard.html must contain this once: ${good}`);
    html = html.replace(good, bad);
  }
  writeFileSync(file, html);
  cli(store, ["compare", "dashboard", "--target", "web", "--url", pathToFileURL(file).href], [3]);

  const compareServer = await serve(store);
  servers.push(compareServer.child);
  await page.goto(compareServer.url);
  await page.getByTestId("screen-dashboard").click();
  await page.getByTestId("compare-button").click();
  await page.getByTestId("compare-summary-line").waitFor();
  await page.waitForTimeout(1500);
  await shot(page, "web-compare.png");
} finally {
  for (const child of servers) child.kill();
  await browser.close();
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
console.log(`wrote 8 pictures to ${media}`);
