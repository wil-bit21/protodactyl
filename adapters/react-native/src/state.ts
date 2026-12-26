import { realPlatform } from "./platform";

export const STATE_PARAM = "protodactyl-state";
export const DEFAULT_STATE = "default";

function exportFlag(): boolean {
  try {
    return process.env.EXPO_PUBLIC_PROTODACTYL === "1";
  } catch {
    return false;
  }
}

export function useProtodactylState(): string {
  const enabled = __DEV__ || exportFlag();
  if (!enabled || realPlatform !== "web") return DEFAULT_STATE;
  if (typeof window === "undefined" || !window.location) return DEFAULT_STATE;
  const value = new URLSearchParams(window.location.search).get(STATE_PARAM);
  return value ? value : DEFAULT_STATE;
}
