<p align="center">
  <img src="media/protodactyl-logo.svg" alt="Protodactyl logo" width="120" />
</p>

<h1 align="center">Protodactyl</h1>

<p align="center">
  <strong>A local, agent-first mockup tool for app and web developers.</strong><br />
  Mockups live in your repo as plain files. A single Rust binary renders them, and coding agents build screens and check them against the design through a CLI.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg" /></a>
  <img alt="Status: early" src="https://img.shields.io/badge/status-early%20development-yellow.svg" />
</p>

<p align="center">
  <img src="media/editor-light.png" alt="The Protodactyl editor showing a food-delivery home screen in a phone frame, with the Screens list, Layers tree and Properties panel around it" width="860" />
</p>

<p align="center">
  <img src="media/editor-dark.png" alt="The same screen in the Protodactyl editor, switched to dark mode" width="860" />
</p>

---

## Why we built Protodactyl

Iterating on a design is harder than it should be. Mockup platforms that live in the cloud add lag to every change, or lack the tooling to support fast iteration. We couldn't find an option that runs fully on your own machine and lets AI create a design and keep refining it.

It is also expensive. Without a prototype to work from, an agent spends costly tokens building the application before anyone knows whether it understood what you wanted. When it gets it wrong, it spends even more tokens fixing it.

Protodactyl moves that iteration to before the build. The agent sketches the mockup in a text format, you look at it, ask for changes and repeat. Once you are happy with the design, the agent builds the app from it and checks the result against it.


## What agents get from it

Coding agents building an app need two things a picture cannot give them:

1. **Context while building.** The exact structure of each screen: its elements, layout, spacing, color and type tokens, components, states, and how screens connect.
2. **A way to check their work.** After building, `compare` reports concrete, fixable differences such as "`submit` is 8 px lower than designed" or "`title` uses 18 px, design says 22 px (`type.headline`)". The agent fixes the difference and checks again.

