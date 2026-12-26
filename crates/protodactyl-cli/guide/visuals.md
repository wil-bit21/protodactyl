# Visuals: icons, pictures, shadows and system UI

This chapter covers what makes a mockup look like a finished app: real icons, pictures where photos go, depth, text decoration and the device frame. The `json ops` blocks are written for a project made with `protodactyl init --kit ios` and are applied in order to that one project, after the blocks of `protodactyl guide --topic authoring` and `protodactyl guide --topic layout`. Together they build a `profile` screen. On another kit read Using the examples on another kit in the authoring chapter and swap the token and component names first.

## Bundled icons

About 2,200 outline icons from the Lucide set are built in. An `icon` node takes `src`, the icon name, and draws it in the colour of its `fill`. Give it a `size` (24 by 24 is the usual size, 20 inside a button or row).

- `protodactyl icon search <word...>` finds names, best match first: `protodactyl icon search shopping cart` prints `shopping-cart` and the words that matched. `--limit N` caps the list (default 20).
- `protodactyl icon show <name>` prints the SVG. `--out <file>` writes it, so app code can use the same icon.
- `protodactyl icon list` prints every name. `protodactyl icon license` prints the licence texts, which ship with the icons.
- `src` accepts the name (`house`), the name with a prefix (`lucide:house`) or an alias (`home` is an alias of `house`; `icon search` marks aliases). The prefix is only another way to write the same icon.
- A search word is not a name. `cart` is a tag of `shopping-cart`, so `"src": "cart"` does not resolve. It is the error `UNKNOWN_ICON`, with a did-you-mean hint. Always find the name with `icon search`, then copy the name from the first column.
- `src` may also be a path to an SVG you added under `design/assets/`, relative to that folder: `icons/logo.svg`, never `assets/icons/logo.svg`.
- An icon with no `src` is the warning `ICON_WITHOUT_SOURCE`. The property is `src`, not `icon` or `name`.
- `protodactyl context` lists each icon as `lucide:<name>`, with a line on how to export the same SVG for the chosen target (`protodactyl icon show <name> --out <path>`).

```sh
protodactyl icon search shopping cart
protodactyl icon show shopping-cart --out assets/cart.svg
```

## Placeholders

A mockup has no photos. Two ways to draw a stand-in:

- `"src": "placeholder:<seed>"` on an `image` node.
- A fill object on any node: `{ "type": "placeholder", "seed": "maya", "style": "avatar", "label": "Maya Chen" }`.

The seed picks the colours, and the same seed always draws the same picture, so use a different seed for each picture on a screen. `style` is `photo` (a soft multi-colour gradient with a highlight, the default) or `avatar` (a gradient meant for a round avatar). The `label` is optional:

- In the `photo` style it is drawn as one line in a small pill in the centre. It is cut with an ellipsis when it does not fit and left out when the box is too narrow for it (narrower than about 80 to 115 design units, depending on the height), so it never overflows.
- In the `avatar` style the label gives the initials, the first letters of its first two words: `Maya Chen` draws `MC`. Give avatars a `radius` of `{radius.full}` and a square size.

`fit` on an `image` node is `cover` (fill the box, crop the extra, the default), `contain` (show all of it, leave empty space) or `fill` (stretch). It matters for a real file, which has its own shape. This node shows a picture from `design/assets/images/menu.jpg`:

```json node
{
  "id": "menu-photo",
  "type": "image",
  "src": "images/menu.jpg",
  "fit": "cover",
  "size": { "w": "fill", "h": 180 },
  "radius": 12
}
```

## Shadow tokens and effects

`effects` is a list on any node. Each entry is a shadow token reference such as `{elevation.md}` or an object: `drop-shadow` and `inner-shadow` (`x`, `y`, `blur`, `spread`, `color`), `layer-blur` and `background-blur` (`radius`). Use the kit's `elevation.sm`, `elevation.md` and `elevation.lg` for cards, menus and sheets, and add your own tokens for anything else.

A shadow token has type `shadow`. Its value is a list of layers, each with `offsetX`, `offsetY`, `blur`, `spread` and `color`, and it can differ by mode: set it once per mode with `mode`, as for colours. Shadows on dark backgrounds need a darker, stronger colour than on light ones.

