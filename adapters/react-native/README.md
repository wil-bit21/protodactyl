# @protodactyl/react-native

Adapter for React Native and Expo apps. It registers one harness route per screen so `protodactyl compare` can capture every state in a browser, and it records a structural snapshot of a rendered screen in Jest when no browser is available.

## Install

```sh
npm install --save-dev @protodactyl/react-native
```

Peer dependencies: `react`, `react-native`. For structural capture also `@testing-library/react-native` and `test-renderer`. Requires Node 22.13 or newer.

## Harness route

```tsx
import { defineProtodactylScreen, ProtodactylHarnessRoute } from "@protodactyl/react-native";
import { LoginScreen } from "../src/LoginScreen";

const login = defineProtodactylScreen({
  component: LoginScreen,
  states: {
    default: { error: null },
    error: { error: "Wrong password" },
  },
  platform: "android",
});

export default function Route() {
  return <ProtodactylHarnessRoute screen={login} />;
}
```

On web in development, or in a production web export built with `EXPO_PUBLIC_PROTODACTYL=1`, the active state is read from the `protodactyl-state` query parameter, for example `/login?protodactyl-state=error`. Without the parameter the `default` state renders. An unknown state renders the text `unknown protodactyl state "<name>"`.

Production exports ignore the parameter unless you opt in at build time: `EXPO_PUBLIC_PROTODACTYL=1 npx expo export --platform web`. Serve the result with a single-page fallback (for example `npx serve -s dist`) and pass its URL to `protodactyl compare --target rn --url`. `forcePlatform` stays inactive in such exports (it only acts in development), so a screen with `platform` set renders with the web platform there. Do not ship a build made with this flag.

## Structural capture

```tsx
import { render } from "@testing-library/react-native";
import { captureStructure } from "@protodactyl/react-native/structural";

test("login", async () => {
  const result = await render(<LoginScreen error={null} />);
  captureStructure(result, {
    screen: "login",
    state: "default",
    device: "pixel-8",
    out: "captures/login.default.json",
    viewport: { width: 412, height: 915, density: 2.625 },
  });
});
```

`viewport` is optional and used verbatim when given; without it the capture falls back to the runtime `Dimensions` window and `PixelRatio`, which under Jest are the mock defaults, so pass the mockup device size. When `protodactyl capture rn --structural` runs the test it sets `PROTODACTYL_VIEWPORT` to `<width>x<height>@<density>` (for example `412x915@2.625`) next to `PROTODACTYL_SCREEN`, `PROTODACTYL_STATE`, `PROTODACTYL_DEVICE` and `PROTODACTYL_OUT`; the scaffolded test parses it into `viewport`.

Elements follow the web collector: every node with a `testID` is kept, and an untagged node is kept when it is visible and has its own text or is interactive (`onPress`, a button or link role, `TextInput`, `Switch`); other untagged nodes are collapsed into their nearest kept ancestor. Text is the node's own string children, plus direct untagged `Text` children for tagged or interactive nodes; a container never repeats its descendants' text. Nodes with `display: none` or `opacity: 0`, and their descendants, get `visible: false`. The `testID` is written unchanged as the element `id`. Bounds are `null` and `styleSource` is `exact`.

## Capture schema

`tests/fixtures/capture.schema.json` is the output of `protodactyl schema capture`. A Rust test in `protodactyl-cli` fails when it drifts from the CLI. Refresh it with:

```sh
cargo run -q -p protodactyl-cli --locked -- schema capture > adapters/react-native/tests/fixtures/capture.schema.json
```
