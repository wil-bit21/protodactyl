## Tagging

Give each component that maps to a node a test ID with its node ID:

```tsx
testID="<id>"
```

If `idTagPrefix` is set in `design/protodactyl.json`, put the prefix in front of the ID (for example `testID="<prefix><id>"`). The Pattern line in `protodactyl context` already includes it.

## Theme export

Generate the colors and tokens module:

```sh
protodactyl token export --target rn --out src/theme/tokens.ts
```

Read colors in components with `const colors = useColors()`. Re-run the export after token changes.

Shadow tokens (type `shadow`, for example `elevation.card`) export as `lightShadows.elevationCard` and `darkShadows.elevationCard`, each `{ boxShadow: "..." }`; `useShadows().elevationCard` picks by colour scheme. Spread it into a style.

## Capture

- `protodactyl scaffold rn <screen> [--component <import>] [--force]` writes `protodactyl/<screen>.screen.tsx`, `app/__protodactyl__/<screen>.tsx` (Expo Router only) and `protodactyl/<screen>.structural.test.tsx`.
- `protodactyl capture rn <screen[@state]>` captures through Expo web. It starts the dev server itself unless `capture.rn.devServer` or `--url` gives one. `--url` is a base URL such as `http://localhost:8081`; it also works with `protodactyl compare --all --target rn` (`capture rn` takes one screen).
- Route mode (default): the page is `capture.rn.routes` for the key `screen@state`, then `screen`, else `/<screen>`. `--route <path>` overrides it; `--route` and `--harness` conflict. A state without its own route key adds `?protodactyl-state=<state>`.
- Harness mode: `--harness` opens `/__protodactyl__/<screen>`, which renders only the scaffolded screen. It needs the scaffolded Expo Router route `app/__protodactyl__/<screen>.tsx`. Use it when the real route needs login or navigation.
- Structural mode: `--structural` runs the jest test and needs no browser or server. It checks presence, text and declared styles only: no bounds, no pixels, so no position, size or pixel findings. `--structural` cannot be combined with `--route`, `--harness` or `--url` (nor with `--capture` on compare). It passes `PROTODACTYL_SCREEN`, `PROTODACTYL_STATE`, `PROTODACTYL_DEVICE`, `PROTODACTYL_OUT` and `PROTODACTYL_VIEWPORT` (`WxH@density`, for example `412x915@2.625`) to jest; the scaffolded test hands the viewport to `captureStructure`.
- Against a production export, build it with `EXPO_PUBLIC_PROTODACTYL=1 npx expo export --platform web` so `useProtodactylState()` and harness routes honour `?protodactyl-state=`; serve it with `npx serve -s dist` and pass `--url`. Without the flag only the default state renders. Dev servers need no flag. `forcePlatform` stays inactive in such exports (development only), so a screen's `platform` is not applied there. Do not ship a build made with this flag.

## Compare

- `protodactyl compare <screen[@state]> --target rn` captures the running app, renders the mockup and diffs them. `--all` does every screen. `--capture <dir>` reuses a saved capture (`capture.json` plus `capture.png`) instead of capturing again. `--format md|json|html` picks the printed report; all three files are always written to `design/.protodactyl/reports/<stamp>-<screen>@<state>-rn`.
- Exit 0 means pass. Exit 3 (`DIFFS_FOUND`) means findings at error severity, and the envelope is still `ok: true`. `--strict` also fails on warnings. Exit 4 (`CAPTURE_FAILED`) means a capture failed, or the `--capture` folder was unusable (stale, mismatched or missing image). With `--all`, exit 4 only when a failed screen has code `CAPTURE_FAILED`; other per-screen errors give exit 3, and if no screen could run the first error's own code and exit apply.
- With `--all`, the summary has one row per screen with `status: ok` or `status: error`. A failed screen does not stop the others. Exit 4 takes precedence over exit 3 when any screen failed to capture.
- Read findings by severity: `error`, then `warn`, then `info`. Each finding sits at the cause: a wrong parent padding is one finding, not one per moved child. `expected` and `actual` are the values, `delta` the difference, and `hint` says what to change.
- A color, size or spacing finding may carry `tokenExpected` and `tokenActual`. `tokenExpected` set and `tokenActual` null usually means a hard-coded value where the token should be used; fix it in the app.
- An `info` finding that says to tag an element means the node was matched by a heuristic because the element has no ID. Add the tag shown in the hint so it matches exactly.
- `protodactyl report open [folder]` opens the newest report (or the given folder) in the browser; `--no-open` only prints the path.
- `--url`, `--route`, `--harness` and `--structural` pass through to the capture, as for `protodactyl capture rn`.