The same token exports to each target (`protodactyl token export --target T --out <file>`, `protodactyl guide --target T` for the theme file):

- web: the CSS variable `--elevation-card`, set for light, for `[data-theme="dark"]` and for the dark colour scheme.
- rn: `lightShadows.elevationCard` and `darkShadows.elevationCard`, each `{ boxShadow: "..." }`, and the hook `useShadows().elevationCard`.
- flutter: `AppShadows.light.elevationCard` and `AppShadows.dark.elevationCard`, a `List<BoxShadow>`.
- compose: `AppShadows.elevationCard`, a `List<ProtodactylShadow>` that follows the colour scheme (`AppShadows.light` and `AppShadows.dark` hold both sets).

The name is the token path with the dot dropped and the next word capitalised: `elevation.card` becomes `elevationCard`.

```json ops
[
  {
    "op": "token.set",
    "path": "elevation.card",
    "type": "shadow",
    "mode": "light",
    "value": [
      { "offsetX": 0, "offsetY": 6, "blur": 18, "spread": -2, "color": "#1C1C1E1F" },
      { "offsetX": 0, "offsetY": 1, "blur": 3, "spread": 0, "color": "#1C1C1E0F" }
    ]
  },
  {
    "op": "token.set",
    "path": "elevation.card",
    "type": "shadow",
    "mode": "dark",
    "value": [{ "offsetX": 0, "offsetY": 6, "blur": 18, "spread": -2, "color": "#00000099" }]
  }
]
```

## Text decoration

`textDecoration` on a `text` node is `underline` or `line-through`. Use `line-through` for an old price and `underline` for a link. It takes the text colour. Nothing else is accepted.

## System UI and frames

`protodactyl render <screen>` draws the screen content only, at the device size, with no frame, no status bar and no home indicator. A screen with no fill on its root is transparent in that image. Add `--frame` to draw the device: the bezel, the status bar (time, signal, battery) and the navigation area (the home indicator, or the three Android buttons). In a framed render a screen whose root has no fill is drawn on an opaque default background, so you always see the screen. The framed image is larger than the screen because of the bezel.

| Command | What you get |
|---|---|
| `protodactyl render home` | Content only. The default. Use it to check layout. |
| `protodactyl render home --frame` | Content inside the device, with status bar and navigation. Use it to judge the whole screen. |
| `protodactyl render home --frame --no-system-ui` | The frame without the status bar and navigation bar. |
| `protodactyl render home --no-system-ui` | Nothing changes. It prints the warning `NO_SYSTEM_UI_IGNORED`: `--no-system-ui has no effect without --frame`. |
| `protodactyl render home --highlight card-latte` | Draws an outline around that node. Use it to point at a node, or to find which node a box is. |
| `protodactyl render home --mode dark --scale 2` | A mode and a pixel density other than the screen's. |

The system UI is part of the device and of the screen:

- `statusBar` on a screen is `auto`, `light-content` or `dark-content`, or a map from mode name to one of these. `auto` picks light or dark text from the colour under the bar. A state can carry its own `statusBar` beside its `overrides`: write it with `screen.put`.
- A device profile has `statusBar` and `navBar` heights, `cutout` (`island`, `punch-hole`, `notch` or `none`), `navStyle` (`gesture`, `buttons` or `none`) and `frameRadius`. `safeArea` is `[top, right, bottom, left]`. The built-in profiles are right for the common phones. Add your own with `device.add` or `protodactyl device add <file>`.
- Host captures used by `compare` have zero safe-area insets, so a mockup that uses `safeArea` still agrees with app code that uses `SafeArea`. The notes and off-screen lists that follow from that are in `protodactyl guide --topic compare`.

This block adds a compact Android device, then builds the `profile` screen and an Android copy of it.

