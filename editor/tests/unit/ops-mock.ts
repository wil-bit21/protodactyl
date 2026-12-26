import { vi } from "vitest";
import type { Op } from "../../src/api";
import type { Plan, SendResult } from "../../src/ops";

export const planView: { raw: Record<string, unknown> | null } = { raw: null };

export function opsMock() {
  const send = vi.fn();
  return {
    send,
    sendPlan: vi.fn(async (plan: Plan): Promise<SendResult> => {
      const outcome = plan({ file: () => null, node: () => planView.raw });
      if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
      if (!outcome.batch.length) return { ok: true, projectRev: null, changed: [], fileRevs: {}, entry: null };
      return (send as (batch: Op[], label: string) => Promise<SendResult>)(outcome.batch, outcome.label);
    }),
    view: vi.fn(() => ({ file: () => null, node: () => planView.raw })),
    preview: vi.fn(),
    cancelPreview: vi.fn(),
    exclusive: vi.fn(),
    absorb: vi.fn(),
    retryLocked: vi.fn(),
    onRecorded: vi.fn(),
  };
}
