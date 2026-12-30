# Authoring a mockup

This chapter builds a small coffee-shop app, one block at a time. Every block marked `json ops` is a JSON array for `protodactyl apply`: save it to a file and run `protodactyl apply file.json`, or pipe it with `protodactyl apply -`. The blocks are written for a project made with `protodactyl init --kit ios` and are applied in order to that one project, so a later block uses the screens and components that earlier blocks create. Ids do not repeat. On another kit, read Using the examples on another kit below before you apply a block.

Look up any op with `protodactyl schema op <name>` and any node field with `protodactyl schema node`. List all ops with `protodactyl schema ops`.

## Kits and the first commands

- `protodactyl init --kit ios` creates `design/` with the iOS look. `protodactyl init --kit material3` does the same with Material 3. `protodactyl init` alone gives a plain token set and no components. A wrong kit name is `USAGE` with the valid names in the hint.
- `protodactyl kit list` prints the kits. A kit gives tokens (colours with light and dark values, `space.*`, `radius.*`, `type.*`, `elevation.*`) and components (button, nav-bar, tab-bar, list-cell, text-field, switch, segmented and sheet on iOS). Use `protodactyl token list` and `protodactyl component list` to see what you have.
- Snippets work on every kit, and also on a project made without one. They add any token they need.
- Pick the device with `device` on `screen.add`. `protodactyl device list` shows the ids. Use `iphone-15` for the `ios` kit and `pixel-8` for the `material3` kit. Without `device` the screen uses `defaultDevice` from `protodactyl.json`.
- Run `protodactyl validate` after every batch and `protodactyl render <screen> --out <file.png>` to look at the result. Open the PNG. A screen that validates can still look wrong.

```sh
protodactyl init --kit ios
protodactyl render home --out home.png
```

## Using the examples on another kit

The blocks use the iOS kit's token names, component names and variants. Another kit, or a project made with plain `protodactyl init`, has different ones, and a block that names something missing is refused with a `VALIDATION_FAILED` error whose `details` list the cause: `UNKNOWN_TOKEN` for a missing token, `UNKNOWN_COMPONENT` for a missing component, `UNKNOWN_VARIANT_VALUE` for a variant value the component does not have (the screens it would create are then missing for every later block). Snippets are the exception: they work on every kit unchanged.

1. List what you have: `protodactyl token list`, `protodactyl component list` (props and variants of each) and `protodactyl component show <id>`. `protodactyl kit list` names the kits.
2. Swap the names in the block, then apply it. Do not guess: take the name from those lists.

The first names that differ, as the binary shows them:

- `color.background`: the `material3` kit has no such token. Its colours are `color.surface`, `color.surface-container`, `color.surface-container-highest`, `color.on-surface`, `color.on-surface-variant`, `color.primary`, `color.on-primary`, `color.primary-container`, `color.secondary-container`, `color.outline`, `color.outline-variant` and `color.error`. Plain `init` has `color.surface`, `color.surface-container`, `color.on-surface`, `color.on-surface-variant`, `color.primary`, `color.on-primary` and `color.outline-variant`.
- `type.title-2`, `type.title-3`, `type.subhead`, `type.footnote`: `material3` and plain `init` have only `type.body`, `type.caption`, `type.headline`, `type.label` and `type.title`. Pick the one closest in size from `protodactyl token list`.
- `color.orange`, `color.accent` (the block makes this one), `radius.xl` and `radius.card` (also made by a block): check `protodactyl token list`. Plain `init` has no `radius.xl`.
- The `button` component exists on `ios` and `material3`, not after plain `init` (which has no components). Its `kind` variant is `filled`, `tinted` or `plain` on `ios` and `filled`, `tonal`, `outlined` or `text` on `material3`, so `"kind": "tinted"` becomes one of the second list. The `ios` button also has a `size` variant, and `ios` has `list-cell`, `nav-bar`, `tab-bar`, `segmented`, `sheet`, `switch` and `text-field`; `material3` has `app-bar`, `card`, `checkbox`, `list-item`, `nav-bar`, `switch` and `text-field`, and its `switch` and `button` have no `size` variant.

