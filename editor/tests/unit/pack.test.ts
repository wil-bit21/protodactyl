import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gunzipSync } from "node:zlib";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const script = join(__dirname, "..", "..", "scripts", "pack.mjs");
const wasm = Buffer.concat([Buffer.from("\0asm\x01\0\0\0"), Buffer.alloc(5000, 7)]);
let dist = "";

function pack(target: string) {
  return spawnSync(process.execPath, [script, target], { encoding: "utf8" });
}

function build(): string {
  const dir = mkdtempSync(join(tmpdir(), "protodactyl-pack-"));
  mkdirSync(join(dir, "assets"));
  writeFileSync(join(dir, "index.html"), "<html></html>");
  writeFileSync(join(dir, "assets", "app-abc.js"), "export{}");
  writeFileSync(join(dir, "assets", "render_bg-abc.wasm"), wasm);
  return dir;
}

function listing(dir: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (entry.isFile()) {
      const path = join(entry.parentPath, entry.name);
      out[path.slice(dir.length)] = readFileSync(path).toString("base64");
    }
  }
  return out;
}

beforeEach(() => {
  dist = build();
});

afterEach(() => {
  rmSync(dist, { recursive: true, force: true });
});

describe("pack script", () => {
  it("replaces each wasm file with its gzip and leaves everything else alone", () => {
    const result = pack(dist);
    expect(result.status, result.stderr).toBe(0);
    expect(existsSync(join(dist, "assets", "render_bg-abc.wasm"))).toBe(false);
    const packed = readFileSync(join(dist, "assets", "render_bg-abc.wasm.gz"));
    expect(gunzipSync(packed).equals(wasm)).toBe(true);
    expect(readFileSync(join(dist, "index.html"), "utf8")).toBe("<html></html>");
    expect(readFileSync(join(dist, "assets", "app-abc.js"), "utf8")).toBe("export{}");
  });

  it("is idempotent", () => {
    pack(dist);
    const once = listing(dist);
    const result = pack(dist);
    expect(result.status, result.stderr).toBe(0);
    expect(listing(dist)).toEqual(once);
  });

  it("gives identical bytes on every run, with no timestamp in the header", () => {
    const other = build();
    try {
      pack(dist);
      pack(other);
      const a = readFileSync(join(dist, "assets", "render_bg-abc.wasm.gz"));
      const b = readFileSync(join(other, "assets", "render_bg-abc.wasm.gz"));
      expect(a.equals(b)).toBe(true);
      expect([...a.subarray(4, 8)]).toEqual([0, 0, 0, 0]);
      expect(a[9]).toBe(3);
    } finally {
      rmSync(other, { recursive: true, force: true });
    }
  });

  it("fails when the folder does not exist", () => {
    expect(pack(join(dist, "nope")).status).not.toBe(0);
  });
});
