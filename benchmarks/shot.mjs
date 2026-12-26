import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

const { chromium } = createRequire(new URL("../editor/package.json", import.meta.url))("@playwright/test");
const [page, out] = process.argv.slice(2);
if (!page || !out) {
  console.error("usage: shot <page.html[?query]> <out.png>");
  process.exit(1);
}
const [file, query] = page.split("?");
const browser = await chromium.launch();
const tab = await browser.newPage({ viewport: { width: 390, height: 844 } });
await tab.goto(pathToFileURL(resolve(file)).href + (query ? `?${query}` : ""));
await tab.screenshot({ path: out });
await browser.close();
console.log(`wrote ${out}`);
