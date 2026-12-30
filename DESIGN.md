---
name: Protodactyl
description: A quiet neutral frame around a mockup, in light and dark.
colors:
  bg-app: "#FAFAFA"
  bg-app-dark: "#171717"
  bg-panel: "#FAFAFA"
  bg-panel-dark: "#171717"
  bg-raised: "#FFFFFF"
  bg-raised-dark: "#1F1F1F"
  bg-hover: "#F0F0F0"
  bg-hover-dark: "#262626"
  bg-active: "#E5E5E5"
  bg-active-dark: "#333333"
  bg-selected: "#FFFFFF"
  bg-selected-dark: "#333333"
  bg-canvas: "#F2F2F2"
  bg-canvas-dark: "#0A0A0A"
  grid-dot: "#D9D9D9"
  grid-dot-dark: "#262626"
  border: "#E5E5E5"
  border-dark: "#2B2B2B"
  border-strong: "#D4D4D4"
  border-strong-dark: "#3D3D3D"
  text: "#0A0A0A"
  text-dark: "#F0F0F0"
  text-2: "#5F5F5F"
  text-2-dark: "#ACACAC"
  text-3: "#737373"
  text-3-dark: "#8A8A8A"
  primary: "#171717"
  primary-dark: "#E5E5E5"
  primary-text: "#FAFAFA"
  primary-text-dark: "#171717"
  ring: "#8F8F8F"
  ring-dark: "#8F8F8F"
  accent: "#2563EB"
  accent-dark: "#4C8DFF"
  error: "#C81E1E"
  error-dark: "#F26B6B"
  warn: "#8A5300"
  warn-dark: "#E8B04B"
  info: "#1D5FBF"
  info-dark: "#6BA4F2"
  pass: "#19734A"
  pass-dark: "#4CC38A"
  shadow: "#0000002E"
  shadow-dark: "#00000080"
  scrim: "#0A0A0A40"
  scrim-dark: "#0A0A0A99"
typography:
  title:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
  body:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
  tab:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 500
  heading:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 600
  label:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
  meta:
    fontFamily: "Geist, system-ui, sans-serif"
    fontSize: "11px"
    fontWeight: 400
  literal:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "12px"
    fontWeight: 400
rounded:
  sm: "4px"
  md: "6px"
  lg: "8px"
spacing:
  xxs: "2px"
  xs: "4px"
  sm: "6px"
  space: "8px"
  md: "12px"
components:
  button:
    textColor: "{colors.text}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "28px"
    padding: "0 8px"
  button-hover:
    backgroundColor: "{colors.bg-hover}"
  button-active:
    backgroundColor: "{colors.bg-active}"
  button-secondary:
    backgroundColor: "{colors.bg-raised}"
    textColor: "{colors.text}"
    typography: "{typography.label}"
    rounded: "{rounded.md}"
    height: "28px"
    padding: "0 8px"
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-text}"
    rounded: "{rounded.md}"
    height: "28px"
    padding: "0 8px"
  icon-button:
    textColor: "{colors.text-2}"
    rounded: "{rounded.md}"
    size: "28px"
  view-tab:
    textColor: "{colors.text-2}"
    typography: "{typography.tab}"
    rounded: "{rounded.md}"
    height: "26px"
    padding: "0 10px"
  view-tab-active:
    backgroundColor: "{colors.bg-active}"
    textColor: "{colors.text}"
  input:
    backgroundColor: "{colors.bg-raised}"
    textColor: "{colors.text}"
    typography: "{typography.label}"
    rounded: "{rounded.md}"
    height: "28px"
    padding: "0 8px"
  list-row:
    textColor: "{colors.text-2}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "28px"
  list-row-active:
    backgroundColor: "{colors.bg-active}"
    textColor: "{colors.text}"
  popover:
    backgroundColor: "{colors.bg-raised}"
    rounded: "{rounded.lg}"
    padding: "4px"
  canvas-card:
    backgroundColor: "{colors.bg-canvas}"
    rounded: "{rounded.lg}"
---

# Design System: Protodactyl

## Overview