```json ops
[
  {
    "op": "device.add",
    "device": {
      "id": "compact-android",
      "platform": "android",
      "width": 360,
      "height": 780,
      "density": 3,
      "safeArea": [40, 0, 24, 0],
      "statusBar": 40,
      "navBar": 24,
      "cutout": "punch-hole",
      "navStyle": "buttons",
      "frameRadius": 36
    }
  },
  {
    "op": "screen.add",
    "id": "profile",
    "name": "Profile",
    "device": "iphone-15",
    "root": {
      "id": "root",
      "type": "frame",
      "fill": "{color.background}",
      "layout": { "mode": "column" },
      "size": { "w": "fill", "h": "fill" }
    }
  },
  {
    "op": "snippet.insert",
    "screen": "profile",
    "parent": "root",
    "snippet": "app-bar",
    "params": { "title": "Profile", "action": "settings" }
  },
  {
    "op": "node.add",
    "screen": "profile",
    "parent": "root",
    "node": {
      "id": "body",
      "type": "frame",
      "layout": { "mode": "column", "gap": 16, "padding": [16, 16, 100, 16] },
      "scroll": { "axis": "y" },
      "size": { "w": "fill", "h": "fill" },
      "children": [
        {
          "id": "identity",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.lg}",
          "effects": ["{elevation.card}"],
          "layout": { "mode": "row", "align": "center", "gap": 16, "padding": [16, 16, 16, 16] },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            {
              "id": "avatar",
              "type": "rect",
              "fill": { "type": "placeholder", "seed": "maya-chen", "style": "avatar", "label": "Maya Chen" },
              "radius": "{radius.full}",
              "size": { "w": 72, "h": 72 }
            },
            {
              "id": "identity-text",
              "type": "frame",
              "layout": { "mode": "column", "gap": 2 },
              "size": { "w": "fill", "h": "hug" },
              "children": [
                { "id": "name", "type": "text", "text": "Maya Chen", "style": "{type.title-3}", "fill": "{color.on-surface}" },
                { "id": "handle", "type": "text", "text": "@mayachen · Bristol", "style": "{type.subhead}", "fill": "{color.on-surface-variant}" },
                {
                  "id": "rating",
                  "type": "frame",
                  "layout": { "mode": "row", "align": "center", "gap": 4, "padding": [4, 0, 0, 0] },
                  "size": { "w": "hug", "h": "hug" },
                  "children": [
                    { "id": "rating-star", "type": "icon", "src": "star", "size": { "w": 16, "h": 16 }, "fill": "{color.orange}" },
                    { "id": "rating-text", "type": "text", "text": "4.9 · 212 reviews", "style": "{type.caption}", "fill": "{color.on-surface-variant}" }
                  ]
                }
              ]
            }
          ]
        },
        {
          "id": "stats",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.lg}",
          "effects": ["{elevation.sm}"],
          "layout": { "mode": "row", "justify": "space-around", "padding": [16, 8, 16, 8] },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            {
              "id": "stat-orders",
              "type": "frame",
              "layout": { "mode": "column", "align": "center", "gap": 2 },
              "size": { "w": "hug", "h": "hug" },
              "children": [
                { "id": "stat-orders-value", "type": "text", "text": "128", "style": "{type.title-3}", "fill": "{color.on-surface}" },
                { "id": "stat-orders-label", "type": "text", "text": "Orders", "style": "{type.caption}", "fill": "{color.on-surface-variant}" }
              ]
            },
            {
              "id": "stat-saved",
              "type": "frame",
              "layout": { "mode": "column", "align": "center", "gap": 2 },
              "size": { "w": "hug", "h": "hug" },
              "children": [
                { "id": "stat-saved-value", "type": "text", "text": "36", "style": "{type.title-3}", "fill": "{color.on-surface}" },
                { "id": "stat-saved-label", "type": "text", "text": "Saved", "style": "{type.caption}", "fill": "{color.on-surface-variant}" }
              ]
            },
            {
              "id": "stat-points",
              "type": "frame",
              "layout": { "mode": "column", "align": "center", "gap": 2 },
              "size": { "w": "hug", "h": "hug" },
              "children": [
                { "id": "stat-points-value", "type": "text", "text": "2,450", "style": "{type.title-3}", "fill": "{color.accent}" },
                { "id": "stat-points-label", "type": "text", "text": "Points", "style": "{type.caption}", "fill": "{color.on-surface-variant}" }
              ]
            }
          ]
        },
        {
          "id": "deal",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.lg}",
          "clip": true,
          "effects": ["{elevation.card}", { "type": "inner-shadow", "x": 0, "y": 1, "blur": 0, "spread": 0, "color": "#FFFFFF14" }],
          "layout": { "mode": "column" },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            {
              "id": "deal-photo",
              "type": "rect",
              "fill": { "type": "placeholder", "seed": "cold-brew", "label": "Cold brew kit" },
              "size": { "w": "fill", "h": 120 }
            },
            {
              "id": "deal-body",
              "type": "frame",
              "layout": { "mode": "row", "align": "center", "justify": "space-between", "padding": [12, 16, 12, 16] },
              "size": { "w": "fill", "h": "hug" },
              "children": [
                {
                  "id": "deal-prices",
                  "type": "frame",
                  "layout": { "mode": "row", "align": "center", "gap": 8 },
                  "size": { "w": "hug", "h": "hug" },
                  "children": [
                    { "id": "deal-new", "type": "text", "text": "$4.20", "style": "{type.headline}", "fill": "{color.accent}" },
                    {
                      "id": "deal-old",
                      "type": "text",
                      "text": "$5.00",
                      "style": "{type.subhead}",
                      "fill": "{color.on-surface-variant}",
                      "textDecoration": "line-through"
                    }
                  ]
                },
                {
                  "id": "deal-terms",
                  "type": "text",
                  "text": "See terms",
                  "style": "{type.subhead}",
                  "fill": "{color.primary}",
                  "textDecoration": "underline"
                }
              ]
            }
          ]
        },
        {
          "id": "settings",
          "type": "frame",
          "fill": "{color.surface}",
          "radius": "{radius.lg}",
          "layout": { "mode": "column", "padding": [4, 16, 4, 16] },
          "size": { "w": "fill", "h": "hug" },
          "children": [
            {
              "id": "setting-notify",
              "type": "frame",
              "layout": { "mode": "row", "align": "center", "gap": 12, "padding": [12, 0, 12, 0] },
              "size": { "w": "fill", "h": "hug" },
              "children": [
                { "id": "setting-notify-icon", "type": "icon", "src": "bell", "size": { "w": 22, "h": 22 }, "fill": "{color.on-surface-variant}" },
                { "id": "setting-notify-text", "type": "text", "text": "Order updates", "style": "{type.body}", "fill": "{color.on-surface}", "size": { "w": "fill" } },
                { "id": "setting-notify-switch", "type": "instance", "component": "switch", "variant": { "checked": true } }
              ]
            },
            {
              "id": "setting-rule",
              "type": "frame",
              "fill": "{color.outline-variant}",
              "size": { "w": "fill", "h": 1 }
            },
            {
              "id": "setting-pay",
              "type": "frame",
              "layout": { "mode": "row", "align": "center", "gap": 12, "padding": [12, 0, 12, 0] },
              "size": { "w": "fill", "h": "hug" },
              "children": [
                { "id": "setting-pay-icon", "type": "icon", "src": "credit-card", "size": { "w": 22, "h": 22 }, "fill": "{color.on-surface-variant}" },
                { "id": "setting-pay-text", "type": "text", "text": "Payment methods", "style": "{type.body}", "fill": "{color.on-surface}", "size": { "w": "fill" } },
                { "id": "setting-pay-chevron", "type": "icon", "src": "chevron-right", "size": { "w": 20, "h": 20 }, "fill": "{color.on-surface-variant}" }
              ]
            }
          ]
        }
      ]
    }
  },
  {
    "op": "snippet.insert",
    "screen": "profile",
    "parent": "root",
    "snippet": "tab-bar",
    "params": { "selected": 4 }
  },
  { "op": "screen.set", "screen": "profile", "set": { "statusBar": { "light": "dark-content", "dark": "light-content" } } },
  { "op": "screen.add", "id": "profile-android", "from": "profile", "device": "compact-android" }
]
```

Look at both renders. In `protodactyl render profile-android --frame` the punch-hole camera, the status bar sized 40 and the three navigation buttons show.

```sh
protodactyl render profile --out profile.png
protodactyl render profile --frame --out profile-framed.png
protodactyl render profile-android --frame --out profile-android.png
protodactyl render profile --mode dark --frame --out profile-dark.png
```
