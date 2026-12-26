import { describe, expect, it } from "vitest";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, extname } from "node:path";

const SPEC = [
  "#0A0A0A",
  "#111111",
  "#171717",
  "#1C1C1C",
  "#050505",
  "#161616",
  "#232323",
  "#EDEDED",
  "#A3A3A3",
  "#6B6B6B",
  "#4C8DFF",
  "#F26B6B",
  "#E8B04B",
  "#6BA4F2",
  "#4CC38A",
];

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      if (name === "wasm" || name === "fonts") continue;
      walk(path, out);
    } else if ([".css", ".ts", ".tsx"].includes(extname(path))) {
      out.push(path);
    }
  }
  return out;
}

const CONTENT_DEFAULTS = {
  file: join("src", "defaults.ts"),
  holds: "the colours and effect names a person's new stroke, fill, shadow and blur are written with into the mockup file; file content, not the editor's own look",
};

const files = walk(join(import.meta.dirname, "../../src"));
const everything = files.map((path) => ({ path, text: readFileSync(path, "utf8") }));
const sources = everything.filter(({ path }) => !path.endsWith(CONTENT_DEFAULTS.file));

describe("theme", () => {
  it("theme_uses_only_spec_colors", () => {
    const found = new Set<string>();
    for (const { text } of sources) {
      for (const match of text.matchAll(/#[0-9a-fA-F]{3,8}\b/g)) {
        found.add(match[0].toUpperCase());
      }
    }
    expect([...found].sort()).toEqual([...SPEC].sort());
  });

  it("defines hex colours only in theme.css", () => {
    for (const { path, text } of sources) {
      if (path.endsWith("theme.css")) continue;
      expect(text.match(/#[0-9a-fA-F]{3,8}\b/g) ?? [], path).toEqual([]);
    }
  });

  it("keeps the default content colours and effect names in the one defaults module", () => {
    const defaults = everything.find(({ path }) => path.endsWith(CONTENT_DEFAULTS.file));
    expect(defaults, CONTENT_DEFAULTS.holds).toBeDefined();
    expect(defaults!.text).toMatch(/"#D9D9D9"/);
    expect(defaults!.text).toMatch(/"drop-shadow"/);
    for (const { path, text } of sources) {
      expect(text, path).not.toMatch(/\bhex\(|\.join\("-"\)/);
    }
  });

  it("uses no rgb, hsl, gradient, blur or glow", () => {
    for (const { path, text } of sources) {
      expect(text, path).not.toMatch(/\brgba?\(|\bhsla?\(|gradient|blur\((?!\))|backdrop-filter|drop-shadow/);
    }
  });

  it("declares the spec variables and sizes", () => {
    const css = readFileSync(join(import.meta.dirname, "../../src/theme.css"), "utf8");
    const expected: Record<string, string> = {
      "--bg-app": "#0A0A0A",
      "--bg-panel": "#111111",
      "--bg-raised": "#171717",
      "--bg-hover": "#1C1C1C",
      "--bg-canvas": "#050505",
      "--grid-dot": "#161616",
      "--border": "#232323",
      "--text": "#EDEDED",
      "--text-2": "#A3A3A3",
      "--text-3": "#6B6B6B",
      "--accent": "#4C8DFF",
      "--error": "#F26B6B",
      "--warn": "#E8B04B",
      "--info": "#6BA4F2",
      "--pass": "#4CC38A",
    };
    for (const [name, value] of Object.entries(expected)) {
      expect(css).toMatch(new RegExp(`${name}:\\s*${value}\\s*;`, "i"));
    }
    expect(css).toMatch(/--row:\s*28px/);
    expect(css).toMatch(/--input:\s*32px/);
    expect(css).toMatch(/--ease:\s*120ms ease-out/);
    expect(css).toMatch(/--font-ui:/);
    expect(css).toMatch(/--font-mono:/);
  });

  it("uses the muted colour only for placeholders and disabled items", () => {
    for (const { path, text } of sources) {
      if (!path.endsWith(".css")) continue;
      for (const match of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        const [, selector, body] = match;
        if (!/color:\s*var\(--text-3\)/.test(body)) continue;
        expect(selector, path).toMatch(/:disabled|::placeholder|:placeholder-shown/);
      }
    }
  });

  it("keeps a static accent highlight for pulses under reduced motion", () => {
    const css = readFileSync(join(import.meta.dirname, "../../src/theme.css"), "utf8");
    const start = css.indexOf("@media (prefers-reduced-motion: reduce)");
    expect(start).toBeGreaterThan(-1);
    const block = css.slice(start);
    const rule = block.match(/\.pulse[^{]*\{([^}]*)\}/);
    expect(rule, "no .pulse rule inside the reduced-motion block").not.toBeNull();
    expect(rule![1]).toMatch(/var\(--accent\)/);
    expect(rule![1]).not.toMatch(/animation:\s*none/);
  });

  it("sets flow labels at 11px or larger", () => {
    const css = readFileSync(join(import.meta.dirname, "../../src/panels/panels.css"), "utf8");
    const rule = css.match(/\.flow-label\s*\{([^}]*)\}/);
    expect(rule).not.toBeNull();
    const size = rule![1].match(/font-size:\s*(\d+(?:\.\d+)?)px/);
    expect(size).not.toBeNull();
    expect(Number(size![1])).toBeGreaterThanOrEqual(11);
  });

  it("keeps the accent off the latest-activity dot", () => {
    const css = readFileSync(join(import.meta.dirname, "../../src/panels/panels.css"), "utf8");
    const rule = css.match(/\.latest-dot\s*\{([^}]*)\}/);
    expect(rule).not.toBeNull();
    expect(rule![1]).not.toMatch(/--accent/);
    expect(rule![1]).toMatch(/background:\s*var\(--text-2\)/);
  });

  it("loads fonts only from local files", () => {
    for (const { path, text } of sources) {
      expect(text, path).not.toMatch(/https?:\/\//);
    }
  });
});
