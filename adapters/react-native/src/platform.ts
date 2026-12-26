import { Platform } from "react-native";

export type ProtodactylPlatform = "android" | "ios";

export const realPlatform: string = Platform.OS;

type Mutable = {
  OS: string;
  select: (spec: Record<string, unknown>) => unknown;
};

function define(target: object, key: string, value: unknown) {
  Object.defineProperty(target, key, {
    value,
    writable: true,
    configurable: true,
    enumerable: true,
  });
}

export function forcePlatform(os: ProtodactylPlatform): void {
  if (!__DEV__) return;
  const target = Platform as unknown as Mutable;
  define(target, "OS", os);
  define(target, "select", (spec: Record<string, unknown>) => {
    if (os in spec) return spec[os];
    if ("native" in spec) return spec.native;
    return spec.default;
  });
}
