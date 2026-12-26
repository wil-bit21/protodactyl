import fs from "fs";
import os from "os";
import path from "path";
import React from "react";
import type { ViewStyle } from "react-native";
import { Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { render } from "@testing-library/react-native";
import Ajv2020 from "ajv/dist/2020";
import { captureStructure } from "../src/structural";
import schema from "./fixtures/capture.schema.json";

const styles = StyleSheet.create({
  button: {
    backgroundColor: "#2563eb",
    borderRadius: 8,
    borderTopLeftRadius: 6,
    borderWidth: 2,
    borderColor: "rgb(255, 0, 0)",
    padding: 12,
    paddingHorizontal: 16,
    gap: 4,
    opacity: 0.5,
  },
  label: {
    color: "white",
    fontSize: 16,
    fontWeight: "bold",
    fontFamily: "'Inter', sans-serif",
  },
});

function Form() {
  return (
    <View testID="root">
      <View>
        <View testID="submit" style={styles.button} accessibilityRole="button">
          <Text style={styles.label}>Sign in</Text>
        </View>
      </View>
      <Text testID="note">Hello</Text>
    </View>
  );
}

function Untagged() {
  return (
    <View testID="page">
      <View>
        <Text>Forgot password?</Text>
        <Pressable onPress={() => {}} />
        <TextInput />
        <View>
          <View testID="inner" />
        </View>
        <View style={{ opacity: 0 }}>
          <Text>Ghost</Text>
        </View>
      </View>
    </View>
  );
}

function capture() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "protodactyl-"));
  return { dir, out: path.join(dir, "nested", "capture.json") };
}

