import { expect, type Page } from "@playwright/test";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

export type FormEntries = Record<string, string | boolean>;

export async function openPalette(page: Page, query = ""): Promise<void> {
  await page.keyboard.press("Control+k");
  await expect(page.getByTestId("palette-input")).toBeFocused();
  if (query) await page.getByTestId("palette-input").fill(query);
}

export async function chooseCommand(page: Page, name: string): Promise<void> {
  await openPalette(page, name);
  await expect(page.getByTestId("palette-item").first()).toHaveAttribute("data-id", `cli:${name}`);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette-form")).toBeVisible();
}

export async function fillForm(page: Page, entries: FormEntries): Promise<void> {
  for (const [name, value] of Object.entries(entries)) {
    const field = page.getByTestId(`palette-field-${name}`);
    if (typeof value === "boolean") await field.setChecked(value);
    else if ((await field.evaluate((element) => element.tagName)) === "SELECT") await field.selectOption(value);
    else await field.fill(value);
  }
}

export async function runCommand(page: Page, name: string, entries: FormEntries): Promise<void> {
  await chooseCommand(page, name);
  await fillForm(page, entries);
  await page.getByTestId("palette-submit").click();
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
}

export function designFiles(project: string): Record<string, Buffer> {
  const root = path.join(project, "design");
  const found: Record<string, Buffer> = {};
  const walk = (dir: string) => {
    for (const name of readdirSync(dir)) {
      if (name === ".protodactyl") continue;
      const full = path.join(dir, name);
      if (statSync(full).isDirectory()) walk(full);
      else found[path.relative(root, full).replaceAll("\\", "/")] = readFileSync(full);
    }
  };
  walk(root);
  return found;
}

export function sameDesign(a: string, b: string): { equal: boolean; differing: string[] } {
  const left = designFiles(a);
  const right = designFiles(b);
  const names = [...new Set([...Object.keys(left), ...Object.keys(right)])].sort();
  const differing = names.filter((name) => !left[name] || !right[name] || !left[name].equals(right[name]));
  return { equal: differing.length === 0, differing };
}
