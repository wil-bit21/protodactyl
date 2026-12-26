import { renderHook } from "@testing-library/react-native";
import { useProtodactylState } from "../src";

function setSearch(search: string) {
  window.history.pushState({}, "", "/" + search);
}

describe("useProtodactylState", () => {
  afterEach(() => setSearch(""));

  it("returns the protodactyl-state query parameter", async () => {
    setSearch("?protodactyl-state=error");
    const { result } = await renderHook(() => useProtodactylState());
    expect(result.current).toBe("error");
  });

  it("returns default when the parameter is absent", async () => {
    setSearch("");
    const { result } = await renderHook(() => useProtodactylState());
    expect(result.current).toBe("default");
  });

  it("returns default when the parameter is empty", async () => {
    setSearch("?protodactyl-state=");
    const { result } = await renderHook(() => useProtodactylState());
    expect(result.current).toBe("default");
  });

  describe("in a production build", () => {
    const globals = globalThis as unknown as { __DEV__: boolean };
    const original = globals.__DEV__;

    beforeEach(() => {
      globals.__DEV__ = false;
      setSearch("?protodactyl-state=error");
    });

    afterEach(() => {
      globals.__DEV__ = original;
      delete process.env.EXPO_PUBLIC_PROTODACTYL;
    });

    it("ignores the parameter unless EXPO_PUBLIC_PROTODACTYL is 1", async () => {
      const { result } = await renderHook(() => useProtodactylState());
      expect(result.current).toBe("default");
    });

    it("returns default when reading the flag throws", async () => {
      const env = process.env as Record<string, string | undefined>;
      Object.defineProperty(env, "EXPO_PUBLIC_PROTODACTYL", {
        configurable: true,
        get() {
          throw new ReferenceError("process is not defined");
        },
      });
      try {
        const { result } = await renderHook(() => useProtodactylState());
        expect(result.current).toBe("default");
      } finally {
        Object.defineProperty(env, "EXPO_PUBLIC_PROTODACTYL", {
          value: undefined,
          writable: true,
          configurable: true,
          enumerable: true,
        });
      }
    });

    it("reads the parameter when EXPO_PUBLIC_PROTODACTYL is 1", async () => {
      process.env.EXPO_PUBLIC_PROTODACTYL = "1";
      const { result } = await renderHook(() => useProtodactylState());
      expect(result.current).toBe("error");
    });
  });
});