**Creative North Star: "The Quiet Frame"**

The mockup is the subject and the editor stays quiet around it. Top bar, side panels and status bar share one neutral tone, and the canvas is a rounded hairline card set into that frame. The colour a person notices belongs to the mockup; the editor's own colour marks a selection or reports a status.

The interface is dense and made to sit beside a terminal for long stretches: 28px rows and inputs, 26px tabs, 13px text. Light and dark are equal. Every colour is one `light-dark()` pair in `editor/src/theme.css`, and the theme follows the system unless the person chooses light or dark (`editor/src/theme-mode.ts`, stored under `protodactyl.theme`, applied as `data-theme` on the root element).

The web editor (Preact, plain CSS) is the source documented here. The native desktop app keeps its own copy of the tokens in `crates/protodactyl-desktop/src/ui/theme.rs` and is the second consumer of this system, so a token change has to reach both.

**Key Characteristics:**
- One frame tone; hairlines and neutral fills do the separating.
- Geist for the interface, monospace for literals.
- Neutral fills for hover and selection; blue for the selection on the canvas.
- One Lucide icon set, inline, in the current text colour.
- Short state changes only. Authored motion belongs to the mockup, in the preview.

## Colors

A grey ramp with no tint, one blue, and four status colours. In the frontmatter the plain name is the light value and the `-dark` name is the dark value. In CSS there is one variable, `--name`, holding both.

### Primary
- **Ink** (`--primary`, `--primary-text`): the inverted fill for the few solid controls: the armed canvas tool, the submit button of a palette form, a checked box and the slider thumb. Near-black in light, near-white in dark.

### Secondary
- **Selection Blue** (`--accent`): the selected node on the canvas, its resize handles, and the marks of direct manipulation around it (draw box, drop target, insertion line, inline text outline). See the named rule for the other places the code uses it today.

### Neutral
- **Frame** (`--bg-app`, `--bg-panel`): the same value in each theme. Top bar, side panels, status bar, flows and preview bars, the tokens view.
- **Raised** (`--bg-raised`): inputs, selects, bordered buttons, popovers, dialogs, the canvas toolbar.
- **Hover** (`--bg-hover`) and **Active** (`--bg-active`): the pointer fill and the chosen fill.
- **Selected Segment** (`--bg-selected`): the chosen half of a segmented switch, which sits on a `--bg-hover` track.
- **Canvas** (`--bg-canvas`) and **Grid Dot** (`--grid-dot`): the stage behind the mockup, dotted every 16px with 1px dots.
- **Hairline** (`--border`) and **Strong Hairline** (`--border-strong`): the first for dividers, cards and inputs; the second for selects, checkboxes, secondary buttons, slider tracks and scrollbars.
- **Text** (`--text`), **Secondary Text** (`--text-2`), **Muted** (`--text-3`): content; labels, idle rows, idle icons and placeholders; disabled items.
- **Device Rim** (`--device-rim`): transparent in light, `--border-strong` in dark, so a dark device stays visible.
- **Shadow** (`--shadow`) and **Scrim** (`--scrim`): under floating surfaces and behind modal dialogs.

### Status
- **Error** (`--error`): failures, invalid fields. The canvas also uses it for measurement lines, spacing labels and snap guides.
- **Warning** (`--warn`): warnings and the reconnecting state.
- **Info** (`--info`): informational compare findings, and the chip naming a token alias.
- **Pass** (`--pass`): the live dot, a passing report, a copied confirmation.

### Named Rules
**The Canvas Blue Rule.** New work uses `--accent` only to say "this is selected or about to change on the canvas". Frame chrome stays neutral. The shipped code also uses it for: flow card selection and focus, preview hotspot hints, variant cell focus, photo tiles (hover, focus, current), layer drag and drop marks, the override mark beside a property, change pulses, text selection, and accent-severity compare outlines. Do not add to that list.

**The Status Only Rule.** Red, amber, blue-grey info and green report a fact that a file or a check produced. They never decorate and never stand alone: a word or icon goes with them.

