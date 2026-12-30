import { describe, expect, it } from "vitest";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, extname } from "node:path";

const SPEC: Record<string, [light: string, dark: string]> = {
  "--bg-app": ["#FAFAFA", "#171717"],
  "--bg-panel": ["#FAFAFA", "#171717"],
  "--bg-raised": ["#FFFFFF", "#1F1F1F"],
  "--bg-hover": ["#F0F0F0", "#262626"],
  "--bg-active": ["#E5E5E5", "#333333"],
  "--bg-selected": ["#FFFFFF", "#333333"],
  "--bg-canvas": ["#F2F2F2", "#0A0A0A"],
  "--grid-dot": ["#D9D9D9", "#262626"],
  "--border": ["#E5E5E5", "#2B2B2B"],
  "--border-strong": ["#D4D4D4", "#3D3D3D"],
  "--text": ["#0A0A0A", "#F0F0F0"],
  "--text-2": ["#5F5F5F", "#ACACAC"],
  "--text-3": ["#737373", "#8A8A8A"],
  "--primary": ["#171717", "#E5E5E5"],
  "--primary-text": ["#FAFAFA", "#171717"],
  "--ring": ["#8F8F8F", "#8F8F8F"],
  "--accent": ["#2563EB", "#4C8DFF"],
  "--error": ["#C81E1E", "#F26B6B"],
  "--warn": ["#8A5300", "#E8B04B"],
  "--info": ["#1D5FBF", "#6BA4F2"],
  "--pass": ["#19734A", "#4CC38A"],
  "--shadow": ["#0000002E", "#00000080"],
  "--scrim": ["#0A0A0A40", "#0A0A0A99"],
};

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

const STAGE_PAINTER = {
  file: join("src", "panels", "player.ts"),
  holds: "the canvas painter of the preview; its colours, sheen and backdrop blur come from the mockup being played, not from the editor's own look",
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
    expect([...found].sort()).toEqual([...new Set(Object.values(SPEC).flat())].sort());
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
    expect(everything.some(({ path }) => path.endsWith(STAGE_PAINTER.file)), STAGE_PAINTER.holds).toBe(true);
    for (const { path, text } of sources) {
      if (path.endsWith(STAGE_PAINTER.file)) continue;
      expect(text, path).not.toMatch(/\brgba?\(|\bhsla?\(|gradient|blur\((?!\))|backdrop-filter|drop-shadow/);
    }
  });

  it("declares the spec variables and sizes", () => {
    const css = readFileSync(join(import.meta.dirname, "../../src/theme.css"), "utf8");
    for (const [name, [light, dark]] of Object.entries(SPEC)) {
      expect(css).toMatch(new RegExp(`${name}:\\s*light-dark\\(${light}, ${dark}\\);`, "i"));
    }
    expect(css).toMatch(/color-scheme:\s*light dark/);
    expect(css).toMatch(/\[data-theme="light"\]\s*\{\s*color-scheme:\s*light;/);
    expect(css).toMatch(/\[data-theme="dark"\]\s*\{\s*color-scheme:\s*dark;/);
    expect(css).toMatch(/--row:\s*28px/);
    expect(css).toMatch(/--input:\s*28px/);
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
