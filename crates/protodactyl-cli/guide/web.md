## Tagging

Give each element that maps to a node a data attribute with its node ID:

```html
data-mock-id="<id>"
```

If `idTagPrefix` is set in `design/protodactyl.json`, put the prefix in front of the ID (for example `data-mock-id="<prefix><id>"`). The Pattern line in `protodactyl context` already includes it.

## Theme export

Generate the stylesheet of tokens:

```sh
protodactyl token export --target web --out src/styles/tokens.css
```

Import it once in your global styles. Set `data-theme` on the root element to choose a mode, and use the CSS variables in your styles. Re-run the export after token changes.

Shadow tokens (type `shadow`, for example `elevation.card`) export as the CSS variable `--elevation-card`, for example `box-shadow: var(--elevation-card)`.

## Capture

- `protodactyl scaffold web <screen[@state]> --url <page>` stores the page in `capture.web` of `design/protodactyl.json` and prints the tagging pattern. Entries are keyed `screen` or `screen@state`, for example `"login": "index.html"` and `"login@error": "index.html?protodactyl-state=error"`.
- `--url` is a full page URL (`http://localhost:5173/login`) or a path to an HTML file relative to the app root. It is not a base URL: it cannot be combined with `--all`, which uses the `capture.web` entries.
- `protodactyl capture web <screen[@state]> [--url page] [--mode name]` opens the page in headless Edge or Chrome at the device viewport and records each `data-mock-id` element's bounds, text and computed styles. A state without its own entry appends `?protodactyl-state=<state>` to the screen's page, so make the page read that parameter. An explicit `--url` is used as given: no `?protodactyl-state=` is appended.
- Elements without `data-mock-id` are not matched exactly; the compare falls back to a heuristic match and reports an info finding that says to tag them.

## Compare

- `protodactyl compare <screen[@state]> --target web` captures the running app, renders the mockup and diffs them. `--all` does every screen. `--capture <dir>` reuses a saved capture (`capture.json` plus `capture.png`) instead of capturing again. `--format md|json|html` picks the printed report; all three files are always written to `design/.protodactyl/reports/<stamp>-<screen>@<state>-web`.
- Exit 0 means pass. Exit 3 (`DIFFS_FOUND`) means findings at error severity, and the envelope is still `ok: true`. `--strict` also fails on warnings. Exit 4 (`CAPTURE_FAILED`) means a capture failed, or the `--capture` folder was unusable (stale, mismatched or missing image). With `--all`, exit 4 only when a failed screen has code `CAPTURE_FAILED`; other per-screen errors give exit 3, and if no screen could run the first error's own code and exit apply.
- With `--all`, the summary has one row per screen with `status: ok` or `status: error`. A failed screen does not stop the others. Exit 4 takes precedence over exit 3 when any screen failed to capture.
- Read findings by severity: `error`, then `warn`, then `info`. Each finding sits at the cause: a wrong parent padding is one finding, not one per moved child. `expected` and `actual` are the values, `delta` the difference, and `hint` says what to change.
- A color, size or spacing finding may carry `tokenExpected` and `tokenActual`. `tokenExpected` set and `tokenActual` null usually means a hard-coded value where the token should be used; fix it in the app.
- An `info` finding that says to tag an element means the node was matched by a heuristic because the element has no ID. Add the tag shown in the hint so it matches exactly.
- `protodactyl report open [folder]` opens the newest report (or the given folder) in the browser; `--no-open` only prints the path.

## Import

- Import when the page already exists and the mockup does not: `protodactyl import web <screen> --url <page>` drafts one screen from a running page or an HTML file. `--url` is a full page URL (`http://localhost:5173/login`, `file:///path/index.html`), never a base URL. The page is recorded in `capture.web`. The full flag list is in the base guide.
- `--tokens match` binds colors, sizes and spacing to the tokens you already have, `--tokens infer` adds new tokens for values that have none, and `--tokens none` keeps raw values. The default is `match` when `tokens.json` has tokens, otherwise `infer`.
- Read the report in `design/.protodactyl/imports/<stamp>-<screen>/report.md` (`report.json` has the same data). It lists generated ids, inferred tokens, low-confidence containers and sampled nodes.
- Inferred tokens get generic names. Rename them with `protodactyl token rename <old> <new>`; every reference in screens, components and aliases follows.
- Generated ids come from text and role. Add `data-mock-id="<id>"` to the matching elements using those ids so the next `compare` binds them exactly.
- A `compare` straight after import is clean only for tagged pages. Untagged pages give a draft that may report errors until you tag the elements.
