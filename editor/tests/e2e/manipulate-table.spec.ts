import { expect, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import path from "node:path";
import type { OpsResult } from "../../src/api";
import { casesFrom, move, PARENTS, type Raw } from "../unit/move-table";
import { realLayout } from "../unit/real-layout";
import { bytesOf } from "./support/manipulate";
import { cleanup, copyFixture, startServer } from "./support/server";

const FILE_ORDER = ["id", "type", "text", "style", "layout", "size", "position", "constraints", "fill", "scroll", "children"];

function inFileOrder(node: Raw): Raw {
  const entries = Object.entries(node).sort(([a], [b]) => FILE_ORDER.indexOf(a) - FILE_ORDER.indexOf(b));
  return Object.fromEntries(entries.map(([key, value]) => [key, key === "children" ? value.map(inFileOrder) : value]));
}

for (const from of Object.keys(PARENTS)) {
  test(`every move out of ${from} is one step, and its undo restores the file byte for byte`, async ({ page }) => {
    test.setTimeout(180000);
    const project = copyFixture("basic");
    const server = await startServer(project);
    try {
      const real = await realLayout();
      const file = path.join(project, "design", "screens", "login.json");
      const login = JSON.parse(bytesOf(project).toString());
      delete login.states;
      await page.goto(server.url);
      await page.goto(new URL("/api/project", server.url).href);
      const post = async (route: string, body: unknown): Promise<OpsResult> => {
        const reply = await page.evaluate(
          async ([to, sent]) => {
            const response = await fetch(to, { method: "POST", credentials: "same-origin", headers: { "content-type": "application/json" }, body: sent });
            return { status: response.status, text: await response.text() };
          },
          [route, JSON.stringify(body)] as const,
        );
        expect(reply.status, reply.text).toBe(200);
        return JSON.parse(reply.text).data;
      };
      const seen = new Set<string>();
      const wrong: string[] = [];
      for (const { tag, root, to, by } of casesFrom(from)) {
        const { batch } = await move(real, root, "it", to, by);
        const key = JSON.stringify([root, batch]);
        if (!batch.length || seen.has(key)) continue;
        seen.add(key);
        writeFileSync(file, `${JSON.stringify({ ...login, root: inFileOrder(root) }, null, 2)}\n`);
        const original = bytesOf(project);
        const reply = await post("/api/ops", { ops: batch, expectRev: null, label: tag });
        if (bytesOf(project).equals(original)) wrong.push(`${tag}: nothing was written`);
        await post("/api/undo", reply.undo);
        if (!bytesOf(project).equals(original)) wrong.push(`${tag}: undo left another file`);
      }
      expect(wrong).toEqual([]);
      expect(seen.size).toBeGreaterThan(200);
    } finally {
      cleanup(server, project);
    }
  });
}