**The Muted Is Disabled Rule.** `--text-3` as a text colour is for `:disabled`, nothing else. A test enforces it. Quiet text that can be read and used is `--text-2`.

## Typography

**Interface Font:** Geist (with `system-ui, sans-serif`), bundled at 400, 500 and 600.
**Literal Font:** JetBrains Mono (with `ui-monospace, monospace`), bundled at 400 and 500.

Inter is also bundled. It is the default font of text inside a mockup, not an interface font.

### Hierarchy
- **Title** (600, 14px): dialog titles. The command palette input is 14px too.
- **Body** (400, 13px, 1.4): the page default, list row names, menu items.
- **Tab** (500, 13px): view tabs in the top bar. Left panel tabs use 12px at 500.
- **Heading** (600, 12px): panel titles (`.panel-title`) and section headings (`h3.label`). Sentence case.
- **Label** (400, 12px): property labels, field text, status bar, hints.
- **Meta** (400, 11px): badges, column headers, shortcuts, help lines, zoom readout.
- **Literal** (400, 12px, or the size around it): the `.mono` class and `code`.

Inputs, the zoom readout and percentages use tabular figures.

### Named Rules
**The Literal Rule.** Monospace marks something a person could copy into a file or a terminal: ids, commands, command names, token paths and values, hex, paths, property paths, and measured values in reports. Sentences, labels and button text are Geist.

## Layout

The shell is a three-row grid: top bar 44px, workspace, status bar 28px. The workspace is three columns: left 240px, canvas fluid, right 336px. The left column stacks Screens (two parts, at least 120px) over the Layers, Components and Tokens tabs (three parts), divided by one hairline. The side columns have no border toward the canvas; the card's own hairline does that work.

Rows and inputs are 28px (`--row`, `--input`). Panel headers are 36px. Spacing steps are 2, 4, 6, 8 (`--space`) and 12px. Panel content is inset 12px; scrolling lists are inset 6px so row fills stay rounded and clear of the edge. Property rows are a two-column grid of an 84px label and the control. Nesting indents 24px.

There are no width breakpoints. Dialogs cap themselves with `calc(100vw - 32px)` and a `vh` maximum: command palette 560px wide at 12vh from the top, photo picker 640px at 8vh.

## Elevation & Depth

Depth is tonal and drawn with hairlines. The frame is flat. A shadow means a surface floats over content.

### Shadow Vocabulary
- **Popover** (`--popover-shadow`, `0 10px 24px var(--shadow)`): command palette, photo picker, token picker, tool popovers, activity and problems lists, thumbnail popover, reference lists.
- **Low** (`0 1px 3px var(--shadow)`): the canvas toolbar and the canvas tool alert.

Notes pinned inside the canvas (render warnings, compare messages, canvas error, preview toast) use a hairline on Raised with no shadow. Modal dialogs add `--scrim`.

## Shapes

Three radii: 4px for small inner parts (checkbox box, segment in a switch), 6px for controls and rows (`--radius`), 8px for cards, popovers, dialogs and the canvas (`--radius-lg`). Borders are 1px. Rows that run edge to edge (findings, problems, group rows) are square. Status dots are 6px circles; canvas resize handles are 8px squares.

## Components

### Buttons
Quiet until used. The default button is transparent with a transparent 1px border, 28px high, 6px radius, 8px side padding.
- **Hover:** `--bg-hover`. **Active:** add `.active` for `--bg-active`. **Disabled:** `--text-3`, default cursor.
- **Secondary** (`.text-button` and in-panel actions): Raised fill with a hairline.
- **Primary:** Ink fill. Hover keeps the fill at 0.88 opacity.
- **Icon** (`.ghost-icon` 28px, `.small` 24px; `.icon-button` 28px): icon in `--text-2`, turning `--text` on hover (`.ghost-icon`). Give it an `aria-label`. A menu button that is open takes `--bg-active`.

### Tabs and segmented switch
26px pill tabs with `--text-2`; hover turns the text to `--text`, the chosen one takes `--bg-active`. The platform switch is a `--bg-hover` track with 2px padding holding 24px segments; the chosen segment takes `--bg-selected`.

