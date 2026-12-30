# Protodactyl agent guide

Protodactyl keeps a mockup project in `design/` inside your app: `protodactyl.json` (manifest), `tokens.json` (design tokens), `flows.json` (screen links), `screens/<id>.json` and `components/<id>.json`. Run `protodactyl` from the app root, or pass `--project DIR`. Add `--json` to any command for a machine-readable envelope.

## Start here

You have not used Protodactyl before. This guide and `--help` on every command are all you need.

1. In the app's root folder run `protodactyl init --kit ios` (iPhone look) or `protodactyl init --kit material3` (Android look). It creates `design/` with colours, spacing, type styles and components. `protodactyl kit list` describes the kits. The `json ops` examples in the chapters are written for a project made with `protodactyl init --kit ios` and are applied in order to one project: later blocks use screens and components that earlier blocks create. On another kit, token, component and variant names differ: see "Using the examples on another kit" in the authoring chapter and swap the names before you apply a block. Snippets work on every kit unchanged.
2. Read the sketch chapter first: it is the shortest way to draw and change screens. The three build chapters after it cover the JSON underneath. Print one with `protodactyl guide --topic <name>`:
   - sketch: draw and change screens with `protodactyl sketch`, a few indented lines for each screen. It applies, checks and renders in one command.
   - authoring: build a screen with `protodactyl apply`: tokens, rows and columns, icons, placeholder pictures, components, states, flow links, snippets, undo. Its `json ops` blocks build a coffee-shop app on the iOS kit.
   - layout: how sizes, rows, columns, scrolling, safe areas and bottom bars behave.
   - visuals: icons, placeholder pictures, shadows, text decoration, device frames and system UI.
3. `protodactyl schema ops` lists every op for `protodactyl apply` with a one-line summary, `protodactyl schema op <name>` shows one with an example and `protodactyl schema node` shows every node field. `protodactyl snippet list` lists ready-made screen parts (app bar, tab bar, cards, keyboard and more): use them, they look like a real app.
4. After every batch run `protodactyl validate`, then `protodactyl render <screen> --out <file.png>` and look at the image. Aim for a screen that looks like a real app, not boxes: real copy, icons, pictures, depth.
5. The other topics are sections of this page. Print one alone with `protodactyl guide --topic <name>`:
   - editing: `apply`, `--dry-run`, `--expect-rev`, and which rev each write command takes.
   - import: turn a running web, React Native, Flutter or Compose screen into a draft mockup.
   - compare: how `compare` treats untagged elements, safe areas and off-screen nodes.
   - serve: the local web editor, its port and its security model.
   - errors: every error code with the fix, and the warnings that do not fail a command.

How to print the guide:

- `protodactyl guide` prints this page only.
- `protodactyl guide --topic <name>` prints one topic: `sketch`, `authoring`, `layout`, `visuals`, `editing`, `import`, `compare`, `serve` or `errors`. A wrong value is `USAGE` (exit 1) and the hint lists the possible values.
- `protodactyl guide --topic all` prints everything: this page, then sketch, authoring, layout and visuals (about 90 KB, so print it only when you need it all).
- `--target flutter|compose|rn|web` appends that framework's tagging, theme export, capture and compare setup at the end. It works alone and together with `--topic`.

## Workflow

1. Context: run `protodactyl context <screen> --target <target>` to get the screen spec, tokens and tagging rules before you write code. A project made with `init --kit` has no target yet, so pass `--target` (also to `compare`) or set one once with `protodactyl config set targets=web`.
2. Build: implement the screen in the app code, tagging each widget with the node ID from the context.
3. Compare: run `protodactyl compare <screen> --target <target>`. It captures the running app, diffs it against the mockup and writes a report. Use `protodactyl render <screen> --out <file.png>` only to look at the mockup alone. The target guide (`protodactyl guide --target <target>`) has the capture and compare setup.
4. Fix: change the app to match the mockup, or change the mockup if the design is wrong. Then run `protodactyl validate`.

Author the design with `protodactyl sketch <file>`, a short indented notation (`protodactyl guide --topic sketch`). Underneath it is `protodactyl apply <ops.json>`, a JSON array of ops such as `node.add`, `node.set`, `token.set` and `state.add`, which you can also write yourself. Use `protodactyl validate` to check the project after changes. The authoring chapter (`protodactyl guide --topic authoring`) walks through building a screen. `protodactyl undo` takes back the last write.

