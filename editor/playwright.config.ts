import { defineConfig } from "@playwright/test";

const channel = process.env.PROTODACTYL_E2E_CHANNEL === "msedge" ? "msedge" : undefined;
const crossBrowser = Boolean(process.env.CI) || process.env.PROTODACTYL_E2E_BROWSERS === "all";
const smokeOnly = /smoke\.spec\.ts/;

export default defineConfig({
  testDir: "tests/e2e",
  timeout: 60000,
  expect: { timeout: 5000 },
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  use: {
    colorScheme: "dark",
    headless: true,
    viewport: { width: 1440, height: 900 },
  },
  projects: [
    { name: "chromium", use: { channel } },
    ...(crossBrowser
      ? [
          { name: "firefox", use: { browserName: "firefox" as const }, testMatch: smokeOnly },
          { name: "webkit", use: { browserName: "webkit" as const }, testMatch: smokeOnly },
        ]
      : []),
  ],
});
