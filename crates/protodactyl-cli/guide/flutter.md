## Tagging

Give each widget that maps to a node a key with its node ID:

```dart
key: const ValueKey('<id>')
```

If `idTagPrefix` is set in `design/protodactyl.json`, put the prefix in front of the ID (for example `ValueKey('<prefix><id>')`). The Pattern line in `protodactyl context` already includes it.

If the widget needs an accessibility identifier too, wrap it in `Semantics(identifier: '<id>')`.

## Theme export

Generate the colors and tokens file:

```sh
protodactyl token export --target flutter --out lib/theme/protodactyl_tokens.dart
```

The file defines `AppColors`, a `ThemeExtension`. Register it in `ThemeData.extensions`, then read it with `Theme.of(context).extension<AppColors>()`. Re-run the export after token changes. An app on `package:material_ui` cannot register this `ThemeExtension` (it is the `package:flutter/material.dart` class); use `AppColors.light` directly, together with `AppSpacing`, `AppRadius` and `AppTypography`.

Shadow tokens (type `shadow`, for example `elevation.card`) export as `AppShadows.light.elevationCard` and `AppShadows.dark.elevationCard`, each a `List<BoxShadow>`; use it as `BoxDecoration(boxShadow: ...)`.

## Capture

- Scaffold the harness test once per screen: `protodactyl scaffold flutter <screen>` writes `test/protodactyl/<screen>_protodactyl_test.dart` with one `Placeholder` entry per mockup state. Replace each `Placeholder` with the complete app widget for that state (the `MaterialApp` or `CupertinoApp` and the screen), built with fake data and no network. `--adapter-path <adapters/flutter>` also adds `protodactyl_flutter` to `dev_dependencies`; without it, run the `flutter pub add` command that scaffold prints. A screen that is not in `design/` gets the `default` state only.
- `examples/flutter` is a complete app with `login` and `home` tests, a `design/` mockup and an end-to-end script (`e2e.sh`, `e2e.ps1`) that runs a clean compare and then an injected bug.
- `protodactyl capture flutter <screen[@state]>` runs `flutter test` on that file in the app folder and writes `design/.protodactyl/captures/flutter/<screen>@<state>/` with `screen.png` and `capture.json`. Flutter is found through `PROTODACTYL_FLUTTER`, otherwise `flutter` on `PATH`. The first run can take a minute or more; a run that takes over 15 minutes is killed.
- The test must declare its fonts in `pubspec.yaml` and set `uses-material-design: true` when it uses Material icons. A missing font fails the capture with the family name and the fix. A timer that is still running when the screen is done fails the capture; cancel it in `dispose`.
- A plain `flutter test` (no `PROTODACTYL_OUT`) runs every scaffolded state as a smoke test: it pumps and settles the screen and checks the fonts, writes nothing, and fails on a pump error or a missing font. The app's own CI stays green.
- A text style passes the font check when its `fontFamily` or any `fontFamilyFallback` entry is loaded, and the capture reports the first loaded family. For `google_fonts`, bundle the font files as assets, declare them in `pubspec.yaml` and set `GoogleFonts.config.allowRuntimeFetching = false` in the test; a style such as `Inter_regular` with `fontFamilyFallback: ['Inter']` is captured as `Inter`.
- A missing system font (`Roboto`, `CupertinoSystem...`, `.SF...`) means the theme does not name the mockup font: set `ThemeData(fontFamily: ...)` or the `CupertinoThemeData` text theme to it, or bundle the font under assets and declare it in `pubspec.yaml`. The hint says so.
- A `TextField` is one `textfield` element with the typed value. Its label, hint, helper and error texts are separate text elements inside it, and the fill and `OutlineInputBorder` colour, width and radius are read as its box style. Underline borders are not captured.
- Material text styles carry a `letterSpacing` (for example 0.5 on `bodyLarge`) that the capture does not record. A hugging text that differs from the mockup only in width needs the same `letterSpacing` in its mockup text style.
- `Image.asset` images are decoded before the capture, so an unsized image gets its intrinsic size and its pixels are in `screen.png`.
- Elements outside the device viewport are dropped, so make mockups the device height.
- A `FlutterError` reported while the screen is built, such as a RenderFlex overflow, blocks the capture with the code `pump_exception`; fix the layout first.
- Exit 4 (`CAPTURE_FAILED`) carries the harness message and hint when the harness wrote one; otherwise `details.log` holds the first 30 and last 30 lines of the `flutter test` output.

## Compare

- `protodactyl compare <screen[@state]> --target flutter` captures the screen with `flutter test`, renders the mockup and diffs them. `--all` does every screen and state, one `flutter test` run each. `--capture <dir>` reuses a saved capture (`capture.json` plus `screen.png`) instead of capturing again. `--format md|json|html` picks the printed report; all three files are always written to `design/.protodactyl/reports/<stamp>-<screen>@<state>-flutter`.
- Exit 0 means pass. Exit 3 (`DIFFS_FOUND`) means findings at error severity, and the envelope is still `ok: true`. `--strict` also fails on warnings. Exit 4 (`CAPTURE_FAILED`) means a capture failed, or the `--capture` folder was unusable (stale, mismatched or missing image). With `--all`, exit 4 only when a failed screen has code `CAPTURE_FAILED`; other per-screen errors give exit 3, and if no screen could run the first error's own code and exit apply.
- With `--all`, the summary has one row per screen with `status: ok` or `status: error`. A failed screen does not stop the others. Exit 4 takes precedence over exit 3 when any screen failed to capture.
- Read findings by severity: `error`, then `warn`, then `info`. Each finding sits at the cause: a wrong parent padding is one finding, not one per moved child. `expected` and `actual` are the values, `delta` the difference, and `hint` says what to change.
- A color, size or spacing finding may carry `tokenExpected` and `tokenActual`. `tokenExpected` set and `tokenActual` null usually means a hard-coded value where the token should be used; fix it in the app.
- An `info` finding that says to tag an element means the node was matched by a heuristic because the element has no ID. Add the `ValueKey` shown in the hint so it matches exactly.
- If the capture image differs from the mockup by even one pixel in size, the report says the pixel diff was skipped.
- `protodactyl report open [folder]` opens the newest report (or the given folder) in the browser; `--no-open` only prints the path.
- `--url`, `--route`, `--harness` and `--structural` do not apply to `--target flutter`.