- `screen.add` takes `id` plus optional `device`, `name`, `from` (copy a screen) or `root` (a full node tree for the new screen). `from` and `root` cannot be combined.
- `token.rename` takes `from` and `to`, moves the token and rewrites every `{from}` reference in screens, components, overrides, variant rules and alias tokens. `protodactyl token rename <from> <to>` does the same.

## Files and IDs

- IDs are lowercase letters and digits separated by single hyphens, such as `sign-in-button`. No uppercase, underscores or double hyphens.
- A node address is `screen/node`, or `screen/parent.child` for a nested node.
- A state address is `screen@state`, such as `checkout@error`.
- A token reference in a value is `{token.path}`, such as `{color.primary}`. Hex colors are `#RGB`, `#RRGGBB` or `#RRGGBBAA`.

## Editing

- Prefer `protodactyl apply <ops.json>` for several changes. Each op is applied in order and the batch is written once. Use `-` as the file to read ops from stdin.
- Use `--dry-run` with any write command to see the diff without changing files.
- `--expect-rev <REV>` guards a write against a read that is out of date. The REV depends on the command:
  - Project-level writes (`apply`, `screen add`, `component`, `device`, `flow`, `token`, `import`): take `data.projectRev` from `protodactyl validate --json`.
  - Screen-scoped writes (`node`, `state`, `annotation`, `screen set`, `screen rename`, `screen rm`): take `data.rev` from `protodactyl screen show <screen> --json`. It is the rev of that screen's file only.
  - A stale REV fails with `REV_CONFLICT` (exit 5). Read again and retry.
- Imported nodes can carry `imported: sampled`. `validate` reports them as warnings (only `IMPORTED_SAMPLED` comes from `validate`), which never fail `validate`. `IMPORT_LOW_CONFIDENCE` and `IMPORT_UNMATCHED_VALUE` are import warnings: they appear in the envelope of `protodactyl import` and nowhere else. Check the node against the app, then clear the mark with the `node.unset` op and `"keys": ["imported"]`.
- Single-change commands such as `protodactyl node set` are fine for one edit. Use `apply` for anything bigger.
- `protodactyl undo`, `protodactyl redo` and `protodactyl history` work on any recorded write, from the CLI or the editor. See the Undo and history section of the authoring chapter.

## Import