### Inputs, selects, checkboxes
Raised fill, hairline, 6px radius, 28px high, 12px text in panels. Placeholders are `--text-2`. Invalid: `--error` border with the message under the field, its hint and path included. Selects hide the native arrow and draw a chevron through the `.select` wrapper; in the top bar they are borderless until hover. A checkbox is a 16px box inside a 24px target, Ink when checked, half opacity when disabled. Every control has a programmatic label.

### List rows
28px, 6px radius, `--text-2`, one line with ellipsis. Hover `--bg-hover`, selected `--bg-active` with `--text`. Row actions (layer eye, token actions) are hidden until hover, focus or selection, and always shown where there is no hover (token table).

### Panels
A panel is a header (36px, 12px title, icon actions at the right) over a scrolling body. Sections inside the properties panel have 8px 12px 12px padding and a bottom hairline. Section titles in the properties panel are buttons that fold the section, with a 12px chevron; a folded section still shows its error. An empty panel says so in one `--text-2` line that names the next step.

### Popovers and dialogs
Raised, hairline, 8px radius, popover shadow, 4px padding for menus. Menu items are 28px minimum, with an optional second line at 11px. A context menu lists icon, label and shortcut; the destructive item comes last, in `--error`, under a hairline. Every action in it can also be reached without a right-click. Dialogs sit on the scrim and carry `role="dialog"`.

### Canvas
The card: `--bg-canvas`, hairline, 8px radius, clipped, dot grid behind the mockup. The toolbar floats top left (Raised, 8px radius, 3px padding, low shadow); the armed tool is Ink. The zoom group (out, percent, in) sits bottom right on the same Raised ground; the percent fits the mockup to the view. Selection is a 1px crisp blue outline; hover is a 1px `--text-3` outline.

### Focus, motion, icons
- **Focus:** `2px solid var(--ring)`, offset 1px, on `:focus-visible`. Scrolling row lists pull it inside with -1px. The palette input shows focus as a ring-coloured bottom border.
- **Motion:** `--ease` (120ms ease-out) on background, colour and border. Change pulses fade once (600ms on layers and canvas outlines, 1000ms for `.pulse`). Under `prefers-reduced-motion: reduce` all transitions and animations stop, and `.pulse` becomes a static 1px accent outline. The mockup's own transitions, entrances and press feedback play only in the preview, which has its own Reduce motion switch that follows the system until someone changes it.
- **Icons:** Lucide paths in `editor/src/icons.tsx` through `<Icon name size>`: 24 grid, stroke 2, round caps, `currentColor`, `aria-hidden`. Default 16px; 14px beside text; 12 and 13px in dense controls. Add a path there, not a new library.

## Do's and Don'ts

### Do:
- **Do** define every colour in `editor/src/theme.css` as a `light-dark()` pair, and update the list in `editor/tests/unit/theme.test.ts` with it.
- **Do** keep text, accent and status colours at 4.5:1 or better on panel, raised and hover grounds in both themes, and the focus ring at 3:1 on panels (`properties.test.ts`).
- **Do** use `--row`, `--input`, `--radius`, `--space` and `--ease` instead of repeating their values.
- **Do** give every input, select and textarea a label (`properties.test.ts`).
- **Do** keep SVG flow labels at 11px or larger (`theme.test.ts`).
- **Do** use the words screen, state, layer, component, token, flow, preview and compare, in plain short sentences that name the thing and the next step.

### Don't:
- **Don't** write a hex value outside `theme.css`. The one exception is `src/defaults.ts`, which holds content written into mockup files.
- **Don't** use `rgb()`, `hsl()`, gradients, blur, backdrop filters or drop-shadow effects in editor code. `panels/player.ts` is exempt because it paints the mockup.
- **Don't** load a font or any asset from a URL. Editor sources contain no `http` links.
- **Don't** colour the latest-activity dot with the accent; it is `--text-2`.
- **Don't** use `--text-3` for readable text.
- **Don't** add blue to frame chrome.
- **Don't** add decorative motion to the editor.