If a block fails, nothing in it is written. Fix the name the error and its hint give, and apply the block again.

## Minimal screen

`screen.add` takes `id`, and optionally `name`, `device`, `from` (copy a screen) or `root` (the whole node tree). `from` and `root` cannot be combined. The root is a frame. Give it a fill from a token and `fill` sizes so it covers the screen.

```json ops
[
  {
    "op": "screen.add",
    "id": "home",
    "name": "Home",
    "device": "iphone-15",
    "root": {
      "id": "root",
      "type": "frame",
      "fill": "{color.background}",
      "layout": { "mode": "column" },
      "size": { "w": "fill", "h": "fill" },
      "children": [
        {
          "id": "title",
          "type": "text",
          "text": "Good morning",
          "style": "{type.title-2}",
          "fill": "{color.on-surface}"
        }
      ]
    }
  }
]
```

- A value in braces such as `{color.background}` is a token reference. Use tokens for every colour, size, radius and text style. A raw hex value works but the app cannot follow a theme change.
- `fill` on a `text` node is the text colour. `style` is a `type.*` token or an object with `fontFamily`, `fontSize`, `fontWeight`, `lineHeight` and `letterSpacing`.

## Tokens

`token.set` creates or changes a token. `type` is `color`, `dimension`, `number`, `typography`, `fontFamily`, `fontWeight`, `duration` or `shadow`. It is optional: an existing token keeps its type, and for a new token the binary infers it from the value (a hex string is a `color`, a number a `dimension`, an object `typography`, a list of layers `shadow`). Note that a bare number becomes a `dimension`, so give `type: number` or `type: fontWeight` when you mean those. Creating a new token from a bare number with no `type` prints the warning `TOKEN_TYPE_INFERRED` (it names the token and the type it got); pass `type` (`dimension`, `number` or `fontWeight`) and the warning goes away. An existing token keeps its type and does not warn. When it cannot infer the type, for example for a font name or a duration such as `200ms`, it refuses with a hint to pass `type`. Give `type` when in doubt. When the project has modes (the iOS kit has `light` and `dark`), set a colour once per mode with `mode`. A token without `mode` and a plain value sets every mode to that value. On the command line, `protodactyl token set color.accent '{"light":"#C2410C","dark":"#FB923C"}'` sets all modes at once when the keys are exactly the project's modes. Use `token.rename` to rename a token and every reference to it.

```json ops
[
  { "op": "token.set", "path": "color.accent", "type": "color", "value": "#C2410C", "mode": "light" },
  { "op": "token.set", "path": "color.accent", "type": "color", "value": "#FB923C", "mode": "dark" },
  { "op": "token.set", "path": "space.page", "type": "dimension", "value": 16 },
  { "op": "token.set", "path": "radius.card", "type": "dimension", "value": 16 }
]
```

## Rows, columns and text

A frame lays out its children with `layout.mode`: `column` stacks, `row` lines up, `none` lets each child sit at its own `position`. `gap` is the space between children. `padding` is one number or `[top, right, bottom, left]`. `align` is the cross axis (`start`, `center`, `end`, `stretch`). `justify` is the main axis (`start`, `center`, `end`, `space-between`, `space-around`). `size.w` and `size.h` are a number, `"hug"` (fit the content) or `"fill"` (take the free space). The next chapter, `protodactyl guide --topic layout`, has the rules.

This block moves the title into a header row and adds an intro line under it.