- `protodactyl import web|rn|flutter|compose <screen> [--url page | --route path | --capture dir | --module name]` turns a running app screen into a draft mockup: a new screen, optional new tokens, cropped images under `assets/images/imported/<screen>/` and a report in `design/.protodactyl/imports/<stamp>-<screen>/` (`report.json`, `report.md`). `--url` is a page URL for `web` and a base URL for `rn`; `flutter` runs the scaffolded `flutter test` harness instead of a URL; `compose` runs the scaffolded Gradle test (`--module` picks the Gradle module). `--capture` reuses a saved capture folder instead of capturing.
- Import needs a pixel capture: structural captures, captures without an image and captures with system UI are refused with `USAGE`. `--device` picks the screen device, default `defaultDevice` in `protodactyl.json`; the capture viewport must match it.
- `--tokens infer|match|none` chooses how values become tokens: `match` binds values to existing tokens, `infer` adds new tokens, `none` keeps raw values. `--mode m` picks the token mode and writes `mode: m` on the imported screen; without it the default is the first mode in `tokens.json`, the same mode `render` and `compare` use for a screen with no `mode`. An inferred token whose path already exists is saved with a `-2` suffix and listed under `collisions` in `report.json`, `report.md` and the `--all` summary. The default is `match` when `tokens.json` has tokens, otherwise `infer`. Values with no token give `IMPORT_UNMATCHED_VALUE` warnings in `match` mode; containers whose layout is a guess give `IMPORT_LOW_CONFIDENCE` warnings.
- `protodactyl import rn --all [--tokens infer|match|none] [--replace] [--url base]` imports every Expo Router route in one commit, from `app/` (or `src/app/` when `app/` is absent). Layouts, `+not-found`, `+html`, `+api`, test files and `__protodactyl__/` are ignored, route groups like `(tabs)` are dropped from the route, and the screen id is the route slug (`/settings/profile` is `settings-profile`, `/` is `index`). A dynamic route is imported only when `capture.rn.params` has its pattern (for example `"/user/[id]": {"id": "42"}`); otherwise it is skipped. Existing screens are skipped unless `--replace`; with `--replace` but without `--cascade`, screens that flows, states or annotations refer to are skipped and listed too. Any route that fails on its own (capture failure, viewport mismatch, an image or layout error) is listed in `skipped` and never stops the others, which are still committed. Exit 4 if any skipped route failed with `CAPTURE_FAILED`, otherwise exit 0. When nothing could be imported the failure's own error and exit code apply (`CAPTURE_FAILED` first if there is one), with every skipped route in `error.details.skipped`. `--tokens infer` infers tokens across all captured routes once. Routes are recorded in `capture.rn.routes` (the filled route for dynamic ones) and a summary is written to `design/.protodactyl/imports/<stamp>-all/summary/`, next to each screen's own `<stamp>-<screen>/` report. A route file with no usable ASCII screen id, or whose screen id is a Windows reserved name (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`), is skipped.
- An existing screen fails with `DUPLICATE_ID`. `--replace` removes it first and rewrites its imported images; `--replace` on a screen that does not exist is allowed and only lets the import overwrite leftover images under `assets/images/imported/<screen>/` (for example after `screen rm`), and without it a leftover different image fails with `INVALID_VALUE` and the hint "pass --replace to replace this screen's imported images"; if flows, states or annotations refer to it the import fails with `REFERENCED` unless `--cascade` is also given. `--state <name>` imports that app state as the screen's base; with `--capture`, the capture must have been taken in that state. A page or route is recorded in `capture.web` or `capture.rn.routes` so `compare` finds it again; files inside the project are stored as relative paths.
- Tagged captures (`data-mock-id` or the equivalent tag on every element) keep their tags as node ids and round-trip: `compare` on the imported screen is clean. A compare straight after import is clean only for tagged captures. Untagged captures give a draft with generated ids whose compare may report errors (exit 3), because import-created text and interactive nodes are graded as tagged, plus info and warn findings. Check generated ids, low-confidence containers and `imported: sampled` nodes in the report, then clear the marks.
- Background images are not imported. Imported shadows use default parameters (`x 0, y 2, blur 4, #00000033`) and are listed in the report as `shadow: parameters unknown`.
- `--dry-run` shows the diff and writes nothing; `--expect-rev` is always checked against the project rev (`data.projectRev` from `protodactyl validate --json`), never a screen rev, even with `--replace`, because the import also writes tokens and the manifest.

## Compare

- Untagged captured elements inside the region of a node marked `compare.ignore` are dropped without a finding.
- Host captures (the Flutter, Compose and web test harnesses) have zero safe-area insets. App code that uses `SafeArea` or its equivalent then agrees with the mockup, because `compare` resolves the mockup with the capture's insets. The report note "the mockup was resolved with zero insets because the capture carries no `safeArea`" only says which insets it used and needs no action.
- `protodactyl context` can list nodes that are off-screen at the designed offset. Two lists can appear. The first is for the device as designed, with its safe-area insets. The second is for a host capture, which has zero insets. When the second list appears it applies to `compare`: only those nodes are not expected, and every other node, including any the first list names, is. When only one list appears, it names the nodes a lazy list does not build, and `compare` does not expect them.
- `compare --all` prints the summary table and then the errors and warnings of each failing screen, so the report files need not be opened. With five or more size errors on one screen it adds a line about the font, the usual cause.
- `compare` also sees untagged images, `svg`, `canvas` and `video` elements as unmatched candidates; they are never reported as extras.

## Serve

- `protodactyl serve [--port p] [--open|--no-open]` starts the local web editor for this project and prints `serving <name> at <url>` (with `--json`, one envelope line `{"ok":true,"data":{"url","port"}}`), then runs until Ctrl-C. It opens the default browser unless `--no-open`; passing both `--open` and `--no-open` is `USAGE`.
- Without `--port` it uses the first free port in 4600-4699; `--port 0` lets the OS choose. A busy explicit port is `USAGE`.
- Security model: the server listens on 127.0.0.1 only and every request needs the random per-run token from the URL (`?t=...`, then a cookie). Requests with a foreign `Host` or `Origin` are refused. It serves only files under `design/` and the editor assets, never files outside the project. The token lives in `design/.protodactyl/serve.json` (`pid`, `port`, `token`), which is never served and is removed on exit; a stale file left by a killed server is ignored when nothing answers on its port.
- `protodactyl report open [report]` opens `<url>#/compare/<report>` in the editor when a server for this project is running; the report folder name must be a `protodactyl compare` report name. Otherwise it opens the report's `report.html`. `--no-open` only prints the URL or path.

## States and modes

- A state is a variant of a screen, such as loading or error. Add one with `protodactyl state add <screen> <state>`, then change nodes in it with `protodactyl state override`. Address it as `screen@state`.
- A mode is a named set of token values, such as `dark`, declared in `tokens.json`. Pass `--mode <name>` to `render`, `inspect` or `context` to see that mode. Leave it out when the project has no modes.

## Common errors

- `USAGE`: a flag or argument is wrong, or the ops file given to `apply` is missing. A wrong value for a flag with a fixed set of values (`--on`, `--action`, `--position`, `--kit`, `--topic`, `--format`) is `USAGE` with exit 1, and the hint lists the possible values. Run `protodactyl <command> --help` and fix the call, or pass an existing file (or `-` for stdin).
- `NO_PROJECT`: no `design/protodactyl.json` was found. Run `protodactyl init` in the app root, or pass `--project DIR`.
- `PROJECT_EXISTS`: `init` ran where a project already exists. Use the existing project instead.
- `PARSE_ERROR`: a JSON file or ops file is malformed, or a value in it is not one the schema accepts. The message names the file, the node and the field (`screens/home.json: node "root", field "layout.mode": unknown variant`) and the hint lists the accepted values. Fix that field.
- `INVALID_ID`: an ID is not kebab-case, or an address is malformed. Rename it to lowercase letters, digits and single hyphens.
- `INVALID_PROPERTY`: a property name or path is not valid for this node or file. Check field names with `protodactyl schema <kind>`.
- `INVALID_VALUE`: a value has the wrong type, or a mode is unknown. Check the schema and `protodactyl token list` for modes.
- `INVALID_OVERRIDE`: a state override cannot be applied: a duplicate id, an unknown or removed target, a bad index, or an `op` that is not `set`, `add`, `remove` or `replace`. Read the message, fix the override, and see `protodactyl schema op state.override`.
- `SCREEN_NOT_FOUND`: the screen ID does not exist. Run `protodactyl screen list` and use an existing ID, or add it with `protodactyl screen add`.
- `STATE_NOT_FOUND`: the state does not exist on that screen. Run `protodactyl screen show <screen>` and use a declared state, or add one with `protodactyl state add`.
- `NODE_NOT_FOUND`: the node address does not exist. Run `protodactyl inspect <screen>` to list node IDs.
- `TOKEN_NOT_FOUND`: the token path does not exist. Run `protodactyl token list` and use an existing path, or add it with `protodactyl token set`.
- `COMPONENT_NOT_FOUND`: the component ID does not exist. Run `protodactyl component list`.
- `DEVICE_NOT_FOUND`: the device ID does not exist. Run `protodactyl device list`, or add one with `protodactyl device add`.
- `DUPLICATE_ID`: the ID is already used in that scope. Pick another ID.
- `REFERENCED`: the item is still used elsewhere, such as by a flow or an instance. Remove the references first, or use `--cascade` where the command offers it.
- `UNKNOWN_ICON`: an error, not a warning, so it fails `validate` and every write (exit 2). An icon `src` is not a bundled name and not an asset. Copy a name from `protodactyl icon search`; a search word such as `cart` is not a name. `UNKNOWN_ASSET` is an error too, and so is `INVALID_VALUE` on a vector `src` that is not drawable path data; all are checked on every node, also one scrolled out of view or added by a state.
- `UNKNOWN_PHOTO`: an error, so it fails `validate` and every write (exit 2). A `photo:` source names a photo or a category that the bundle does not have, for example `photo:ramen`. The hint lists the forms (`photo:<id>`, `photo:<category>/<seed>`, `photo:<category>`), the categories, a guess such as `photo:food/ramen`, and `protodactyl photo search <word>`. `photo:` on an `icon` node is `INVALID_VALUE`: photos go on image nodes or in image fills.
- `VALIDATION_FAILED`: the project has errors. Read the listed diagnostics, fix them, then run `protodactyl validate` again.
- `REV_CONFLICT`: the file or project changed since your read. Re-read with the source named in Editing (`protodactyl validate --json` for project-level writes, `protodactyl screen show <screen> --json` for screen-scoped ones), check your change, and retry with `--expect-rev`.
- `DIFFS_FOUND`: exit 3. `protodactyl compare` finished and found errors above tolerance (warnings too with `--strict`). The result is still `ok: true`. Read the findings, fix the app or the design, and compare again.
- `CAPTURE_FAILED`: exit 4. A capture could not be taken, or the `--capture` folder lacks `capture.json` or its image. Check the app or dev server is reachable, a browser is installed (web), Gradle with `ANDROID_HOME` and a JDK 17 are set up (compose), the `capture.web` or `capture.rn.routes` entry exists (or pass `--url`), and the capture folder exists. On a phone or emulator (`--source`) it also means: no device is listed by `adb devices`, the phone is `unauthorized` (accept the USB debugging prompt), or the dump failed (unlock the phone and keep the app still on the screen, then capture again).
- `IO`: a file could not be read or written. Check the path and its permissions. If `details.reason` is `write_locked`, another process is writing to the project and nothing was written; run the command again.
- `INTERNAL`: a bug in protodactyl. Re-run with `--json`, and report the output.

Warnings do not fail a command. `validate` and write commands list them with a hint; read the hint. Text mode prints the first 10 on stderr and then a count, `--json` lists all of them in `warnings`.

- `UNBOUND_TEXT_BINDING`: component text has `{label}` where `label` is a declared prop. Write `{props.label}`.
- `ICON_WITHOUT_SOURCE`: an `icon` node has no `src`. Set `src` to an icon name (`protodactyl icon search <word>`) or an asset path.
- `TOKEN_TYPE_INFERRED`: `token.set` created a new token from a bare number and gave it the type `dimension`. Pass `type` (`dimension`, `number` or `fontWeight`) to choose; an existing token keeps its type and never warns.
- `NO_SYSTEM_UI_IGNORED`: `render --no-system-ui` without `--frame` changed nothing. Add `--frame`, or drop the flag.
- `ANCHOR_OFFSET_LARGE`: a node anchored to the bottom or right has an offset of more than half its parent. The offset is measured from that edge. See the layout chapter.
- `SCROLL_HUG`: a scroll frame is `hug` on its scrolled axis, so it never scrolls. Give it `fill` or a number.
- `SAFE_AREA_IGNORED`: `safeArea` is on a frame whose layout mode is `none`. Use a `row` or `column`, or add the inset to the position yourself.
- `CONTENT_UNDER_STATUS_BAR`: a text, an icon, a picture or a shape starts in the top inset of its device, under the clock and camera. A shape or a `cover` or `fill` image that is as wide as the screen and reaches the bottom of the inset counts as a background; a `contain` image never does. Every state of the screen is checked. The hint gives the command or commands that clear it, usually `protodactyl node set <screen>/<root> safeArea=top`; where none can, it says what to move and how far. When the root is a component instance, the first fix changes this screen only; a fix that edits the component comes second and says how many uses it changes. For new screens, start with a `status-pad` or an `app-bar`.
- `TEXT_OVERLAP`: a text is drawn over another one. Move one of them, or put them in a row or column.
- `OFF_SCREEN`: content lies outside the screen and nothing scrolls to it. Put it in a scroll frame, or make it smaller. `protodactyl sketch` also reports `TEXT_CUT` and `LOW_CONTRAST`; see the sketch chapter.
- `MOTION_IGNORED`: motion that has no effect, such as an empty `motion`, a `stagger` on a node without children or a `direction` on a transition that has none. Remove it.
- `FLOW_START_MISSING`: `flows.json` has links but no start screen. Run `protodactyl flow start <screen>`.
- `DEVICE_CAPTURE`: a capture from a phone or emulator (`--source`) had a problem that did not stop it, for example the insets or font scale could not be read or the screen did not settle. Read the message; the capture is still saved, and `compare` adds the same text to the report notes.
- `HISTORY_NOT_RECORDED`: the write succeeded but could not be added to the undo history. Fix or delete `design/.protodactyl/history.json`.
