import React from "react";
import { Platform, Text } from "react-native";
import { render, screen } from "@testing-library/react-native";
import {
  ProtodactylHarnessRoute,
  type ProtodactylScreen,
  defineProtodactylScreen,
  forcePlatform,
} from "../src";
import * as state from "../src/state";

jest.mock("../src/state", () => ({ useProtodactylState: jest.fn() }));

const useState = state.useProtodactylState as jest.Mock;

function Login(props: { title: string }) {
  return <Text>{props.title}</Text>;
}

const login = defineProtodactylScreen({
  component: Login,
  states: { default: { title: "Sign in" }, error: { title: "Failed" } },
});

describe("ProtodactylHarnessRoute", () => {
  it("renders the props for the active state", async () => {
    useState.mockReturnValue("error");
    await render(<ProtodactylHarnessRoute screen={login} />);
    expect(screen.getByText("Failed")).toBeTruthy();
  });

  it("renders the default state", async () => {
    useState.mockReturnValue("default");
    await render(<ProtodactylHarnessRoute screen={login} />);
    expect(screen.getByText("Sign in")).toBeTruthy();
  });

  it("shows a visible error for an unknown state", async () => {
    useState.mockReturnValue("nope");
    await render(<ProtodactylHarnessRoute screen={login} />);
    expect(screen.getByText('unknown protodactyl state "nope"')).toBeTruthy();
  });

  it("forces the platform before rendering", async () => {
    useState.mockReturnValue("default");
    const original = Platform.OS;
    const android = defineProtodactylScreen({
      component: Login,
      states: { default: { title: "x" } },
      platform: "android",
    });
    await render(<ProtodactylHarnessRoute screen={android} />);
    expect(Platform.OS).toBe("android");
    expect(Platform.select({ android: "a", ios: "i", default: "d" })).toBe("a");
    forcePlatform(original as "ios");
  });

  it("requires the default state at the type level", () => {
    type Props = { title: string };
    const required: {} extends ProtodactylScreen<Props>["states"] ? false : true = true;
    expect(required).toBe(true);
  });

  describe("outside development", () => {
    const g = globalThis as unknown as { __DEV__: boolean };
    const original = g.__DEV__;
    afterEach(() => {
      g.__DEV__ = original;
      delete process.env.EXPO_PUBLIC_PROTODACTYL;
    });

    it("renders nothing without __DEV__ or the opt-in flag", async () => {
      useState.mockReturnValue("default");
      g.__DEV__ = false;
      delete process.env.EXPO_PUBLIC_PROTODACTYL;
      await render(<ProtodactylHarnessRoute screen={login} />);
      expect(screen.queryByText("Sign in")).toBeNull();
    });

    it("renders when EXPO_PUBLIC_PROTODACTYL is 1", async () => {
      useState.mockReturnValue("default");
      g.__DEV__ = false;
      process.env.EXPO_PUBLIC_PROTODACTYL = "1";
      await render(<ProtodactylHarnessRoute screen={login} />);
      expect(screen.getByText("Sign in")).toBeTruthy();
    });
  });
});
