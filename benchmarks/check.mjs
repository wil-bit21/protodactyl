import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { join, resolve } from "node:path";

const { chromium } = createRequire(new URL("../editor/package.json", import.meta.url))("@playwright/test");
const app = resolve(process.argv[2]);
const at = (page) => pathToFileURL(join(app, page.split("?")[0])).href + (page.includes("?") ? `?${page.split("?")[1]}` : "");
const ACCENT = "rgb(15, 118, 110)";
const browser = await chromium.launch();
const tab = await browser.newPage({ viewport: { width: 390, height: 844 } });
tab.setDefaultTimeout(3000);
const results = {};

async function check(name, page, test) {
  try {
    await tab.goto(at(page));
    results[name] = Boolean(await test());
  } catch {
    results[name] = false;
  }
}

const seen = (text) => tab.getByText(text, { exact: false }).filter({ visible: true }).first().isVisible();
const all = async (texts) => (await Promise.all(texts.map(seen))).every(Boolean);
const box = (text) => tab.getByText(text, { exact: false }).filter({ visible: true }).first().boundingBox();
const field = () => tab.locator('input, [role="searchbox"], [role="search"]').filter({ visible: true }).first();
const fits = () => tab.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
const accent = (text) =>
  tab.getByText(text, { exact: false }).filter({ visible: true }).first().evaluate((element, wanted) => {
    for (let node = element; node; node = node.parentElement) if (getComputedStyle(node).backgroundColor === wanted) return true;
    return false;
  }, ACCENT);
const pinned = async (text) => {
  const at = await box(text);
  return at.y + at.height <= 844 && at.y > 844 * 0.8;
};
const follow = async (text, wanted) => {
  await tab.getByText(text, { exact: false }).filter({ visible: true }).first().click();
  await tab.waitForURL((url) => url.pathname.endsWith(wanted), { timeout: 3000 });
  return true;
};

await check("home has its content", "index.html", () => all(["Hungry, Sam?", "Free delivery today", "Miso Ramen", "Sakura Ramen House", "Street Tacos", "$10.50", "Halloumi Salad", "Green Bowl"]));
await check("home chips are above the search field", "index.html", async () => (await box("Salads")).y < (await field().boundingBox()).y);
await check("home cards are compact rows", "index.html", async () => {
  const tops = [];
  for (const name of ["Miso Ramen", "Street Tacos", "Halloumi Salad"]) {
    const at = await box(name);
    if (at.x < 60) return false;
    tops.push(at.y);
  }
  return tops[1] - tops[0] > 40 && tops[1] - tops[0] < 180 && tops[2] - tops[1] > 40 && tops[2] - tops[1] < 180;
});
await check("home uses the accent color", "index.html", () => accent("All"));
await check("home fits the screen width", "index.html", fits);
await check("the ramen card opens the dish", "index.html", () => follow("Miso Ramen", "dish.html"));
await check("dish has its content", "dish.html", () => all(["Miso Ramen", "Rich miso broth, corn, soft egg", "Extra egg", "$1.50", "No corn", "Free", "Add to order"]));
await check("dish button is pinned and in the accent color", "dish.html", async () => (await pinned("Add to order")) && (await accent("Add to order")));
await check("the dish button opens the basket", "dish.html", () => follow("Add to order", "basket.html"));
await check("basket has its content", "basket.html", () => all(["Your basket", "Miso Ramen", "Delivery", "$2.00", "Pay $14.00"]));
await check("basket button is pinned and in the accent color", "basket.html", async () => (await pinned("Pay $14.00")) && (await accent("Pay $14.00")));
await check("the empty basket opens home", "basket.html?state=empty", async () => (await seen("Your basket is empty")) && !(await tab.getByText("Pay $14.00").first().isVisible()) && (await follow("Browse dishes", "index.html")));
await browser.close();
console.log(JSON.stringify(results));