```json ops
[
  {
    "op": "node.add",
    "screen": "home",
    "parent": "root",
    "index": 0,
    "node": {
      "id": "header",
      "type": "frame",
      "layout": {
        "mode": "row",
        "align": "center",
        "justify": "space-between",
        "padding": [12, "{space.page}", 4, "{space.page}"]
      },
      "size": { "w": "fill", "h": "hug" }
    }
  },
  { "op": "node.mv", "screen": "home", "id": "title", "parent": "header" },
  {
    "op": "node.add",
    "screen": "home",
    "parent": "root",
    "node": {
      "id": "intro",
      "type": "frame",
      "layout": { "mode": "column", "padding": [0, "{space.page}", 12, "{space.page}"] },
      "size": { "w": "fill", "h": "hug" },
      "children": [
        {
          "id": "intro-text",
          "type": "text",
          "text": "Fresh roasts picked for you",
          "style": "{type.body}",
          "fill": "{color.on-surface-variant}"
        }
      ]
    }
  }
]
```

## An icon by name

An `icon` node takes `src`: a bundled icon name such as `bell`. Set its `size` and its `fill`, which colours the icon. `protodactyl icon search <word>` finds names. The Bundled icons section of `protodactyl guide --topic visuals` has the rules.

```json ops
[
  {
    "op": "node.add",
    "screen": "home",
    "parent": "header",
    "node": {
      "id": "bell",
      "type": "icon",
      "src": "bell",
      "size": { "w": 24, "h": 24 },
      "fill": "{color.on-surface}"
    }
  }
]
```

## A placeholder card

Mockups have no photos. Use `placeholder:<seed>` as the `src` of an `image` node: it draws a stable generated picture, and the same seed always draws the same one. Give an image node a `size`. This card has a picture, a title and a meta line, and the frame clips the picture to its rounded corners. `effects` takes `{elevation.sm}`, `{elevation.md}` or `{elevation.lg}`, which are shadow tokens.

```json ops
[
  {
    "op": "node.add",
    "screen": "home",
    "parent": "root",
    "node": {
      "id": "feed",
      "type": "frame",
      "layout": { "mode": "column", "gap": 16, "padding": [4, 0, 24, 0] },
      "size": { "w": "fill", "h": "hug" },
      "children": [
        {
          "id": "featured",
          "type": "frame",
          "layout": { "mode": "column", "padding": [0, "{space.page}", 0, "{space.page}"] },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            {
              "id": "card-latte",
              "type": "frame",
              "fill": "{color.surface}",
              "radius": "{radius.card}",
              "clip": true,
              "effects": ["{elevation.sm}"],
              "layout": { "mode": "column" },
              "size": { "w": "fill", "h": "hug" },
              "children": [
                {
                  "id": "card-latte-photo",
                  "type": "image",
                  "src": "placeholder:flat-white",
                  "fit": "cover",
                  "size": { "w": "fill", "h": 168 }
                },
                {
                  "id": "card-latte-body",
                  "type": "frame",
                  "layout": { "mode": "column", "gap": 6, "padding": [14, 16, 16, 16] },
                  "size": { "w": "fill", "h": "hug" },
                  "children": [
                    {
                      "id": "card-latte-title",
                      "type": "text",
                      "text": "Flat white, single origin",
                      "style": "{type.headline}",
                      "fill": "{color.on-surface}",
                      "maxLines": 1,
                      "overflow": "ellipsis"
                    },
                    {
                      "id": "card-latte-meta",
                      "type": "text",
                      "text": "4.8 · 12 min · Free delivery",
                      "style": "{type.caption}",
                      "fill": "{color.on-surface-variant}"
                    }
                  ]
                }
              ]
            }
          ]
        }
      ]
    }
  }
]
```

## A component with props, variants and rules

A component is a reusable node tree in `components/<id>.json`. `props` declares the inputs. Inside `base`, write `{props.label}` where the prop goes. It is `{props.label}`, never `{label}`: `validate` warns `UNBOUND_TEXT_BINDING` for a bare `{label}` and its hint gives the right form. `variants` lists the values of each variant axis. Each entry of `variantRules` has a `when` map (every key must match), a `target` node id inside `base`, and a `set` of fields to change. The root of `base` has the same id as the component.