describe("captureStructure", () => {
  it("writes a capture that matches the Rust schema", async () => {
    const result = await render(<Form />);
    const { out } = capture();
    captureStructure(result, {
      screen: "login",
      state: "default",
      device: "pixel-8",
      out,
    });
    const written = JSON.parse(fs.readFileSync(out, "utf8"));
    const ajv = new Ajv2020({ strict: false });
    const validate = ajv.compile(schema);
    expect(validate(written)).toBe(true);
    expect(validate.errors).toBeNull();
    expect(written.schema).toBe("protodactyl.capture/1");
    expect(written.source).toBe("rn-structural");
    expect(written.image).toBeNull();
    expect(written.screen).toBe("login");
    expect(written.state).toBe("default");
    expect(written.device).toBe("pixel-8");
    expect(written.systemUi).toBe("excluded");
    expect(written.adapter.name).toBe("@protodactyl/react-native");
    expect(written.adapter.version).toBe("0.1.0");
    expect(written.adapter.frameworkVersion).toMatch(/^\d+\.\d+\.\d+/);
  });

  it("maps testID nodes, text and styles", async () => {
    const result = await render(<Form />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "login",
      state: "default",
      device: "pixel-8",
      out,
    });
    const root = cap.elements[0];
    expect(root.id).toBe("root");
    expect(root.nativeType).toBe("View");
    expect(root.bounds).toBeNull();
    expect(root.text).toBeNull();
    expect(root.children.map((c) => c.id)).toEqual(["submit", "note"]);
    const submit = root.children[0];
    expect(submit.text).toBe("Sign in");
    expect(submit.role).toBe("button");
    expect(submit.styleSource).toBe("exact");
    expect(submit.style).toEqual({
      background: "#2563EB",
      color: "#FFFFFF",
      fontSize: 16,
      fontWeight: 700,
      fontFamily: "Inter",
      radius: 6,
      borderWidth: 2,
      borderColor: "#FF0000",
      padding: [12, 16, 12, 16],
      gap: 4,
      opacity: 0.5,
    });
    const note = root.children[1];
    expect(note.text).toBe("Hello");
    expect(note.nativeType).toBe("Text");
    expect(note.role).toBe("none");
  });

  it("keeps untagged nodes with own text or interaction", async () => {
    const result = await render(<Untagged />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
    });
    const page = cap.elements[0];
    expect(page.id).toBe("page");
    expect(page.text).toBeNull();
    const summary = page.children.map((c) => [c.id, c.nativeType, c.text]);
    expect(summary).toEqual([
      [null, "Text", "Forgot password?"],
      [null, "View", null],
      [null, "TextInput", null],
      ["inner", "View", null],
    ]);
    expect(page.children[2].role).toBe("textfield");
  });

  it("does not absorb text into a tagged non-interactive view", async () => {
    function Welcome() {
      return (
        <View testID="root">
          <Text>Welcome</Text>
        </View>
      );
    }
    const result = await render(<Welcome />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const root = cap.elements[0];
    expect(root.text).toBeNull();
    expect(root.children.map((c) => [c.id, c.text])).toEqual([[null, "Welcome"]]);
  });

  it("absorbs a single text child and its text style into a pressable", async () => {
    function Button() {
      return (
        <Pressable testID="go" onPress={() => {}} style={{ color: "#111111" } as ViewStyle}>
          <Text style={{ color: "#FFFFFF", fontSize: 14, fontWeight: "600" }}>
            Sign in
          </Text>
        </Pressable>
      );
    }
    const result = await render(<Button />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const go = cap.elements[0];
    expect(go.text).toBe("Sign in");
    expect(go.children).toEqual([]);
    expect(go.style.color).toBe("#111111");
    expect(go.style.fontSize).toBe(14);
    expect(go.style.fontWeight).toBe(600);
  });

  it("copies the text colour when the host has none", async () => {
    function Button() {
      return (
        <Pressable testID="go" onPress={() => {}}>
          <Text style={{ color: "#FFFFFF" }}>Sign in</Text>
        </Pressable>
      );
    }
    const result = await render(<Button />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    expect(cap.elements[0].style.color).toBe("#FFFFFF");
  });

  it("emits each text of a pressable with several texts", async () => {
    function Button() {
      return (
        <Pressable testID="go" onPress={() => {}}>
          <Text>One</Text>
          <Text>Two</Text>
        </Pressable>
      );
    }
    const result = await render(<Button />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const go = cap.elements[0];
    expect(go.text).toBeNull();
    expect(go.children.map((c) => c.text)).toEqual(["One", "Two"]);
  });

  it("never absorbs hidden text", async () => {
    function Button() {
      return (
        <Pressable testID="go" onPress={() => {}}>
          <Text style={{ opacity: 0 }}>Secret</Text>
        </Pressable>
      );
    }
    const result = await render(<Button />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    expect(cap.elements[0].text).toBeNull();
    expect(cap.elements[0].children).toEqual([]);
  });

  it("marks opacity zero nodes as not visible", async () => {
    function Ghost() {
      return (
        <View testID="ghost" style={{ opacity: 0 }}>
          <View testID="child" />
        </View>
      );
    }
    const result = await render(<Ghost />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
    });
    expect(cap.elements[0].visible).toBe(false);
    expect(cap.elements[0].children[0].visible).toBe(false);
  });

  it("uses the given viewport verbatim", async () => {
    const result = await render(<Form />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
      viewport: { width: 412, height: 915, density: 2.625 },
    });
    expect(cap.viewport).toEqual({ width: 412, height: 915, density: 2.625 });
    expect(JSON.parse(fs.readFileSync(out, "utf8")).viewport).toEqual(
      cap.viewport,
    );
  });

  it("falls back to the runtime window for the viewport", async () => {
    const result = await render(<Form />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
    });
    expect(cap.viewport.width).toBeGreaterThan(0);
    expect(cap.viewport.density).toBeGreaterThan(0);
  });

  it("rejects a capture with a bad field", async () => {
    const result = await render(<Form />);
    const { out } = capture();
    captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
    });
    const written = JSON.parse(fs.readFileSync(out, "utf8"));
    const validate = new Ajv2020({ strict: false }).compile(schema);
    written.source = "bogus";
    expect(validate(written)).toBe(false);
    delete written.screen;
    written.source = "rn-structural";
    expect(validate(written)).toBe(false);
  });

  it("maps text styles from the Text host", async () => {
    function Label() {
      return (
        <Text testID="label" style={styles.label}>
          Sign in
        </Text>
      );
    }
    const result = await render(<Label />);
    const { out } = capture();
    const cap = captureStructure(result, {
      screen: "s",
      state: "default",
      device: "d",
      out,
    });
    expect(cap.elements[0].style).toEqual({
      color: "#FFFFFF",
      fontSize: 16,
      fontWeight: 700,
      fontFamily: "Inter",
    });
  });

  it("converts any React Native colour string to hex", async () => {
    function Colours() {
      return (
        <View testID="root">
          <View testID="hsl" style={{ backgroundColor: "hsl(120, 100%, 50%)" }} />
          <View testID="named" style={{ backgroundColor: "rebeccapurple" }} />
          <View testID="clear" style={{ backgroundColor: "transparent" }} />
          <View testID="short" style={{ backgroundColor: "#0f0" }} />
          <View testID="bogus" style={{ backgroundColor: "not-a-colour" }} />
          <Text testID="hwb" style={{ color: "hwb(0 0% 0%)" }}>
            x
          </Text>
        </View>
      );
    }
    const result = await render(<Colours />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const byId = Object.fromEntries(cap.elements[0].children.map((c) => [c.id, c.style]));
    expect(byId.hsl.background).toBe("#00FF00");
    expect(byId.named.background).toBe("#663399");
    expect(byId.clear.background).toBe("#00000000");
    expect(byId.short.background).toBe("#00FF00");
    expect(byId.bogus.background).toBeUndefined();
    expect(byId.hwb.color).toBe("#FF0000");
  });

  it("folds nested untagged Text into the parent text", async () => {
    function Heading() {
      return (
        <View testID="root">
          <Text testID="h">
            Welcome <Text style={{ fontWeight: "bold" }}>back</Text> friend
          </Text>
        </View>
      );
    }
    const result = await render(<Heading />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const h = cap.elements[0].children[0];
    expect(h.id).toBe("h");
    expect(h.text).toBe("Welcome back friend");
    expect(h.children).toEqual([]);
  });

  it("keeps a nested Text that has its own testID separate", async () => {
    function Heading() {
      return (
        <Text testID="h">
          Welcome <Text testID="em">back</Text>
        </Text>
      );
    }
    const result = await render(<Heading />);
    const { out } = capture();
    const cap = captureStructure(result, { screen: "s", state: "default", device: "d", out });
    const h = cap.elements[0];
    expect(h.text).toBe("Welcome");
    expect(h.children.map((c) => [c.id, c.text])).toEqual([["em", "back"]]);
  });
});
