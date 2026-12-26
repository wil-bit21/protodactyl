import { describe, expect, it, vi } from "vitest";
import { BACKOFF_MS, backoffDelay, connect } from "../../src/ws";

class FakeSocket {
  static all: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  constructor(public url: string) {
    FakeSocket.all.push(this);
  }
  close() {
    this.onclose?.();
  }
}

describe("ws", () => {
  it("reconnect_backoff_sequence", () => {
    expect(BACKOFF_MS).toEqual([500, 1000, 2000, 4000]);
    expect([0, 1, 2, 3, 4, 5, 20].map(backoffDelay)).toEqual([500, 1000, 2000, 4000, 4000, 4000, 4000]);
  });

  it("reconnects with growing delays and resets after an open", () => {
    FakeSocket.all = [];
    const delays: number[] = [];
    const live: boolean[] = [];
    const messages: unknown[] = [];
    connect({
      url: "ws://x/ws",
      WebSocketCtor: FakeSocket as unknown as typeof WebSocket,
      schedule: (fn, ms) => {
        delays.push(ms);
        fn();
        return 0;
      },
      onLive: (value) => live.push(value),
      onMessage: (message) => messages.push(message),
    });
    const first = FakeSocket.all[0];
    first.onclose?.();
    FakeSocket.all[1].onclose?.();
    FakeSocket.all[2].onclose?.();
    expect(delays).toEqual([500, 1000, 2000]);
    FakeSocket.all[3].onopen?.();
    FakeSocket.all[3].onmessage?.({ data: JSON.stringify({ type: "hello", projectRev: null }) });
    FakeSocket.all[3].onmessage?.({ data: "not json" });
    FakeSocket.all[3].onclose?.();
    expect(delays).toEqual([500, 1000, 2000, 500]);
    expect(live).toEqual([false, false, false, true, false]);
    expect(messages).toEqual([{ type: "hello", projectRev: null }]);
  });

  it("stops reconnecting and reports it when the server answers 403", async () => {
    FakeSocket.all = [];
    const schedule = vi.fn(() => 0);
    const denied = vi.fn();
    connect({
      url: "ws://x/ws",
      WebSocketCtor: FakeSocket as unknown as typeof WebSocket,
      schedule,
      checkAuth: async () => true,
      onAuthFailed: denied,
      onLive: () => {},
      onMessage: () => {},
    });
    FakeSocket.all[0].onclose?.();
    await vi.waitFor(() => expect(denied).toHaveBeenCalledTimes(1));
    expect(schedule).not.toHaveBeenCalled();
    expect(FakeSocket.all).toHaveLength(1);
  });

  it("keeps reconnecting when the probe says the server is only down", async () => {
    FakeSocket.all = [];
    const delays: number[] = [];
    const denied = vi.fn();
    connect({
      url: "ws://x/ws",
      WebSocketCtor: FakeSocket as unknown as typeof WebSocket,
      schedule: (_fn, ms) => {
        delays.push(ms);
        return 0;
      },
      checkAuth: async () => false,
      onAuthFailed: denied,
      onLive: () => {},
      onMessage: () => {},
    });
    FakeSocket.all[0].onclose?.();
    await vi.waitFor(() => expect(delays).toEqual([500]));
    expect(denied).not.toHaveBeenCalled();
  });

  it("does not probe a connection that was open", () => {
    FakeSocket.all = [];
    const checkAuth = vi.fn(async () => true);
    connect({
      url: "ws://x/ws",
      WebSocketCtor: FakeSocket as unknown as typeof WebSocket,
      schedule: () => 0,
      checkAuth,
      onLive: () => {},
      onMessage: () => {},
    });
    FakeSocket.all[0].onopen?.();
    FakeSocket.all[0].onclose?.();
    expect(checkAuth).not.toHaveBeenCalled();
  });

  it("close stops reconnecting", () => {
    FakeSocket.all = [];
    const schedule = vi.fn(() => 0);
    const handle = connect({
      url: "ws://x/ws",
      WebSocketCtor: FakeSocket as unknown as typeof WebSocket,
      schedule,
      onLive: () => {},
      onMessage: () => {},
    });
    handle.close();
    expect(schedule).not.toHaveBeenCalled();
  });
});
