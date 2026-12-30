import { describe, expect, it } from "vitest";
import { collectIds, copyId, isValidId, nextFreeId } from "../../src/tools/ids";

describe("next_free_id", () => {
  it("starts at 1 when the base is free", () => {
    expect(nextFreeId(new Set(["root", "title"]), "rect")).toBe("rect-1");
  });

  it("takes the next gap", () => {
    expect(nextFreeId(new Set(["rect-1", "rect-3"]), "rect")).toBe("rect-2");
    expect(nextFreeId(new Set(["rect-1", "rect-2", "rect-3"]), "rect")).toBe("rect-4");
  });

  it("makes a copy id and then numbers it", () => {
    expect(copyId(new Set(["email"]), "email")).toBe("email-copy");
    expect(copyId(new Set(["email", "email-copy"]), "email")).toBe("email-copy-2");
    expect(copyId(new Set(["email", "email-copy", "email-copy-2"]), "email")).toBe("email-copy-3");
    expect(copyId(new Set(["email", "email-copy"]), "email-copy")).toBe("email-copy-2");
  });

  it("collects every id under a node", () => {
    const root = { id: "root", children: [{ id: "a", children: [{ id: "b" }] }, { id: "c" }] };
    expect([...collectIds(root)].sort()).toEqual(["a", "b", "c", "root"]);
    expect(collectIds(null).size).toBe(0);
  });

  it("accepts lowercase kebab ids only", () => {
    expect(isValidId("sign-in-2")).toBe(true);
    expect(isValidId("Sign In")).toBe(false);
    expect(isValidId("a--b")).toBe(false);
    expect(isValidId("-a")).toBe(false);
    expect(isValidId("")).toBe(false);
  });
});
