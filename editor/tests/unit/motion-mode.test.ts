import { afterEach, describe, expect, it, vi } from "vitest";

async function load(system: boolean, stored?: string) {
  vi.resetModules();
  localStorage.clear();
  if (stored) localStorage.setItem("protodactyl.motion", stored);
  let changed: (event: { matches: boolean }) => void = () => undefined;
  vi.stubGlobal("matchMedia", () => ({ matches: system, addEventListener: (_: string, call: typeof changed) => (changed = call) }));
  return { ...(await import("../../src/motion-mode")), change: (matches: boolean) => changed({ matches }) };
}

afterEach(() => {
  vi.unstubAllGlobals();
  localStorage.clear();
});

describe("reduced motion", () => {
  it("follows the system until a person says otherwise", async () => {
    const motion = await load(true);
    expect(motion.motionReduced.value).toBe(true);
    motion.change(false);
    expect(motion.motionReduced.value).toBe(false);
  });

  it("keeps the choice against the system and forgets it when both agree again", async () => {
    const motion = await load(false);
    motion.toggleMotion();
    expect(motion.motionReduced.value).toBe(true);
    expect(localStorage.getItem("protodactyl.motion")).toBe("reduce");
    motion.toggleMotion();
    expect(motion.motionChoice.value).toBe("system");
    expect(localStorage.getItem("protodactyl.motion")).toBeNull();
  });

  it("reads the stored choice and ignores nonsense", async () => {
    expect((await load(true, "play")).motionReduced.value).toBe(false);
    expect((await load(true, "nonsense")).motionReduced.value).toBe(true);
  });
});
