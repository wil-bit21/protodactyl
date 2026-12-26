import { describe, expect, it } from "vitest";
import { snapMove, SNAP_PX, type Box } from "../../src/tools/snap";

const parent: Box = [0, 0, 400, 800];
const siblings: Box[] = [[100, 200, 80, 40]];

describe("snap_to_sibling_edges", () => {
  it("snaps a left edge to the parent edge within 4 screen px", () => {
    const result = snapMove([3, 500, 60, 40], parent, [], 1);
    expect(result.dx).toBe(-3);
    expect(result.dy).toBe(0);
    expect(result.guides).toContainEqual(expect.objectContaining({ axis: "x", at: 0 }));
  });

  it("snaps the centre to the parent centre", () => {
    const result = snapMove([172, 500, 60, 40], parent, [], 1);
    expect(result.dx).toBe(-2);
    expect(result.guides).toContainEqual(expect.objectContaining({ axis: "x", at: 200 }));
  });

  it("snaps edges to a sibling edge on both axes", () => {
    const result = snapMove([98, 245, 60, 40], parent, siblings, 1);
    expect(result.dx).toBe(2);
    expect(result.dy).toBe(0);
    const yOnly = snapMove([300, 243, 60, 40], parent, siblings, 1);
    expect(yOnly.dx).toBe(0);
    expect(yOnly.dy).toBe(-3);
    expect(yOnly.guides).toContainEqual(expect.objectContaining({ axis: "y", at: 240 }));
  });

  it("does not snap beyond the threshold, and the threshold is in screen pixels", () => {
    expect(SNAP_PX).toBe(4);
    expect(snapMove([6, 500, 60, 40], parent, [], 1).dx).toBe(0);
    expect(snapMove([6, 500, 60, 40], parent, [], 0.5).dx).toBe(-6);
    expect(snapMove([3, 500, 60, 40], parent, [], 2).dx).toBe(0);
    expect(snapMove([1.5, 500, 60, 40], parent, [], 2).dx).toBe(-1.5);
  });

  it("prefers the nearest candidate", () => {
    const result = snapMove([101, 500, 60, 40], parent, [[100, 0, 10, 10], [103, 0, 10, 10]], 1);
    expect(result.dx).toBe(-1);
  });

  it("returns no guides when nothing is near", () => {
    const result = snapMove([30, 500, 60, 40], parent, siblings, 1);
    expect(result).toEqual({ dx: 0, dy: 0, guides: [] });
  });
});
