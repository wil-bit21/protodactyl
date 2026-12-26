import React from "react";
import { Text } from "react-native";
import { forcePlatform, type ProtodactylPlatform } from "./platform";
import { useProtodactylState } from "./state";

export interface ProtodactylScreen<P> {
  component: React.ComponentType<P>;
  states: Record<string, P> & { default: P };
  platform?: ProtodactylPlatform;
}

export function defineProtodactylScreen<P>(def: {
  component: React.ComponentType<P>;
  states: Record<string, P> & { default: P };
  platform?: ProtodactylPlatform;
}): ProtodactylScreen<P> {
  return def;
}

function harnessEnabled(): boolean {
  if (__DEV__) return true;
  try {
    return process.env.EXPO_PUBLIC_PROTODACTYL === "1";
  } catch {
    return false;
  }
}

export function ProtodactylHarnessRoute<P extends object>({
  screen,
}: {
  screen: ProtodactylScreen<P>;
}): React.ReactElement | null {
  const state = useProtodactylState();
  if (!harnessEnabled()) return null;
  if (screen.platform) forcePlatform(screen.platform);
  const props = Object.prototype.hasOwnProperty.call(screen.states, state)
    ? screen.states[state]
    : undefined;
  if (props === undefined) {
    return <Text>{`unknown protodactyl state "${state}"`}</Text>;
  }
  const Component = screen.component;
  return <Component {...(props as P & React.JSX.IntrinsicAttributes)} />;
}