`component.add` fails with `DUPLICATE_ID` when the id exists. `component.put` creates or replaces a component whole. To restyle one node of an existing component, address it by its node id: `protodactyl component set <id> --node <node-id> fill="{color.primary}" size.w=12` sets those fields on that node (`protodactyl component show <id>` prints the node ids; the root of `base` has the component's own id). An unknown id is refused with the list of the ids in that component. The older index form still works: `protodactyl component set <id> base.children.0.children.3.fill="{color.primary}"`.

```json ops
[
  {
    "op": "component.add",
    "component": {
      "schema": "protodactyl/1",
      "id": "tag",
      "props": { "label": { "type": "text", "default": "Tag" } },
      "variants": { "tone": ["neutral", "accent"] },
      "variantRules": [
        { "when": { "tone": "accent" }, "target": "tag", "set": { "fill": "{color.accent}" } },
        { "when": { "tone": "accent" }, "target": "tag-label", "set": { "fill": "{color.on-primary}" } }
      ],
      "base": {
        "id": "tag",
        "type": "frame",
        "fill": "{color.surface-container}",
        "radius": "{radius.full}",
        "layout": { "mode": "row", "align": "center", "padding": [4, 10, 4, 10] },
        "size": { "w": "hug", "h": "hug" },
        "children": [
          {
            "id": "tag-label",
            "type": "text",
            "text": "{props.label}",
            "style": "{type.caption}",
            "fill": "{color.on-surface-variant}"
          }
        ]
      }
    }
  }
]
```

## An instance with props, a variant and a partial size

An `instance` node names the component, passes `props` and picks `variant` values. A `size` on an instance changes only the fields it names: `{ "w": "fill" }` keeps the component's own height. To reset an axis to content size write `"h": "hug"`. `protodactyl schema op node.add` shows only the generic fields of an instance; it knows nothing about your components. `protodactyl component list` lists each component's props and variant axes (names only), and `protodactyl component show <id>` prints the whole component: each prop's definition and the values of every variant axis.

The iOS kit's `button` has the variants `kind` (`filled`, `tinted`, `plain`), `size` (`large`, `small`) and `disabled`.

```json ops
[
  {
    "op": "node.add",
    "screen": "home",
    "parent": "card-latte-body",
    "index": 0,
    "node": {
      "id": "card-latte-tag",
      "type": "instance",
      "component": "tag",
      "props": { "label": "Medium roast" },
      "variant": { "tone": "accent" }
    }
  },
  {
    "op": "node.add",
    "screen": "home",
    "parent": "card-latte-body",
    "node": {
      "id": "card-latte-order",
      "type": "instance",
      "component": "button",
      "props": { "label": "Order now" },
      "variant": { "kind": "filled" },
      "size": { "w": "fill" }
    }
  }
]
```

## States

A state is a named variant of a screen, such as loading or error. It holds a list of overrides. An override with a `set` changes fields of an existing node in that state only. `set` keys may be dotted paths such as `size.h`. An override with `"op": "add"` puts a new node under `target`, at `index` when given. Address a state as `screen@state`: `protodactyl render home@loading`.

```json ops
[
  {
    "op": "state.add",
    "screen": "home",
    "state": "loading",
    "overrides": [
      { "target": "title", "set": { "text": "Refreshing" } },
      { "target": "card-latte", "set": { "opacity": 0.35 } },
      {
        "op": "add",
        "target": "feed",
        "node": {
          "id": "loading-line",
          "type": "rect",
          "fill": "{color.surface-container}",
          "radius": "{radius.sm}",
          "size": { "w": "fill", "h": 14 }
        }
      }
    ]
  }
]
```

## Structural states

A state can also add, remove or replace nodes. Overrides apply in order, and they are validated: a node that is not there cannot be changed or removed. Each command creates the state when it does not exist.

- `protodactyl state add-node <screen> <state> '<node json>' --parent <id> [--index n]`
- `protodactyl state remove-node <screen> <state> <node>`
- `protodactyl state replace-node <screen> <state> <node> '<node json>'` (the new node may have a new id and keeps the old position)
- `protodactyl state override <screen> <state> <node> key=value ...` for a plain `set`
- the `state.override` op takes `override` with `op` (`set`, `add`, `remove` or `replace`), `target`, and `node` or `set`

```json ops
[
  {
    "op": "state.override",
    "screen": "home",
    "state": "empty",
    "override": { "op": "remove", "target": "featured" }
  },
  {
    "op": "state.override",
    "screen": "home",
    "state": "empty",
    "override": {
      "op": "add",
      "target": "feed",
      "node": {
        "id": "empty-note",
        "type": "text",
        "text": "Nothing brewing nearby yet",
        "style": "{type.body}",
        "fill": "{color.on-surface-variant}",
        "align": "center",
        "size": { "w": "fill", "h": "hug" }
      }
    }
  },
  {
    "op": "state.override",
    "screen": "home",
    "state": "empty",
    "override": {
      "op": "replace",
      "target": "intro-text",
      "node": {
        "id": "intro-empty",
        "type": "text",
        "text": "Try another area",
        "style": "{type.body}",
        "fill": "{color.on-surface-variant}"
      }
    }
  }
]
```

`INVALID_OVERRIDE` means an override cannot be applied. The message names the state, the target and the cause. Change the override:

- A duplicate id: the id is already on the screen, or another override in the state adds it. Pick a new id.
- A target that does not exist, or that an earlier override removed or replaced. Use an id that is there at that point.
- An `index` past the end of the parent's children.
- Adding a node with `node add` to the base screen when a state already adds a node with that id: the state now collides. Rename the new base node, because the state's node keeps working.

## Status bar colour

`statusBar` on a screen is `auto`, `light-content` (white icons and text) or `dark-content` (dark ones). `auto` picks from the colour under the bar. Set a different value per mode with a map from mode name to style. It only shows in a framed render (`render --frame`). The Visuals chapter has the rest of the system UI.

```json ops
[
  {
    "op": "screen.set",
    "screen": "home",
    "set": { "statusBar": { "light": "dark-content", "dark": "light-content" } }
  }
]
```

A state can carry its own `statusBar` next to its `overrides`. Write it with `screen.put`, because `state.add` has no field for it.

## Flow links

A flow link says what a gesture on a node does. `from` is `screen/node`. `on` is `tap`, `long-press`, `swipe-left`, `swipe-right` or `after-delay` (with `delay` in ms, `--delay 1500` on the command line). `action` is `navigate`, `back`, `overlay`, `close-overlay`, `open-url` or `set-state`. A `navigate` or `overlay` needs `to` (a screen id). `transition` is `{ "type", "duration": ms, "easing", "direction" }`; the last two are optional and the Motion part of the sketch chapter lists the types. `flow.start` picks the first screen: the editor's Preview and the prototype open there. The first `flow link` in a project with no start sets it to that link's source screen and says so; change it with `protodactyl flow start <screen>`. `validate` warns `FLOW_START_MISSING` when links exist and no start is set. Command line: `protodactyl flow link home/card-latte --on tap --action navigate --to detail --transition push:250`, or with an easing and a direction `--transition push:300:spring:up`.

This block makes a small `detail` screen, which the Replace section below replaces whole, and links to it and back.

```json ops
[
  {
    "op": "screen.add",
    "id": "detail",
    "name": "Detail",
    "device": "iphone-15",
    "root": {
      "id": "root",
      "type": "frame",
      "fill": "{color.background}",
      "layout": { "mode": "column", "padding": [60, 20, 20, 20] },
      "size": { "w": "fill", "h": "fill" },
      "children": [
        { "id": "back", "type": "icon", "src": "chevron-left", "size": { "w": 28, "h": 28 }, "fill": "{color.primary}" },
        { "id": "name", "type": "text", "text": "Flat white", "style": "{type.title-2}", "fill": "{color.on-surface}" }
      ]
    }
  },
  { "op": "flow.start", "screen": "home" },
  {
    "op": "flow.link",
    "from": "home/card-latte",
    "on": "tap",
    "action": "navigate",
    "to": "detail",
    "transition": { "type": "push", "duration": 250 }
  },
  { "op": "flow.link", "from": "detail/back", "on": "tap", "action": "back" }
]
```

## Motion fields

`motion` on any node says how it moves: `enter` plays once when the screen opens, `loop` repeats, `press` answers a finger. Only `type` is needed; `duration`, `delay` and `stagger` are in ms, at most 10000. The Motion part of the sketch chapter lists every type and easing and what real apps use them for.

- `protodactyl node set home/list 'motion={"enter":{"type":"slide-up","stagger":50}}'` sets it whole, `motion.enter.duration=300` changes one field and `protodactyl node unset home/list motion.loop` removes a part. A part must exist before one of its fields can be set.
- States, `platformSet` and component uses can change motion like any other field: `"set": { "motion.loop": { "type": "pulse" } }`.
- A link without `transition` plays `push` for a screen and `smart` for a state. `back` reverses the way in.
- `validate` warns `MOTION_IGNORED` about motion that does nothing.

## Snippets

A snippet is a ready-made part of a screen: `app-bar`, `tab-bar`, `search-bar`, `chip-row`, `card`, `list-row`, `large-title`, `status-pad`, `sheet`, `toast`, `keyboard`, `skeleton`, `skeleton-list`, `spinner` and `text-field`. Use them. They are sized and spaced like real apps, and they use tokens.

- `protodactyl snippet list` lists them with their params. `protodactyl snippet show <name>` is the reference for one: params with types and defaults, the tokens it uses and the node tree it inserts. For `list-row` it includes `avatar`, a placeholder seed that swaps the icon circle for a picture.
- `protodactyl snippet insert <screen> <name> --parent <id> [--id x] [--index n] [--set param=value]` inserts it, and the `snippet.insert` op does the same with `params`. A value that is valid JSON is read as JSON, so lists work: `--set items='["All","Pizza"]'`.
- The snippet's root gets `id` (the snippet name by default) and every other node id is prefixed with it, so insert twice with different `--id`. An id that already exists is refused with `DUPLICATE_ID`.
- `selected` on `tab-bar` and `chip-row` counts from 1, not 0. In the block below `"selected": 1` on the tab bar is its first tab, Home, and `"selected": 1` on the chip row is All; the profile screen in the visuals chapter passes `"selected": 4` for Account. `"selected": 0` is refused with a message that says the range.
- Stacked snippets sit flush against each other. Put them in a column frame and give that frame a `gap` for the vertical space. Do not pad each snippet.
- `status-pad` is an empty strip as tall as the status bar. Put it first in a screen that has no `app-bar`. The `app-bar` already pads the status bar (it is the inset plus 56 high), so a `status-pad` above it is not needed. If both are there, the inset is counted once, not twice. Use `status-pad` when the top of the screen is something else, such as a `large-title`, a `search-bar`, a picture or a header of your own without `safeArea`. `tab-bar`, `sheet`, `keyboard` and `toast` are pinned to the bottom and overlay the content. Reserve the space under the content they cover: bottom padding at least as tall as the bar (a `tab-bar` is 49 high plus the home-indicator inset, so 100 is safe).

```json ops
[
  { "op": "snippet.insert", "screen": "home", "parent": "root", "index": 0, "snippet": "status-pad" },
  { "op": "node.set", "screen": "home", "id": "status-pad", "set": { "fill": "{color.background}" } },
  {
    "op": "node.add",
    "screen": "home",
    "parent": "root",
    "index": 3,
    "node": {
      "id": "controls",
      "type": "frame",
      "layout": { "mode": "column", "gap": 12, "padding": [0, 0, 12, 0] },
      "size": { "w": "fill", "h": "hug" }
    }
  },
  {
    "op": "snippet.insert",
    "screen": "home",
    "parent": "controls",
    "snippet": "search-bar",
    "params": { "placeholder": "Search roasters and drinks" }
  },
  {
    "op": "snippet.insert",
    "screen": "home",
    "parent": "controls",
    "snippet": "chip-row",
    "params": { "items": ["All", "Espresso", "Filter", "Cold brew", "Tea"], "selected": 1 }
  },
  {
    "op": "snippet.insert",
    "screen": "home",
    "parent": "feed",
    "id": "card-mocha",
    "snippet": "card",
    "params": { "title": "Mocha, double shot", "meta": "4.6 · 9 min · Free delivery", "seed": "mocha" }
  },
  {
    "op": "snippet.insert",
    "screen": "home",
    "parent": "feed",
    "id": "card-chai",
    "snippet": "card",
    "params": { "title": "Masala chai", "meta": "4.9 · 15 min · $1.50 delivery", "seed": "chai" }
  },
  { "op": "node.set", "screen": "home", "id": "feed", "set": { "layout.padding": [4, 0, 100, 0] } },
  {
    "op": "snippet.insert",
    "screen": "home",
    "parent": "root",
    "snippet": "tab-bar",
    "params": {
      "items": [
        { "icon": "house", "label": "Home" },
        { "icon": "search", "label": "Explore" },
        { "icon": "heart", "label": "Saved" },
        { "icon": "user", "label": "Account" }
      ],
      "selected": 1
    }
  }
]
```

## Replace a screen whole

`screen.put` creates a screen or replaces it with a full screen object, in one op. Use it to redo a screen you have already built: states and annotations that you leave out are gone. `screen.add` on an id that exists fails with `DUPLICATE_ID`, and its hint points here. `component.put`, `tokens.put`, `flows.put` and `manifest.put` do the same for those files. This block replaces `detail` with a finished screen: a picture with a back button on top, the text and a bar with the order button.

```json ops
[
  {
    "op": "screen.put",
    "screen": {
      "schema": "protodactyl/1",
      "id": "detail",
      "name": "Detail",
      "device": "iphone-15",
      "statusBar": "light-content",
      "root": {
        "id": "root",
        "type": "frame",
        "fill": "{color.background}",
        "layout": { "mode": "column" },
        "size": { "w": "fill", "h": "fill" },
        "children": [
          {
            "id": "hero",
            "type": "frame",
            "layout": { "mode": "none" },
            "size": { "w": "fill", "h": 320 },
            "children": [
              {
                "id": "hero-photo",
                "type": "image",
                "src": "placeholder:flat-white",
                "fit": "cover",
                "size": { "w": "fill", "h": "fill" }
              },
              {
                "id": "back",
                "type": "frame",
                "fill": "#00000066",
                "radius": "{radius.full}",
                "layout": { "mode": "row", "align": "center", "justify": "center" },
                "position": { "x": 16, "y": 56 },
                "size": { "w": 40, "h": 40 },
                "children": [
                  { "id": "back-icon", "type": "icon", "src": "chevron-left", "size": { "w": 24, "h": 24 }, "fill": "{color.on-primary}" }
                ]
              }
            ]
          },
          {
            "id": "info",
            "type": "frame",
            "layout": { "mode": "column", "gap": 8, "padding": [20, 20, 0, 20] },
            "size": { "w": "fill", "h": "hug" },
            "children": [
              { "id": "name", "type": "text", "text": "Flat white, single origin", "style": "{type.title-2}", "fill": "{color.on-surface}" },
              { "id": "origin", "type": "text", "text": "Roasted this week in Bristol", "style": "{type.subhead}", "fill": "{color.on-surface-variant}" },
              {
                "id": "tags",
                "type": "frame",
                "layout": { "mode": "row", "gap": 8, "padding": [4, 0, 4, 0] },
                "size": { "w": "fill", "h": "hug" },
                "children": [
                  { "id": "tag-roast", "type": "instance", "component": "tag", "props": { "label": "Medium roast" }, "variant": { "tone": "accent" } },
                  { "id": "tag-fair", "type": "instance", "component": "tag", "props": { "label": "Fairtrade" } },
                  { "id": "tag-oat", "type": "instance", "component": "tag", "props": { "label": "Oat milk" } }
                ]
              },
              {
                "id": "about",
                "type": "text",
                "text": "Two ristretto shots with silky steamed milk. Notes of caramel and toasted hazelnut, a clean finish.",
                "style": "{type.body}",
                "fill": "{color.on-surface}",
                "size": { "w": "fill" }
              }
            ]
          },
          {
            "id": "action-bar",
            "type": "frame",
            "fill": "{color.surface}",
            "layout": { "mode": "row", "align": "center", "gap": 16, "padding": [12, 20, 12, 20] },
            "safeArea": ["bottom"],
            "constraints": { "h": "left-right", "v": "bottom" },
            "position": { "absolute": true, "x": 0, "y": 0 },
            "size": { "w": "fill", "h": "hug" },
            "children": [
              { "id": "price", "type": "text", "text": "$4.20", "style": "{type.title-3}", "fill": "{color.on-surface}" },
              { "id": "buy", "type": "instance", "component": "button", "props": { "label": "Add to order" }, "variant": { "kind": "filled" }, "size": { "w": "fill" } }
            ]
          }
        ]
      }
    }
  }
]
```

Flow links keep working when the node they name still exists after the replace. `detail/back` does, so its link stays. A link to a node the new screen lacks is a validation error, and `protodactyl validate` lists it.

## Undo and history

Every write through the CLI or the editor is recorded. `protodactyl undo` takes back the last write, `protodactyl redo` puts it back, `protodactyl history` lists what can be undone and redone, newest first. `--steps N` steps over several entries and `--dry-run` shows the diff without writing. Undo restores the files in canonical form, which can differ from the bytes you typed in whitespace and key order.

- The CLI and the editor do not lock against each other. If both write at the same moment a history entry can be lost, but design bytes are never lost.
- `HISTORY_NOT_RECORDED` is a warning: the change itself succeeded but `design/.protodactyl/history.json` could not be updated, so that write cannot be undone. Fix or delete that file.
- Text mode prints warnings on stderr, the first 10 and then a count. `--json` lists all of them in `warnings`.

```sh
protodactyl history
protodactyl undo --dry-run
protodactyl undo
```

## When a person moves layers in the editor

The editor keeps a moved layer the size it had on screen, so a drag can write `size` or an inset next to the new parent. `fill` stays `fill` between two auto layouts. Known limits:

- A layer with `maxW` or `maxH` can jump on the first frame of a resize, because the file holds a larger size than the screen shows.
- A layer with `left-right` or `top-bottom` constraints dropped in a narrower frame keeps its size and hangs over the edge.
- A layer with `scale` constraints dropped in a frame with no size is refused with a message.

## Look at your work

1. `protodactyl validate`: errors must be none. Read the warnings, each has a hint.
2. `protodactyl render --all --out-dir renders`: one PNG for each screen and state. Open them. Look for overlapping text, clipped content, empty areas and anything that is not what a real app screen would have.
3. `protodactyl render home --frame --out home-framed.png`: the screen inside a device frame with status bar and home indicator.
4. `protodactyl inspect home`: the resolved tree with the box of every node, when a number looks wrong.
5. Fix with `protodactyl apply`. Undo with `protodactyl undo` if a change made things worse.