Protodactyl runs entirely on your machine. There is no cloud account, no emulator in the main loop, and no GPU requirement. Mockups are text files that diff cleanly in git, and people review them in a browser tab with `protodactyl serve` or in the [desktop app](#desktop-app), the one part that needs a graphics card.

## From idea to built app

You talk to your coding agent, and the agent uses the `protodactyl` commands. You review in the browser.

### 1. Sketch the screens

The agent starts from an iOS or Material 3 kit and draws the screens with `protodactyl sketch`, a notation of a few indented lines for each screen. One command creates the project if needed, applies the sketch, reports cut, overlapping, off-screen and hard-to-read text in words, and draws the changed screens side by side in one picture. Each screen is stored as one JSON file in `design/screens/`.

```text
screen home iphone-15 gap=12
  large-title "Hungry, Sam?"
  search-bar "Search dishes"
  chip-row All|Ramen|Tacos
  scroll pad=16 gap=12
    dish-card#ramen ramen "Miso Ramen" "25 min · $12.00" -> dish
```

A change is a few lines as well, such as `~ ramen "Shoyu Ramen"` to reword a card or `> chip-row before search-bar` to move the chips.

<p align="center">
  <img src="media/app-screens.png" alt="Three phone mockups of a food delivery app: a home screen with search, filters and dish cards, a dish screen with options, and a basket with a total and a pay button" width="860" />
</p>

### 2. Connect them into a flow

`flow link` records what each tap does in `design/flows.json`. The editor draws the links and lets you click through the screens as a prototype.

```sh
protodactyl flow link home/ramen-card --on tap --action navigate --to dish --transition push:250
protodactyl flow start home
```

`protodactyl flow start home` picks the screen the prototype opens on.

<p align="center">
  <img src="media/app-flows.png" alt="The flow view in the editor, with arrows from the home screen to the dish screen and on to the basket" width="760" />
</p>

### 3. Add motion

Screens can move the way the finished app will: screen changes, sheets, staggered lists, loading shimmer, spinners and press feedback. In a sketch it takes a few characters.

```text
screen home iphone-15
  scroll pad=16 gap=12 enter=slide-up:300:stagger=50
    dish-card#ramen ramen "Miso Ramen" "25 min · $12.00" press=scale -> dish expand:350
```

The preview plays it, and `protodactyl play home/ramen-card` draws the same moments side by side in one picture, so an agent can check them too. `context` gives the builder the same times and curves in the framework's own terms, and `scaffold html` writes them into the pages, switched off for people who ask for reduced motion. `render` and `compare` always show the screen at rest.

<p align="center">
  <img src="media/app-motion.png" alt="Five moments of a dish card growing into the dish screen, side by side, drawn by the play command" width="860" />
</p>

### 4. Review and change

`protodactyl serve` opens the editor. It follows the files, so the agent's changes appear while you watch, and edits you make in the browser go into the same files. Press **Preview** in the flow view to tap through the app on a device frame, starting from the screen set with `flow start`, then ask for changes until you are happy.

<p align="center">
  <img src="media/app-preview.png" alt="The preview before and after tapping a dish card: the home screen, then the dish screen" width="600" />
</p>

### 5. Hand over to the build

Before writing code, the agent asks for a brief with `protodactyl context <screen> --target web` (or `flutter`, `compose` or `rn`; `protodactyl init --target web` sets a default for the project). It lists every element with its size, spacing, tokens (under the framework's own names), flows and states. Trimmed from a login screen for the web:

```text
`root`  frame  layout column gap 16 (space.md) pad 24,24,24,24  fill #FFFFFF (var(--color-surface))
  `title`  text role=heading  text "Welcome back" (.type-headline)
  `submit`  frame role=button  fill(364)×fixed(48)  component button  fill #2563EB (var(--color-primary))
```

For the web the agent does not have to write the pages at all. `protodactyl scaffold html` writes one HTML page for each screen and state, with a shared stylesheet, the tokens and the fonts. The pages match the mockup when they are written, and the agent goes on from there with data and behavior.

### 6. Check what was built

`protodactyl compare <screen> --target web` (the same `--target` values as above, or none once the project has a default) captures the running app, lays it over the mockup and lists each difference with a fix hint. Here the built dashboard has a smaller title, a hard-coded button color and tighter card spacing than the design.

<p align="center">
  <img src="media/web-compare.png" alt="The compare view showing the mockup and the built page side by side, with four errors about font size, button color and card spacing" width="860" />
</p>

The agent reads the same findings from the command line, fixes the code and compares again. The command exits with code 3 while errors remain, so a script can tell.

## Web development

Protodactyl mocks up websites and web apps as well as phone apps. `web-desktop` (1440×900) and `web-mobile` (390×844) are built in, and `protodactyl device add` creates other sizes.

<p align="center">
  <img src="media/web-editor.png" alt="The editor showing a desktop sales dashboard with a sidebar, summary cards and a table of recent orders" width="860" />
</p>

Start a web project:

```sh
protodactyl init --target web
protodactyl screen add dashboard --device web-desktop
```

Once the design is approved, the shortest way to code is to let Protodactyl write the pages:

```sh
protodactyl scaffold html --check
```

It writes a page for each screen with `screens.css`, `tokens.css` and the fonts, tags every element and records the page addresses. `--check` then confirms that the pages match the mockup.

To connect a mockup to code you write yourself, in any web stack, follow these steps. Protodactyl reads the rendered page in a browser, so the stack does not matter.

1. **Share the tokens.** Export colors, spacing and type as CSS variables:

   ```sh
   protodactyl token export --target web --out src/styles/tokens.css
   ```

2. **Tag the elements.** Give each element the ID it has in the mockup, such as `<h1 data-mock-id="title">`.
3. **Point at the page.** Record its address once, using your dev server or an HTML file:

   ```sh
   protodactyl scaffold web dashboard --url http://localhost:5173/dashboard
   ```

4. **Compare.** With the page running, `protodactyl compare dashboard` opens it in headless Chrome, Chromium or Edge and reports the differences.

Already have a site? `protodactyl import web <screen> --url <page> --device web-desktop` turns a running page into a draft mockup. Check the draft before relying on it: fixed widths can come through as content-sized. `protodactyl guide --target web` has the full setup.

## Features

- **Text-based mockup format.** Screens, components, flows and design tokens are JSON files in `design/`, in a canonical form that keeps git diffs small.
- **Deterministic renderer.** The same file renders to the same pixels on Windows, macOS and Linux, on the CPU. Fonts come only from the project or from Protodactyl itself, never from the system.
- **Developer context.** `protodactyl context <screen>` produces a Markdown or JSON brief with layout, tokens mapped to each framework's names, components and states.
- **Compare without an emulator.** Captures run through each framework's own test tooling (Flutter, Jetpack Compose, React Native, web), then `protodactyl compare` reports structural and visual differences with fix hints.
- **Batched, safe edits.** Every change from the CLI or the editor goes through one operation path, with dry runs, revision checks, undo and redo.
- **Browser editor.** `protodactyl serve` opens a local editor that follows the files and shows what the agent changes as it happens. You can draw, move and resize elements on the canvas, insert snippets, photos and components, edit properties, tokens, states and links, and run commands from the palette (Ctrl+K). Edits share undo and redo with the CLI. The editor also shows compare and import reports. It binds to `127.0.0.1` only.
- **Motion that matches the app.** Ten screen transitions, entrances, loops, press feedback, scrolling and changes between states play in the preview, and the build brief carries the same times and curves. `protodactyl play` draws them as a film strip.
- **Light and dark editor.** The editor follows the system theme, or stays on the one you pick.
- **Bring your own agent.** Protodactyl has no AI inside and never calls a model. Your agent draws through the [skills](skills) or `protodactyl mcp`.
- **Compare versions.** `protodactyl diff [version]` draws every screen that changed since a git version, before and after, and lists the changed lines.
- **Share components.** `protodactyl component pull <folder>` copies components from another project with the tokens and files they use, and updates them when run again.
- **MCP server.** `protodactyl mcp` gives any MCP client tools to read, draw, look at, compare and undo. It runs on your machine, without an account.
- **States and notes.** Screens have named states such as `home@loading` that render, compare and appear in `context`. `protodactyl annotation add` attaches a note to a node, and the note shows up in `context` and `render` output.
- **Rendering options.** `render --frame` draws the device frame and system UI, `--mode dark` renders the dark tokens, and `render --all` and `compare --all` cover every screen in one run.
- **Phone and emulator capture.** `compare --source device|emulator` takes the screen from an Android phone or emulator over adb, and `device add --from-adb` makes a matching device profile.
- **Import existing screens.** `protodactyl import` turns screens an app has already built into draft mockups.
- **Bundled icons, photos and parts.** Search and export the 2,199 Lucide icons and 54 public-domain photos from the CLI. Eight device profiles, two starter kits (iOS and Material 3) and 15 ready-made snippets are built in.

## Benchmarks

Measured on a Windows 10 desktop with 8 logical processors. The scripts, method, limits and raw results are in [`benchmarks`](benchmarks).

### Mockup first against building directly

26 December 2026. Claude Code (Sonnet 5.6, medium effort) made the same 3-screen static web app both ways, with the same three rounds of change requests, three runs each. **For this small app, building directly was still a little cheaper: $0.23 against $0.31.** Values are medians, with the range in brackets.

| | Built directly | Mockup first |
| --- | ---: | ---: |
| Cost | $0.23 ($0.22 to $0.35) | $0.31 ($0.31 to $0.33) |
| Agent time | 73 s (70 to 111 s) | 101 s (100 to 122 s) |
| Output tokens | 10,463 (10,113 to 14,457) | 8,271 (8,070 to 9,274) |
| Automatic checks passed, of 12 | 12 (12 to 12) | 12 (12 to 12) |

| Step | Built directly | Mockup first |
| --- | ---: | ---: |
| First version | $0.12, 35 s | $0.14, 35 s |
| Change 1: colors and order | $0.04, 13 s | $0.03, 12 s |
| Change 2: compact cards | $0.05, 18 s | $0.03, 12 s |
| Change 3: empty state and wording | $0.02, 9 s | $0.03, 11 s |
| Build from the mockup and compare | | $0.08, 31 s |

A change cost about the same on the mockup as on this app's code. The extra cost of mockup first is the build step at the end, in which the pages are generated from the mockup and checked against it. In every mockup run the built pages passed `protodactyl compare`.

An earlier version of Protodactyl cost $0.95 and 232 s on the same task. The `sketch` notation and `scaffold html` account for most of the difference. We have not measured larger apps, native apps, or the time a person spends reviewing.

### Command speed

| Command | Median |
| --- | ---: |
| Apply a 3-screen app | 58 ms |
| Validate | 52 ms |
| Render one screen, 1x | 82 ms |
| Render one screen, 3x | 298 ms |
| Context for one screen | 251 ms |
| Compare a saved capture | 273 ms |
| Compare a live web page, with browser start | 1.8 s |

## Install

No Rust, Node.js or build step is needed.

**macOS and Linux**

```sh
curl -fsSL https://github.com/wil-bit21/protodactyl/releases/latest/download/install.sh | sh
```

**Windows (PowerShell)**

```powershell
irm https://github.com/wil-bit21/protodactyl/releases/latest/download/install.ps1 | iex
```

The installer downloads a ready-made binary for your system, checks its SHA-256, puts it on your PATH and adds the [Protodactyl skills](#agent-skills) for Claude Code and Codex if you have them. The binary goes to `~/.local/bin` on macOS and Linux and to `%LOCALAPPDATA%\Programs\protodactyl` on Windows. Open a new terminal afterwards and run `protodactyl --version`.

| Variable | Effect |
| --- | --- |
| `PROTODACTYL_VERSION` | Install a specific version, such as `0.1.0` |
| `PROTODACTYL_INSTALL_DIR` | Install somewhere else |
| `PROTODACTYL_NO_SKILL` | Do not add the agent skills |
| `PROTODACTYL_NO_PATH` | Do not change your PATH |
| `PROTODACTYL_REPO` | Download from another repository, such as a fork, as `owner/name` |
| `PROTODACTYL_DOWNLOAD_URL` | Download from another address, such as a mirror, instead of GitHub releases |

To uninstall, delete the `protodactyl` binary and the `skills/protodactyl*` folders in `~/.claude` and `~/.codex`, and remove the install folder from your PATH: the `export PATH` line the installer added to your shell profile, or the user Path entry on Windows.

### Desktop app

The editor also comes as a native desktop application, for people who would rather not work in a browser tab. It is drawn by the graphics card through [GPUI](https://www.gpui.rs), without a web view, and does what the browser editor does: the Design, Flows, Compare and Import views, the running preview, and the same tools, properties and shortcuts.

Download `protodactyl-desktop` for Windows x86_64, macOS on Apple silicon or Linux x86_64 from the [releases page](https://github.com/wil-bit21/protodactyl/releases/latest), unpack it and start it. It opens on a list of recent projects. A folder on the command line opens that project:

```sh
protodactyl-desktop path/to/my-app
```

<p align="center">
  <img src="media/desktop-app.png" alt="The desktop app on Windows with a food-delivery home screen in a phone frame, a selected title, and its properties on the right" width="860" />
</p>

Only the desktop app opens other folders, lists recent projects and creates new ones from a starter kit. Only the browser editor has an address you can bookmark that leads back to the same screen and layer.

It works on the same `design/` files as the CLI and follows them in the same way, so an agent's changes appear while you watch. It does not need `protodactyl serve`. The CLI is a separate download, and agents still need it. Neither download is signed yet, so Windows and macOS may ask you to confirm the first start.

## Agent skills

The repository is also a Claude Code plugin with five skills. The install script above adds them for you. To add only the skills, run this in Claude Code:

```text
/plugin install protodactyl --marketplace wil-bit21/protodactyl
```

On Claude Code older than 2.1.275, run `/plugin marketplace add wil-bit21/protodactyl` and then `/plugin install protodactyl@protodactyl`.

| Skill | Claude uses it to |
| --- | --- |
| `protodactyl` | Set up the tool and go from an idea to a checked app |
| `protodactyl-mockup` | Design and change screens, and show them to you |
| `protodactyl-build` | Write app code from an approved mockup |
| `protodactyl-check` | Compare a built screen with its mockup and fix the differences |
| `protodactyl-import` | Turn an existing app's screens into mockups |

Claude picks the right skill from what you ask. For another agent, or to change a skill for your team, copy the folders from [`skills`](skills) into the agent's skills folder, such as `.claude/skills` in your own repository. The skills do not include the `protodactyl` binary, so install that too.

## Your first mockup

### With an AI agent

Open your app folder in Claude Code or Codex and ask:

> Mock up a login screen and a home screen with Protodactyl. Show me before you build anything.

The agent creates the mockups, checks the renders and gives you a local link to the editor. You can also call a skill yourself: `/protodactyl-mockup a login screen and a home screen`, then `/protodactyl-build` once you approve the design. With the Claude Code plugin the names start with `protodactyl:`, for example `/protodactyl:protodactyl-mockup`. Ask for changes until you are happy, then tell it to build. It builds from the mockup and uses `protodactyl compare` to check the result.

Any other agent that can run shell commands works too. Tell it to run `protodactyl guide`.

### By hand

```sh
mkdir my-app
cd my-app
protodactyl init --kit ios
protodactyl screen add login --name "Log in" --device iphone-15
protodactyl snippet insert login status-pad --parent root
protodactyl snippet insert login large-title --parent root --set title="Welcome back"
protodactyl snippet insert login keyboard --parent root
protodactyl render login --frame --out login.png
protodactyl serve
```

`status-pad` leaves room for the clock and camera, so it goes first. `render` writes `login.png` with the device frame around the screen. `protodactyl serve` opens the editor in your browser. Press Ctrl+C to stop it. For an Android look, use `--kit material3` and `--device pixel-8`, and run `protodactyl snippet list` to see the other ready-made screen parts.

## What a screen looks like

Screens are plain JSON. This is a trimmed excerpt of a login screen, as it can be added to a project made with `protodactyl init --kit ios`:

```json
{
  "schema": "protodactyl/1",
  "id": "login",
  "name": "Log in",
  "device": "iphone-15",
  "root": {
    "id": "root",
    "type": "frame",
    "layout": { "mode": "column", "gap": "{space.md}", "padding": [24, 24, 24, 24], "align": "stretch" },
    "fill": "{color.surface}",
    "children": [
      { "id": "title", "type": "text", "role": "heading", "text": "Welcome back", "style": "{type.headline}" },
      { "id": "submit", "type": "instance", "component": "button", "variant": { "kind": "filled" }, "props": { "label": "Sign in" } }
    ]
  }
}
```

Colors, spacing, radii and type styles refer to tokens such as `{color.primary}`, which are defined once in `tokens.json` with light and dark modes.

## Command overview

| Command | Purpose |
| --- | --- |
| `protodactyl init` | Create a `design/` project in the current folder |
| `protodactyl guide` | Print the guide that teaches an agent how to use Protodactyl |
| `protodactyl sketch` | Draw and change screens from a few indented lines, then check and render them (the main way agents write mockups) |
| `protodactyl apply` | Apply a batch of JSON operations atomically (what `sketch` writes underneath) |
| `protodactyl kit`, `snippet` | Start from an iOS or Material 3 kit and insert ready-made screen parts |
| `protodactyl schema` | Show the file formats and every operation |
| `protodactyl screen`, `node`, `token`, `component`, `flow`, `device` | Create, read and change individual parts of the design |
| `protodactyl state` | Add and edit the named states of a screen, such as loading, error and empty |
| `protodactyl annotation` | Attach or remove a note on a node |
| `protodactyl config` | Change project settings in `protodactyl.json` |
| `protodactyl migrate` | Upgrade design files written by an older version |
| `protodactyl validate` | Check the project and report errors and warnings |
| `protodactyl render` | Render a screen, or all screens, to PNG or SVG |
| `protodactyl play` | Draw a screen opening, or what a tap does, as a film strip |
| `protodactyl inspect` | Print a screen's node tree or JSON |
| `protodactyl context` | Build the developer brief for a screen or component |
| `protodactyl capture` | Capture a built app's screens through its framework's test tooling |
| `protodactyl compare` | Compare built screens against the design and report differences |
| `protodactyl import` | Create draft mockups from screens an app has already built |
| `protodactyl scaffold` | Write the web pages from the mockup (`scaffold html`), or starter files for a framework adapter |
| `protodactyl report` | Open a saved compare report |
| `protodactyl serve` | Run the local browser editor, kept in sync with CLI changes |
| `protodactyl diff` | Show which screens changed since a git version, before and after |
| `protodactyl mcp` | Offer the design to an agent as a local MCP server |
| `protodactyl undo`, `redo`, `history` | Step through recorded changes |
| `protodactyl icon`, `photo` | Find, show and export bundled icons and photos |

There are 35 commands in all. Run `protodactyl <command> --help` for options. Add `--json` for stable, machine-readable output with error codes.

## Framework adapters

Designing and editing mockups needs only the `protodactyl` binary. To compare a built app against its mockups, Protodactyl captures screens through your framework's own test tooling, without an emulator.

| Framework | Setup |
| --- | --- |
| Web | Install Chrome, Chromium or Edge. Protodactyl finds it on your machine. See [Web development](#web-development). |
| Flutter | `flutter pub add --dev protodactyl_flutter --git-url https://github.com/wil-bit21/protodactyl --git-path adapters/flutter` |
| React Native and Expo | Clone this repository, run `npm install` and `npm pack` in [`adapters/react-native`](adapters/react-native), then install the `.tgz` file in your app with `npm install --save-dev` |
| Jetpack Compose | Clone this repository, then run `protodactyl scaffold compose <screen> --wire --adapter-path <clone>/adapters/compose` |

`protodactyl guide --target flutter|compose|rn|web` prints the full setup for each framework.

## Project layout

Protodactyl expects this layout inside your app repository:

```
design/
  protodactyl.json        project manifest: name, devices, targets, tolerances
  tokens.json        design tokens (W3C DTCG format) with modes
  components/        reusable components
  screens/           one JSON file per screen
  flows.json         navigation between screens
  assets/            fonts, icons and images used by the design
  .protodactyl/           generated renders, captures, reports and the undo history (init git-ignores it for you)
```

## Platforms and requirements

- **Operating systems:** Windows 10 or newer on x86_64, macOS 12 or newer on Apple silicon and Intel, and Linux on x86_64 and arm64 with glibc 2.35 or newer.
- **Core CLI:** nothing to install first. Creating, validating, rendering and editing mockups needs only the binary.
- **Compare:** the toolchain for each target you capture, such as the Flutter SDK, the Android SDK and Gradle, Node.js, or a Chromium-based browser.

## Development

To build from source you need Rust 1.100 (pinned in `rust-toolchain.toml`), Node.js 22.12 or newer and `wasm-bindgen-cli` 0.2.130. The editor is embedded in the binary, so build it first.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cd editor
npm ci
npm run build
cd ..
cargo install --path crates/protodactyl-cli --locked
```

The desktop app needs only Rust, plus the graphics headers on Linux (the `desktop` job in `.github/workflows/release.yml` lists the packages):

```sh
cargo run --release -p protodactyl-desktop -- examples/showcase/food
```

Checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Add `--exclude protodactyl-desktop` to the last two if you have not touched the desktop app. They finish much sooner, and Linux then needs no graphics headers.

The look of both editors is described in [`DESIGN.md`](DESIGN.md). The browser editor has its own tests:

```sh
cd editor
npx vitest run
npx playwright test --grep-invert @perf
```

The framework adapters have their own tests, each run from the repository root. Flutter needs version 3.50.3. Compose needs JDK 17 and an Android SDK with platform 37, with `JAVA_HOME` and `ANDROID_HOME` set.

```sh
(cd adapters/flutter && flutter pub get && flutter test)
(cd adapters/compose && ./gradlew :protodactyl-compose:testDebugUnitTest)
(cd adapters/react-native && npm ci && npm test)
```

`examples/flutter/e2e.sh` and `examples/compose/e2e.sh` test a whole example app with the `protodactyl` on your PATH, or the one `PROTODACTYL_BIN` names. On Windows, use the `.ps1` files next to them.

The pictures in this README come from the projects in [`examples/showcase`](examples/showcase). Take them again after a change to the editor's look, with a debug build of the binary in place:

```sh
cd editor
npm run screenshots
```

The workspace is organized as one Rust crate per concern: model, operations, layout, text, renderer (and its wasm build for the editor), icons, motion, context, capture, compare, import, server, CLI and desktop app. Each framework adapter is a small library in its own language.

## Releasing

Pushing a version tag builds the binaries for every platform and publishes them, with the installers and checksums, as a GitHub release.

```sh
git tag v0.1.0
git push origin v0.1.0
```

The tag must match the version in `crates/protodactyl-cli/Cargo.toml`. Running the release workflow by hand builds everything without publishing.

## Status

Protodactyl is in early development at version 0.1.0. The CLI, the renderer, compare, the browser editor, the flow preview with its motion, and the desktop app are built. The desktop app is the newest part and has been used on Windows only so far. The file format, command set and output may change before a stable release. Please pin a commit if you depend on it.

## Contributing

Issues and pull requests are welcome. Before opening a pull request, run the checks in [Development](#development) on your own machine, and keep changes focused on one concern. The repository's published workflow only builds releases; it does not run these checks for you.

## Third-party components

- **Lucide icons** (ISC License), bundled in `crates/protodactyl-icons/data`. See `crates/protodactyl-icons/data/LICENSE`, or run `protodactyl icon license`.
- **Inter** (SIL Open Font License 1.1), bundled with the renderer, the editor and the Flutter and Compose adapters, **JetBrains Mono** (SIL Open Font License 1.1), used by both editors, and **Geist** (SIL Open Font License 1.1), used by the browser editor and the desktop app.
- **GPUI** and **gpui-component** (Apache License 2.0), which draw the desktop app.

## License

Protodactyl is released under the [MIT License](LICENSE).