## Import

- Import when the app already exists and the mockup does not: `protodactyl import rn <screen> --url <base>` drafts one screen from the running app, and `protodactyl import rn --all --url <base>` drafts every Expo Router route. `--url` is a base URL such as `http://localhost:8081`. Build an export with `EXPO_PUBLIC_PROTODACTYL=1` first if you serve a production build. The full flag list is in the base guide.
- `--tokens match` binds colors, sizes and spacing to the tokens you already have, `--tokens infer` adds new tokens for values that have none, and `--tokens none` keeps raw values. The default is `match` when `tokens.json` has tokens, otherwise `infer`.
- Read the report in `design/.protodactyl/imports/<stamp>-<screen>/report.md` (`report.json` has the same data). For `--all`, the summary is in `<stamp>-all/summary/`. It lists generated ids, inferred tokens, low-confidence containers, sampled nodes and skipped routes.
- Inferred tokens get generic names. Rename them with `protodactyl token rename <old> <new>`; every reference in screens, components and aliases follows.
- Generated ids come from text and role. Tag the matching components with `testID="<id>"` using those ids so the next `compare` binds them exactly.
- A `compare` straight after import is clean only for tagged apps. Untagged screens give a draft that may report errors until you tag the elements.

## Device capture

- Capture the built app on a real Android phone or an emulator through `adb`, with no Expo or Metro run. You need `adb` (Android platform-tools; protodactyl looks at `PROTODACTYL_ADB`, then `ANDROID_HOME/platform-tools` or `ANDROID_SDK_ROOT/platform-tools`, then `PATH`), USB debugging turned on, the phone unlocked and the app installed.
- Step 1, once per phone: `protodactyl device add --from-adb` reads the phone's size, density, system bars and cutout and adds a device profile named after the model, for example `pixel-7a`. `--id my-pixel` picks another id (needed when the model's id already exists), `--serial <serial>` picks the phone when several are connected (`adb devices` lists them), and `--dry-run` shows the profile without writing it. A real phone almost never has the size of a built-in profile, and a compare against one reports a `size` error on the root whose hint points back to this step. Keep an ordinary app open and unlocked, with its status bar showing, while it runs: a lock screen, a chooser or a full-screen app gives wrong bars.
- Step 2, once per screen: tell protodactyl how to open it with a deep link your app handles, for example `protodactyl config set capture.device.links.login=myapp://login`. For a state use its own link, for example `protodactyl config set capture.device.links.login@error=myapp://login/error`; without one the screen's link gets `protodactyl-state=<state>` appended (read it in the app, as for web captures). A capture with no link fails with a usage error that names the key to set, unless you pass `--as-is`.
- Capture: `protodactyl capture rn home --source device --device pixel-7a` opens the link, waits for the screen to settle and writes `design/.protodactyl/captures/rn/<screen>@<state>/` (a folder of its own: host captures go to `rn-web` and `rn-structural`, so a device capture never replaces them, and the last device run wins). `--source emulator` uses a running emulator, `--serial <serial>` chooses between several, and `--as-is` captures whatever is on the screen now without opening a link, for a screen you reached by hand. Capture-time problems (for example insets that could not be read) print as warnings with code `DEVICE_CAPTURE`.
- Compare: `protodactyl compare home --target rn --source device --device pixel-7a` captures and compares in one step, and `--all` works the same for every screen. `--source` cannot be combined with `--capture`, `--route`, `--harness`, `--url` or `--structural`; `--as-is` cannot be combined with `--all`; `--serial` and `--as-is` need `--source`. Use `--device <id>` on both commands so the mockup is drawn on the phone's own profile.
- Ids: `testID="<id>"` becomes the Android resource-id and binds exactly; views without a `testID` are matched by text and position, and `accessibilityLabel` is never used as an id.
- App setup: install a build of the app that handles your link's scheme (`scheme` in `app.json` for Expo), because the link is opened with an Android view intent.
- One window: `adb` dumps the active window only. A dialog or sheet that is open hides the screen behind it, so capture that state on its own and do not expect the base screen's elements in it.
- What differs from a host capture: the system bars are left out on both sides, colours are sampled from the screenshot, font sizes are not checked (the report says `font sizes are not checked on device captures`), and a phone in night mode compares in the project's dark mode. The order is `--mode`, then the mode the screen is pinned to, then night mode, then the default; a screen pinned to another mode keeps its pin and the report says so. The `idTagPrefix` of `protodactyl.json` is stripped from resource-ids as in other captures. A phone with a non-default font size adds a note, and elements cut off by a scrolling list are measured by their visible part and noted.