## Import

- Import when the app already exists and the mockup does not: run `protodactyl scaffold flutter <screen>` (a screen that is not in `design/` gets the `default` state only), replace the `Placeholder` with the app widget, then `protodactyl import flutter <screen>` drafts the screen from a `flutter test` capture. Without the scaffolded test file the command fails with a usage error that names the scaffold command. `--state <name>` captures that state of the harness and imports it as the screen. `--capture <dir>` imports a saved capture folder and needs neither Flutter nor the test file. The full flag list is in the base guide.
- `--tokens match` binds colors, sizes and spacing to the tokens you already have, `--tokens infer` adds new tokens for values that have none, and `--tokens none` keeps raw values. The default is `match` when `tokens.json` has tokens, otherwise `infer`.
- Read the report in `design/.protodactyl/imports/<stamp>-<screen>/report.md` (`report.json` has the same data). It lists generated ids, inferred tokens, low-confidence containers and sampled nodes. The source is `flutter-host`.
- Inferred tokens get generic names. Rename them with `protodactyl token rename <old> <new>`; every reference in screens, components and aliases follows.
- Generated ids come from text and role. Give the matching widgets `key: const ValueKey('<id>')` with those ids so the next `compare` binds them exactly.
- A `compare` straight after import is clean only for tagged apps. Untagged screens give a draft that may report errors until you tag the widgets.

## Device capture

- Capture the built app on a real Android phone or an emulator through `adb`, with no `flutter test` run. You need `adb` (Android platform-tools; protodactyl looks at `PROTODACTYL_ADB`, then `ANDROID_HOME/platform-tools` or `ANDROID_SDK_ROOT/platform-tools`, then `PATH`), USB debugging turned on, the phone unlocked and the app installed.
- Step 1, once per phone: `protodactyl device add --from-adb` reads the phone's size, density, system bars and cutout and adds a device profile named after the model, for example `pixel-7a`. `--id my-pixel` picks another id (needed when the model's id already exists), `--serial <serial>` picks the phone when several are connected (`adb devices` lists them), and `--dry-run` shows the profile without writing it. A real phone almost never has the size of a built-in profile, and a compare against one reports a `size` error on the root whose hint points back to this step. Keep an ordinary app open and unlocked, with its status bar showing, while it runs: a lock screen, a chooser or a full-screen app gives wrong bars.
- Step 2, once per screen: tell protodactyl how to open it with a deep link your app handles, for example `protodactyl config set capture.device.links.login=myapp://login`. For a state use its own link, for example `protodactyl config set capture.device.links.login@error=myapp://login/error`; without one the screen's link gets `protodactyl-state=<state>` appended (read it in the app, as for web captures). A capture with no link fails with a usage error that names the key to set, unless you pass `--as-is`.
- Capture: `protodactyl capture flutter home --source device --device pixel-7a` opens the link, waits for the screen to settle and writes `design/.protodactyl/captures/flutter/<screen>@<state>/` (the folder a host capture also uses, so the last run wins). `--source emulator` uses a running emulator, `--serial <serial>` chooses between several, and `--as-is` captures whatever is on the screen now without opening a link, for a screen you reached by hand. Capture-time problems (for example insets that could not be read) print as warnings with code `DEVICE_CAPTURE`.
- Compare: `protodactyl compare home --target flutter --source device --device pixel-7a` captures and compares in one step, and `--all` works the same for every screen. `--source` cannot be combined with `--capture`; `--as-is` cannot be combined with `--all`; `--serial` and `--as-is` need `--source`. Use `--device <id>` on both commands so the mockup is drawn on the phone's own profile.
- Ids: only `Semantics(identifier: '<id>')` reaches a device dump, as a resource-id; `key: const ValueKey('<id>')` does not, so a widget tagged only with a key is matched by text and position. Add the `Semantics` wrapper next to the key and the next compare binds it exactly. Flutter shows `Text` labels as the node's content description; protodactyl reads them as text and never as ids.
- App setup: the Android app needs an intent filter for your link's scheme on its main Activity and code that opens the screen, and the state when the link carries `protodactyl-state`, for example through your router; the capture fails with a hint when the link opens nothing.
- Empty first dump: a Flutter app can answer the first dump with an empty view before its semantics tree is built; protodactyl retries, and if the dump still fails the error asks you to keep the screen still and unlocked.
- One window: `adb` dumps the active window only. A dialog or sheet that is open hides the screen behind it, so capture that state on its own and do not expect the base screen's elements in it.
- What differs from a host capture: the system bars are left out on both sides, colours are sampled from the screenshot, font sizes are not checked (the report says `font sizes are not checked on device captures`), and a phone in night mode compares in the project's dark mode. The order is `--mode`, then the mode the screen is pinned to, then night mode, then the default; a screen pinned to another mode keeps its pin and the report says so. The `idTagPrefix` of `protodactyl.json` is stripped from resource-ids as in other captures. A phone with a non-default font size adds a note, and elements cut off by a scrolling list are measured by their visible part and noted.
