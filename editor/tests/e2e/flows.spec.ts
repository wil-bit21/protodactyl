import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";

async function ready(page: Page) {
  await expect(page.getByTestId("preview")).toHaveAttribute("data-ready", "true");
}

test.describe("basic flow", () => {
  let server: RunningServer | null = null;
  let project: string | null = null;

  test.beforeAll(async () => {
    project = copyFixture("basic");
    server = await startServer(project);
  });

  test.afterAll(() => {
    cleanup(server, project);
  });

  test("click_through_login_to_home", async ({ page }) => {
    await page.goto(`${server!.url}#/flows`);
    await expect(page.getByTestId("flow-card-login")).toBeVisible();
    await expect(page.getByTestId("flow-card-home")).toBeVisible();
    await expect(page.getByTestId("flow-arrow-0")).toBeVisible();
    await expect(page.getByTestId("flow-arrow-0")).toContainText("tap");

    await page.getByTestId("preview-button").click();
    const preview = page.getByTestId("preview");
    await expect(preview).toHaveAttribute("data-screen", "login");
    await ready(page);
    await expect(page.getByTestId("canvas-image")).toBeVisible();

    await page.getByTestId("preview-node-login-submit").click();

    await expect(preview).toHaveAttribute("data-screen", "home");
    await page.getByTestId("preview-back").click();
    await expect(preview).toHaveAttribute("data-screen", "login");

    await page.keyboard.press("Escape");
    await expect(page.getByTestId("preview")).toHaveCount(0);
    await expect(page.getByTestId("flow-card-login")).toBeVisible();
  });

  test("cards are keyboard reachable and Enter opens the screen", async ({ page }) => {
    await page.goto(`${server!.url}#/flows`);
    const card = page.getByTestId("flow-card-home");
    await card.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByTestId("canvas-viewport")).toBeVisible();
    expect(page.url()).toContain("#/screen/home");
  });
});

test.describe("flows demo", () => {
  let server: RunningServer | null = null;
  let project: string | null = null;

  test.beforeAll(async () => {
    project = copyFixture("flows-demo");
    server = await startServer(project);
  });

  test.afterAll(() => {
    cleanup(server, project);
  });

  test("overlay, set-state, back, and url toast", async ({ page, context }) => {
    await page.goto(`${server!.url}#/flows`);
    await page.getByTestId("preview-button").click();
    const preview = page.getByTestId("preview");
    await expect(preview).toHaveAttribute("data-screen", "login");
    await ready(page);

    const pagesBefore = context.pages().length;
    await page.getByTestId("preview-node-login-submit").click();
    await expect(preview).toHaveAttribute("data-screen", "home");
    await page.getByTestId("preview-node-home-toggle").click();
    await expect(preview).toHaveAttribute("data-state", "busy");
    await page.getByTestId("preview-node-home-menu").click();
    await expect(page.getByTestId("preview-overlay")).toHaveAttribute("data-position", "bottom");
    await expect(page.getByTestId("preview-scrim")).toBeVisible();
    await expect(page.locator(".preview-base")).toHaveAttribute("inert", "");
    await expect(page.getByTestId("preview-toast")).toHaveCount(0);
    await page.getByTestId("preview-node-sheet-save").click();
    await expect(page.getByTestId("preview-overlay")).toHaveAttribute("data-state", "done");
    await expect(preview).toHaveAttribute("data-state", "busy");
    await page.getByTestId("preview-node-sheet-close").click();
    await expect(page.getByTestId("preview-overlay")).toHaveCount(0);
    await page.getByTestId("preview-node-home-help").click();
    await expect(page.getByTestId("preview-toast")).toContainText("https://example.com/help");
    expect(context.pages()).toHaveLength(pagesBefore);
    await page.getByTestId("preview-node-home-back").click();
    await expect(preview).toHaveAttribute("data-screen", "login");
  });
});
